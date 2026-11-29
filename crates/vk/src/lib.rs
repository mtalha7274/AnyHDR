//! Linux renderer: the AnyHDR conversion passes on Vulkan.
//!
//! Uses SPIR-V compiled from the same HLSL the Windows build uses
//! (`scripts/build-spirv.sh`), so all three platforms run one shader source
//! and are tested against one CPU reference (`anyhdr_color::reference`).
//!
//! Scope today: offscreen conversion (golden tests, benchmark). The Wayland
//! overlay presentation path builds on top of `Context::convert`.

use anyhdr_color::params::{GpuParams, FLAG_HEATMAP, TONE_SDR_ENHANCE};
use anyhdr_color::reference::low_res_size;
use ash::vk;
use std::collections::HashMap;
use std::ffi::CStr;

pub const SPIRV_VS: &[u8] = include_bytes!("../../../shaders/spirv/vs.spv");
pub const SPIRV_MAIN: &[u8] = include_bytes!("../../../shaders/spirv/main.spv");
pub const SPIRV_DOWN: &[u8] = include_bytes!("../../../shaders/spirv/down.spv");
pub const SPIRV_BLUR_H: &[u8] = include_bytes!("../../../shaders/spirv/blur_h.spv");
pub const SPIRV_BLUR_V: &[u8] = include_bytes!("../../../shaders/spirv/blur_v.spv");

const BINDING_T0: u32 = 0;
const BINDING_T1: u32 = 1;
const BINDING_SAMPLER: u32 = 8;
const BINDING_UBO: u32 = 16;

#[derive(Debug)]
pub enum Error {
    Load(String),
    Vk(vk::Result),
    NoDevice,
    NoMemoryType,
    Unsupported(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Load(s) => write!(f, "Vulkan loader: {s}"),
            Error::Vk(r) => write!(f, "Vulkan error: {r}"),
            Error::NoDevice => write!(f, "no Vulkan device"),
            Error::NoMemoryType => write!(f, "no suitable GPU memory type"),
            Error::Unsupported(s) => write!(f, "unsupported: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<vk::Result> for Error {
    fn from(r: vk::Result) -> Self {
        Error::Vk(r)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Which physical device to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceChoice {
    /// First hardware GPU, else a software one.
    Best,
    /// Software rasteriser (lavapipe) for tests.
    Software,
    /// Index into `enumerate_devices()`.
    Index(usize),
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub index: usize,
    pub name: String,
    pub software: bool,
}

/// A GPU image with its memory and view.
pub struct Image {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub width: u32,
    pub height: u32,
    pub format: vk::Format,
}

struct Buffer {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: u64,
}

struct LowRes {
    size: (u32, u32),
    a: Image,
    b: Image,
}

/// Vulkan device, queue and the conversion pipelines.
pub struct Context {
    _entry: ash::Entry,
    instance: ash::Instance,
    pub physical: vk::PhysicalDevice,
    pub device: ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    mem_props: vk::PhysicalDeviceMemoryProperties,
    pub device_name: String,
    pub software: bool,
    timestamp_period_ns: f32,
    set_layout: vk::DescriptorSetLayout,
    pipeline_layout: vk::PipelineLayout,
    desc_pool: vk::DescriptorPool,
    sampler: vk::Sampler,
    modules: [vk::ShaderModule; 5],
    render_passes: HashMap<(vk::Format, i32), vk::RenderPass>,
    pipelines: HashMap<(&'static str, vk::Format, i32), vk::Pipeline>,
    ubo: Buffer,
    dummy: Image,
    low: Option<LowRes>,
    query_pool: vk::QueryPool,
}

fn device_name(props: &vk::PhysicalDeviceProperties) -> String {
    // SAFETY: Vulkan guarantees a NUL-terminated name.
    unsafe { CStr::from_ptr(props.device_name.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn spirv_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn load_entry() -> Result<ash::Entry> {
    // SAFETY: loading the system Vulkan loader library.
    unsafe { ash::Entry::load() }.map_err(|e| Error::Load(e.to_string()))
}

fn create_instance(entry: &ash::Entry) -> Result<ash::Instance> {
    let app = vk::ApplicationInfo::default()
        .application_name(c"AnyHDR")
        .api_version(vk::make_api_version(0, 1, 1, 0));
    let info = vk::InstanceCreateInfo::default().application_info(&app);
    // SAFETY: valid create info.
    Ok(unsafe { entry.create_instance(&info, None)? })
}

/// List Vulkan devices (for `bench` and device selection).
pub fn enumerate_devices() -> Result<Vec<DeviceInfo>> {
    let entry = load_entry()?;
    let instance = create_instance(&entry)?;
    // SAFETY: instance is valid until destroyed below.
    let list = unsafe {
        let devs = instance.enumerate_physical_devices()?;
        let out = devs
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                let p = instance.get_physical_device_properties(d);
                DeviceInfo {
                    index: i,
                    name: device_name(&p),
                    software: p.device_type == vk::PhysicalDeviceType::CPU,
                }
            })
            .collect();
        instance.destroy_instance(None);
        out
    };
    Ok(list)
}

impl Context {
    pub fn new(choice: DeviceChoice) -> Result<Self> {
        let entry = load_entry()?;
        let instance = create_instance(&entry)?;
        // SAFETY: all handles created here are owned by the Context and
        // destroyed in Drop, in reverse order.
        unsafe {
            let devs = instance.enumerate_physical_devices()?;
            let pick = |want_sw: bool| {
                devs.iter().copied().find(|&d| {
                    let t = instance.get_physical_device_properties(d).device_type;
                    (t == vk::PhysicalDeviceType::CPU) == want_sw
                })
            };
            let physical = match choice {
                DeviceChoice::Best => pick(false).or_else(|| pick(true)),
                DeviceChoice::Software => pick(true),
                DeviceChoice::Index(i) => devs.get(i).copied(),
            }
            .ok_or(Error::NoDevice)?;
            let props = instance.get_physical_device_properties(physical);
            let qfi = instance
                .get_physical_device_queue_family_properties(physical)
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .ok_or(Error::NoDevice)? as u32;
            let prio = [1.0f32];
            let qinfo = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(qfi)
                .queue_priorities(&prio)];
            let dinfo = vk::DeviceCreateInfo::default().queue_create_infos(&qinfo);
            let device = instance.create_device(physical, &dinfo, None)?;
            let queue = device.get_device_queue(qfi, 0);
            let pool = device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(qfi)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            let mem_props = instance.get_physical_device_memory_properties(physical);

            let sampled = |b: u32| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(b)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            };
            let bindings = [
                sampled(BINDING_T0),
                sampled(BINDING_T1),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(BINDING_SAMPLER)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(BINDING_UBO)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            ];
            let set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let layouts = [set_layout];
            let pipeline_layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )?;
            let sizes = [
                vk::DescriptorPoolSize {
                    ty: vk::DescriptorType::SAMPLED_IMAGE,
                    descriptor_count: 32,
                },
                vk::DescriptorPoolSize {
                    ty: vk::DescriptorType::SAMPLER,
                    descriptor_count: 16,
                },
                vk::DescriptorPoolSize {
                    ty: vk::DescriptorType::UNIFORM_BUFFER,
                    descriptor_count: 16,
                },
            ];
            let desc_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(16)
                    .pool_sizes(&sizes),
                None,
            )?;
            let sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .max_lod(vk::LOD_CLAMP_NONE),
                None,
            )?;
            let module = |bytes: &[u8]| {
                let words = spirv_words(bytes);
                device
                    .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None)
            };
            let modules = [
                module(SPIRV_VS)?,
                module(SPIRV_MAIN)?,
                module(SPIRV_DOWN)?,
                module(SPIRV_BLUR_H)?,
                module(SPIRV_BLUR_V)?,
            ];
            let query_pool = device.create_query_pool(
                &vk::QueryPoolCreateInfo::default()
                    .query_type(vk::QueryType::TIMESTAMP)
                    .query_count(2),
                None,
            )?;
            let mut ctx = Context {
                _entry: entry,
                instance,
                physical,
                device,
                queue,
                pool,
                mem_props,
                device_name: device_name(&props),
                software: props.device_type == vk::PhysicalDeviceType::CPU,
                timestamp_period_ns: props.limits.timestamp_period,
                set_layout,
                pipeline_layout,
                desc_pool,
                sampler,
                modules,
                render_passes: HashMap::new(),
                pipelines: HashMap::new(),
                ubo: Buffer {
                    buffer: vk::Buffer::null(),
                    memory: vk::DeviceMemory::null(),
                    size: 0,
                },
                dummy: Image {
                    image: vk::Image::null(),
                    memory: vk::DeviceMemory::null(),
                    view: vk::ImageView::null(),
                    width: 0,
                    height: 0,
                    format: vk::Format::UNDEFINED,
                },
                low: None,
                query_pool,
            };
            ctx.ubo = ctx.buffer(
                std::mem::size_of::<GpuParams>() as u64,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            ctx.dummy = ctx.upload_image(1, 1, vk::Format::R32_SFLOAT, &[0u8; 4])?;
            Ok(ctx)
        }
    }

    fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Result<u32> {
        (0..self.mem_props.memory_type_count)
            .find(|&i| {
                bits & (1 << i) != 0
                    && self.mem_props.memory_types[i as usize]
                        .property_flags
                        .contains(flags)
            })
            .ok_or(Error::NoMemoryType)
    }

    /// Host-visible, coherent buffer.
    fn buffer(&self, size: u64, usage: vk::BufferUsageFlags) -> Result<Buffer> {
        // SAFETY: standard buffer creation/binding on our device.
        unsafe {
            let buffer = self.device.create_buffer(
                &vk::BufferCreateInfo::default().size(size).usage(usage),
                None,
            )?;
            let req = self.device.get_buffer_memory_requirements(buffer);
            let ty = self.memory_type(
                req.memory_type_bits,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            let memory = self.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(ty),
                None,
            )?;
            self.device.bind_buffer_memory(buffer, memory, 0)?;
            Ok(Buffer {
                buffer,
                memory,
                size,
            })
        }
    }

    fn write_buffer(&self, b: &Buffer, data: &[u8]) -> Result<()> {
        assert!(data.len() as u64 <= b.size);
        // SAFETY: mapping host-visible memory we own; length checked above.
        unsafe {
            let p = self
                .device
                .map_memory(b.memory, 0, b.size, vk::MemoryMapFlags::empty())?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
            self.device.unmap_memory(b.memory);
        }
        Ok(())
    }

    fn destroy_buffer(&self, b: &Buffer) {
        // SAFETY: buffer no longer in use (callers wait for the queue).
        unsafe {
            self.device.destroy_buffer(b.buffer, None);
            self.device.free_memory(b.memory, None);
        }
    }

    /// Device-local 2D image usable as sampled image and (optionally) colour attachment.
    pub fn image(
        &self,
        width: u32,
        height: u32,
        format: vk::Format,
        render_target: bool,
    ) -> Result<Image> {
        let mut usage = vk::ImageUsageFlags::SAMPLED
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::TRANSFER_SRC;
        if render_target {
            usage |= vk::ImageUsageFlags::COLOR_ATTACHMENT;
        }
        // SAFETY: standard image creation/binding on our device.
        unsafe {
            let image = self.device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(usage)
                    .initial_layout(vk::ImageLayout::UNDEFINED),
                None,
            )?;
            let req = self.device.get_image_memory_requirements(image);
            let ty =
                self.memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
            let memory = self.device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(req.size)
                    .memory_type_index(ty),
                None,
            )?;
            self.device.bind_image_memory(image, memory, 0)?;
            let view = self.device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(color_range()),
                None,
            )?;
            Ok(Image {
                image,
                memory,
                view,
                width,
                height,
                format,
            })
        }
    }

    pub fn destroy_image(&self, img: &Image) {
        // SAFETY: image no longer in use (callers wait for the queue).
        unsafe {
            self.device.destroy_image_view(img.view, None);
            self.device.destroy_image(img.image, None);
            self.device.free_memory(img.memory, None);
        }
    }

    /// Run `record` in a one-shot command buffer and wait for it.
    fn one_shot(&self, record: impl FnOnce(vk::CommandBuffer)) -> Result<()> {
        // SAFETY: command buffer is allocated, recorded, submitted and waited for here.
        unsafe {
            let cb = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            self.device.begin_command_buffer(
                cb,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            record(cb);
            self.device.end_command_buffer(cb)?;
            let cbs = [cb];
            let submit = [vk::SubmitInfo::default().command_buffers(&cbs)];
            let fence = self
                .device
                .create_fence(&vk::FenceCreateInfo::default(), None)?;
            self.device.queue_submit(self.queue, &submit, fence)?;
            self.device.wait_for_fences(&[fence], true, u64::MAX)?;
            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.pool, &cbs);
        }
        Ok(())
    }

    fn barrier(
        &self,
        cb: vk::CommandBuffer,
        image: vk::Image,
        from: vk::ImageLayout,
        to: vk::ImageLayout,
    ) {
        let b = vk::ImageMemoryBarrier::default()
            .image(image)
            .old_layout(from)
            .new_layout(to)
            .src_access_mask(vk::AccessFlags::MEMORY_WRITE)
            .dst_access_mask(vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(color_range());
        // SAFETY: recording into a command buffer in the recording state.
        unsafe {
            self.device.cmd_pipeline_barrier(
                cb,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[b],
            );
        }
    }

    /// Create a sampled image from tightly packed pixel bytes (left in SHADER_READ_ONLY_OPTIMAL).
    pub fn upload_image(
        &self,
        width: u32,
        height: u32,
        format: vk::Format,
        bytes: &[u8],
    ) -> Result<Image> {
        let img = self.image(width, height, format, false)?;
        let staging = self.buffer(bytes.len() as u64, vk::BufferUsageFlags::TRANSFER_SRC)?;
        self.write_buffer(&staging, bytes)?;
        self.one_shot(|cb| {
            self.barrier(
                cb,
                img.image,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            );
            let region = vk::BufferImageCopy::default()
                .image_subresource(color_layers())
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            // SAFETY: recording a copy between our own resources.
            unsafe {
                self.device.cmd_copy_buffer_to_image(
                    cb,
                    staging.buffer,
                    img.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
            }
            self.barrier(
                cb,
                img.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            );
        })?;
        self.destroy_buffer(&staging);
        Ok(img)
    }

    /// Read back an image that is in TRANSFER_SRC_OPTIMAL layout as RGBA f32.
    pub fn read_rgba_f32(&self, img: &Image) -> Result<Vec<[f32; 4]>> {
        let bpp: u64 = match img.format {
            vk::Format::R16G16B16A16_SFLOAT => 8,
            vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM | vk::Format::R32_SFLOAT => 4,
            f => return Err(Error::Unsupported(format!("readback of {f:?}"))),
        };
        let size = img.width as u64 * img.height as u64 * bpp;
        let staging = self.buffer(size, vk::BufferUsageFlags::TRANSFER_DST)?;
        self.one_shot(|cb| {
            let region = vk::BufferImageCopy::default()
                .image_subresource(color_layers())
                .image_extent(vk::Extent3D {
                    width: img.width,
                    height: img.height,
                    depth: 1,
                });
            // SAFETY: recording a copy between our own resources.
            unsafe {
                self.device.cmd_copy_image_to_buffer(
                    cb,
                    img.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    staging.buffer,
                    &[region],
                );
            }
        })?;
        let mut out = Vec::with_capacity((img.width * img.height) as usize);
        // SAFETY: mapping the host-visible staging buffer after the GPU finished.
        unsafe {
            let p = self
                .device
                .map_memory(staging.memory, 0, size, vk::MemoryMapFlags::empty())?
                as *const u8;
            let bytes = std::slice::from_raw_parts(p, size as usize);
            for px in bytes.chunks_exact(bpp as usize) {
                out.push(match img.format {
                    vk::Format::R16G16B16A16_SFLOAT => {
                        let h = |i: usize| half::f16::from_le_bytes([px[i], px[i + 1]]).to_f32();
                        [h(0), h(2), h(4), h(6)]
                    }
                    vk::Format::B8G8R8A8_UNORM => {
                        let f = |i: usize| px[i] as f32 / 255.0;
                        [f(2), f(1), f(0), f(3)]
                    }
                    vk::Format::R8G8B8A8_UNORM => {
                        let f = |i: usize| px[i] as f32 / 255.0;
                        [f(0), f(1), f(2), f(3)]
                    }
                    _ => [
                        f32::from_le_bytes([px[0], px[1], px[2], px[3]]),
                        0.0,
                        0.0,
                        1.0,
                    ],
                });
            }
            self.device.unmap_memory(staging.memory);
        }
        self.destroy_buffer(&staging);
        Ok(out)
    }

    fn render_pass(
        &mut self,
        format: vk::Format,
        final_layout: vk::ImageLayout,
    ) -> Result<vk::RenderPass> {
        let key = (format, final_layout.as_raw());
        if let Some(&rp) = self.render_passes.get(&key) {
            return Ok(rp);
        }
        let att = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(final_layout)];
        let color_ref = [vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        }];
        let sub = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)];
        // Make earlier passes' writes visible to this pass's shader reads.
        let deps = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::TRANSFER,
            )
            .dst_stage_mask(
                vk::PipelineStageFlags::FRAGMENT_SHADER
                    | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            )
            .src_access_mask(
                vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::TRANSFER_WRITE,
            )
            .dst_access_mask(
                vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            )];
        // SAFETY: valid create info referencing local arrays.
        let rp = unsafe {
            self.device.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&att)
                    .subpasses(&sub)
                    .dependencies(&deps),
                None,
            )?
        };
        self.render_passes.insert(key, rp);
        Ok(rp)
    }

    fn pipeline(
        &mut self,
        stage: &'static str,
        format: vk::Format,
        final_layout: vk::ImageLayout,
    ) -> Result<(vk::Pipeline, vk::RenderPass)> {
        let rp = self.render_pass(format, final_layout)?;
        let key = (stage, format, final_layout.as_raw());
        if let Some(&p) = self.pipelines.get(&key) {
            return Ok((p, rp));
        }
        let (module, entry): (vk::ShaderModule, &CStr) = match stage {
            "main" => (self.modules[1], c"ps_main"),
            "down" => (self.modules[2], c"ps_downsample"),
            "blur_h" => (self.modules[3], c"ps_blur_h"),
            _ => (self.modules[4], c"ps_blur_v"),
        };
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(self.modules[0])
                .name(c"vs_fullscreen"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(entry),
        ];
        let vin = vk::PipelineVertexInputStateCreateInfo::default();
        let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let vp = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let rs = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let ms = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let cbs = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
        let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
        let info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vin)
            .input_assembly_state(&ia)
            .viewport_state(&vp)
            .rasterization_state(&rs)
            .multisample_state(&ms)
            .color_blend_state(&cbs)
            .dynamic_state(&ds)
            .layout(self.pipeline_layout)
            .render_pass(rp)
            .subpass(0)];
        // SAFETY: valid create info referencing local arrays and our modules.
        let p = unsafe {
            self.device
                .create_graphics_pipelines(vk::PipelineCache::null(), &info, None)
                .map_err(|(_, e)| Error::Vk(e))?[0]
        };
        self.pipelines.insert(key, p);
        Ok((p, rp))
    }

    fn ensure_low(&mut self, w: u32, h: u32) -> Result<()> {
        let size = low_res_size(w, h);
        if self.low.as_ref().map(|l| l.size) == Some(size) {
            return Ok(());
        }
        if let Some(old) = self.low.take() {
            self.destroy_image(&old.a);
            self.destroy_image(&old.b);
        }
        let a = self.image(size.0, size.1, vk::Format::R32_SFLOAT, true)?;
        let b = self.image(size.0, size.1, vk::Format::R32_SFLOAT, true)?;
        self.low = Some(LowRes { size, a, b });
        Ok(())
    }

    /// Encode one full-screen pass into `cb`.
    #[allow(clippy::too_many_arguments)]
    fn pass(
        &mut self,
        cb: vk::CommandBuffer,
        stage: &'static str,
        target: (vk::ImageView, u32, u32, vk::Format),
        final_layout: vk::ImageLayout,
        t0: vk::ImageView,
        t1: vk::ImageView,
        framebuffers: &mut Vec<vk::Framebuffer>,
    ) -> Result<()> {
        let (view, w, h, format) = target;
        let (pipeline, rp) = self.pipeline(stage, format, final_layout)?;
        // SAFETY: recording into `cb`; all referenced objects outlive the submission
        // (framebuffers are destroyed by the caller after the wait).
        unsafe {
            let views = [view];
            let fb = self.device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(rp)
                    .attachments(&views)
                    .width(w)
                    .height(h)
                    .layers(1),
                None,
            )?;
            framebuffers.push(fb);
            let layouts = [self.set_layout];
            let set = self.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.desc_pool)
                    .set_layouts(&layouts),
            )?[0];
            let img0 = [vk::DescriptorImageInfo::default()
                .image_view(t0)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let img1 = [vk::DescriptorImageInfo::default()
                .image_view(t1)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let smp = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
            let ubo = [vk::DescriptorBufferInfo::default()
                .buffer(self.ubo.buffer)
                .range(self.ubo.size)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(BINDING_T0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&img0),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(BINDING_T1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&img1),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(BINDING_SAMPLER)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp),
                vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(BINDING_UBO)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&ubo),
            ];
            self.device.update_descriptor_sets(&writes, &[]);
            let area = vk::Rect2D {
                offset: vk::Offset2D::default(),
                extent: vk::Extent2D {
                    width: w,
                    height: h,
                },
            };
            self.device.cmd_begin_render_pass(
                cb,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(rp)
                    .framebuffer(fb)
                    .render_area(area),
                vk::SubpassContents::INLINE,
            );
            self.device
                .cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, pipeline);
            self.device.cmd_set_viewport(
                cb,
                0,
                &[vk::Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: w as f32,
                    height: h as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                }],
            );
            self.device.cmd_set_scissor(cb, 0, &[area]);
            self.device.cmd_bind_descriptor_sets(
                cb,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[set],
                &[],
            );
            self.device.cmd_draw(cb, 3, 1, 0, 0);
            self.device.cmd_end_render_pass(cb);
        }
        Ok(())
    }

    /// Convert `src` (sampled, SHADER_READ_ONLY_OPTIMAL) into `dst`, which ends
    /// in `final_layout` (TRANSFER_SRC_OPTIMAL for readback, PRESENT_SRC_KHR
    /// for a swapchain image). Returns GPU time in milliseconds when available.
    pub fn convert(
        &mut self,
        src: &Image,
        dst: (vk::ImageView, u32, u32, vk::Format),
        final_layout: vk::ImageLayout,
        p: &GpuParams,
    ) -> Result<Option<f64>> {
        self.convert_n(src, dst, final_layout, p, 1)
    }

    /// Same as [`convert`], repeated `n` times in one submission (benchmark).
    pub fn convert_n(
        &mut self,
        src: &Image,
        dst: (vk::ImageView, u32, u32, vk::Format),
        final_layout: vk::ImageLayout,
        p: &GpuParams,
        n: u32,
    ) -> Result<Option<f64>> {
        self.write_buffer(&self.ubo, &p.to_bytes())?;
        let needs_blur = p.tone_mode == TONE_SDR_ENHANCE && p.flags & FLAG_HEATMAP == 0;
        if needs_blur {
            self.ensure_low(p.width, p.height)?;
        }
        let mut framebuffers = Vec::new();
        // SAFETY: the command buffer is recorded, submitted and waited for
        // here; descriptor sets and framebuffers are released after the wait.
        unsafe {
            self.device
                .reset_descriptor_pool(self.desc_pool, vk::DescriptorPoolResetFlags::empty())?;
            let cb = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )?[0];
            self.device.begin_command_buffer(
                cb,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            self.device.cmd_reset_query_pool(cb, self.query_pool, 0, 2);
            self.device.cmd_write_timestamp(
                cb,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                self.query_pool,
                0,
            );
            // Descriptor sets are per pass: up to 4 passes per iteration, 16 sets in the pool.
            let iterations = n.clamp(1, 4);
            let mut result = Ok(());
            for _ in 0..iterations {
                result = (|| -> Result<()> {
                    let mut blur_view = self.dummy.view;
                    if needs_blur {
                        let (a_view, a_img, b_view, size) = {
                            let l = self.low.as_ref().expect("low-res images");
                            (l.a.view, l.a.image, l.b.view, l.size)
                        };
                        let low_target = (a_view, size.0, size.1, vk::Format::R32_SFLOAT);
                        let ro = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
                        self.pass(
                            cb,
                            "down",
                            low_target,
                            ro,
                            src.view,
                            self.dummy.view,
                            &mut framebuffers,
                        )?;
                        let b_target = (b_view, size.0, size.1, vk::Format::R32_SFLOAT);
                        self.pass(
                            cb,
                            "blur_h",
                            b_target,
                            ro,
                            self.dummy.view,
                            a_view,
                            &mut framebuffers,
                        )?;
                        self.pass(
                            cb,
                            "blur_v",
                            low_target,
                            ro,
                            self.dummy.view,
                            b_view,
                            &mut framebuffers,
                        )?;
                        let _ = a_img;
                        blur_view = a_view;
                    }
                    self.pass(
                        cb,
                        "main",
                        dst,
                        final_layout,
                        src.view,
                        blur_view,
                        &mut framebuffers,
                    )
                })();
                if result.is_err() {
                    break;
                }
            }
            self.device.cmd_write_timestamp(
                cb,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.query_pool,
                1,
            );
            self.device.end_command_buffer(cb)?;
            let cbs = [cb];
            if result.is_ok() {
                let submit = [vk::SubmitInfo::default().command_buffers(&cbs)];
                let fence = self
                    .device
                    .create_fence(&vk::FenceCreateInfo::default(), None)?;
                self.device.queue_submit(self.queue, &submit, fence)?;
                self.device.wait_for_fences(&[fence], true, u64::MAX)?;
                self.device.destroy_fence(fence, None);
            }
            self.device.free_command_buffers(self.pool, &cbs);
            for fb in framebuffers {
                self.device.destroy_framebuffer(fb, None);
            }
            result?;
            let mut ts = [0u64; 2];
            let ok = self
                .device
                .get_query_pool_results(self.query_pool, 0, &mut ts, vk::QueryResultFlags::TYPE_64)
                .is_ok();
            Ok(
                (ok && ts[1] > ts[0] && self.timestamp_period_ns > 0.0).then(|| {
                    (ts[1] - ts[0]) as f64 * self.timestamp_period_ns as f64
                        / 1e6
                        / iterations as f64
                }),
            )
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: everything was created by this Context; wait for idle first.
        unsafe {
            let _ = self.device.device_wait_idle();
            if let Some(l) = self.low.take() {
                self.destroy_image(&l.a);
                self.destroy_image(&l.b);
            }
            let dummy = std::mem::replace(
                &mut self.dummy,
                Image {
                    image: vk::Image::null(),
                    memory: vk::DeviceMemory::null(),
                    view: vk::ImageView::null(),
                    width: 0,
                    height: 0,
                    format: vk::Format::UNDEFINED,
                },
            );
            self.destroy_image(&dummy);
            self.destroy_buffer(&self.ubo);
            for (_, p) in self.pipelines.drain() {
                self.device.destroy_pipeline(p, None);
            }
            for (_, rp) in self.render_passes.drain() {
                self.device.destroy_render_pass(rp, None);
            }
            for m in self.modules {
                self.device.destroy_shader_module(m, None);
            }
            self.device.destroy_query_pool(self.query_pool, None);
            self.device.destroy_sampler(self.sampler, None);
            self.device.destroy_descriptor_pool(self.desc_pool, None);
            self.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.set_layout, None);
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    }
}

fn color_layers() -> vk::ImageSubresourceLayers {
    vk::ImageSubresourceLayers {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        mip_level: 0,
        base_array_layer: 0,
        layer_count: 1,
    }
}

/// Tightly packed upload helpers (same as the Windows tests).
pub fn to_rgba16f_bytes(px: &[[f32; 4]]) -> Vec<u8> {
    px.iter()
        .flat_map(|p| p.iter().flat_map(|c| half::f16::from_f32(*c).to_le_bytes()))
        .collect()
}

pub fn to_bgra8_bytes(px: &[[f32; 4]]) -> Vec<u8> {
    let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    px.iter()
        .flat_map(|p| [q(p[2]), q(p[1]), q(p[0]), q(p[3])])
        .collect()
}
