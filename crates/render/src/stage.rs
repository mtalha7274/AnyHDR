//! The conversion stage. v1 = `ShaderStage` (full-screen pixel shader passes).
//! Phase 2 adds an ML stage implementing the same trait.

use crate::gpu::{texture_size, Gpu};
use crate::shaders::Shaders;
use anyhdr_color::params::{GpuParams, FLAG_HEATMAP, TONE_SDR_ENHANCE};
use anyhdr_color::reference::low_res_size;
use windows::core::Result;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub trait ConversionStage {
    fn name(&self) -> &'static str;
    /// Convert `input` (`params.width × params.height`) into `output`.
    fn convert(
        &mut self,
        gpu: &Gpu,
        input: &ID3D11ShaderResourceView,
        output: &ID3D11RenderTargetView,
        params: &GpuParams,
    ) -> Result<()>;
}

struct LowRes {
    size: (u32, u32),
    a_srv: ID3D11ShaderResourceView,
    a_rtv: ID3D11RenderTargetView,
    b_srv: ID3D11ShaderResourceView,
    b_rtv: ID3D11RenderTargetView,
}

pub struct ShaderStage {
    shaders: Shaders,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    low: Option<LowRes>,
}

impl ShaderStage {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let shaders = Shaders::compile_all(&gpu.device)?;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<GpuParams>() as u32,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut cbuffer = None;
        unsafe { gpu.device.CreateBuffer(&desc, None, Some(&mut cbuffer))? };
        let sdesc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut sampler = None;
        unsafe { gpu.device.CreateSamplerState(&sdesc, Some(&mut sampler))? };
        Ok(Self {
            shaders,
            cbuffer: cbuffer.unwrap(),
            sampler: sampler.unwrap(),
            low: None,
        })
    }

    fn ensure_low(&mut self, gpu: &Gpu, w: u32, h: u32) -> Result<()> {
        let size = low_res_size(w, h);
        if self.low.as_ref().map(|l| l.size) == Some(size) {
            return Ok(());
        }
        let a = gpu.texture(size.0, size.1, DXGI_FORMAT_R32_FLOAT, true, None)?;
        let b = gpu.texture(size.0, size.1, DXGI_FORMAT_R32_FLOAT, true, None)?;
        self.low = Some(LowRes {
            size,
            a_srv: gpu.srv(&a)?,
            a_rtv: gpu.rtv(&a)?,
            b_srv: gpu.srv(&b)?,
            b_rtv: gpu.rtv(&b)?,
        });
        Ok(())
    }

    fn upload(&self, gpu: &Gpu, p: &GpuParams) -> Result<()> {
        let bytes = p.to_bytes();
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context
                .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), m.pData as *mut u8, bytes.len());
            gpu.context.Unmap(&self.cbuffer, 0);
        }
        Ok(())
    }

    fn draw(
        gpu: &Gpu,
        ps: &ID3D11PixelShader,
        rtv: &ID3D11RenderTargetView,
        size: (u32, u32),
        srvs: &[Option<ID3D11ShaderResourceView>],
    ) {
        let ctx = &gpu.context;
        unsafe {
            // Unbind inputs first so a texture is never bound as SRV and RTV at once.
            ctx.PSSetShaderResources(0, Some(&[None, None]));
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: size.0 as f32,
                Height: size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            ctx.PSSetShader(ps, None);
            ctx.PSSetShaderResources(0, Some(srvs));
            ctx.Draw(3, 0);
        }
    }
}

impl ConversionStage for ShaderStage {
    fn name(&self) -> &'static str {
        "shader-itm"
    }

    fn convert(
        &mut self,
        gpu: &Gpu,
        input: &ID3D11ShaderResourceView,
        output: &ID3D11RenderTargetView,
        p: &GpuParams,
    ) -> Result<()> {
        let ctx = &gpu.context;
        self.upload(gpu, p)?;
        unsafe {
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetInputLayout(None);
            ctx.VSSetShader(&self.shaders.vs, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.OMSetBlendState(None, None, 0xffff_ffff);
            ctx.RSSetState(None);
        }
        let needs_blur = p.tone_mode == TONE_SDR_ENHANCE && p.flags & FLAG_HEATMAP == 0;
        if needs_blur {
            self.ensure_low(gpu, p.width, p.height)?;
        }
        let blur_srv = match (&self.low, needs_blur) {
            (Some(low), true) => {
                Self::draw(
                    gpu,
                    &self.shaders.downsample,
                    &low.a_rtv,
                    low.size,
                    &[Some(input.clone())],
                );
                Self::draw(
                    gpu,
                    &self.shaders.blur_h,
                    &low.b_rtv,
                    low.size,
                    &[None, Some(low.a_srv.clone())],
                );
                Self::draw(
                    gpu,
                    &self.shaders.blur_v,
                    &low.a_rtv,
                    low.size,
                    &[None, Some(low.b_srv.clone())],
                );
                Some(low.a_srv.clone())
            }
            _ => None,
        };
        Self::draw(
            gpu,
            &self.shaders.main,
            output,
            (p.width, p.height),
            &[Some(input.clone()), blur_srv],
        );
        unsafe {
            ctx.PSSetShaderResources(0, Some(&[None, None]));
            ctx.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

/// Convenience: size of a texture behind an SRV-able texture.
pub fn size_of(tex: &ID3D11Texture2D) -> (u32, u32) {
    let (w, h, _) = texture_size(tex);
    (w, h)
}
