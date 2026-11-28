use windows::core::{Interface, Result};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

/// A D3D11 device and its immediate context. Not thread-safe: use from one thread.
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub is_warp: bool,
    pub adapter_name: String,
}

impl Gpu {
    /// Hardware device on `adapter` (the one driving the game's monitor), or the
    /// default adapter when `None`.
    pub fn new(adapter: Option<&IDXGIAdapter1>) -> Result<Self> {
        let a: Option<IDXGIAdapter> = adapter.map(|a| a.cast()).transpose()?;
        let driver = if a.is_some() {
            D3D_DRIVER_TYPE_UNKNOWN
        } else {
            D3D_DRIVER_TYPE_HARDWARE
        };
        Self::create(a.as_ref(), driver)
    }

    /// WARP software rasteriser (CI golden tests, no GPU needed).
    pub fn new_warp() -> Result<Self> {
        Self::create(None, D3D_DRIVER_TYPE_WARP)
    }

    fn create(adapter: Option<&IDXGIAdapter>, driver: D3D_DRIVER_TYPE) -> Result<Self> {
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let mut device = None;
        let mut context = None;
        unsafe {
            let mut r = D3D11CreateDevice(
                adapter,
                driver,
                HMODULE::default(),
                flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            );
            if r.is_err() {
                // Some older runtimes reject 11_1 in the list.
                r = D3D11CreateDevice(
                    adapter,
                    driver,
                    HMODULE::default(),
                    flags,
                    Some(&levels[1..]),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                );
            }
            r?;
        }
        let device: ID3D11Device = device.unwrap();
        let context = context.unwrap();
        let adapter_name = unsafe {
            device
                .cast::<IDXGIDevice>()
                .and_then(|d| d.GetAdapter())
                .and_then(|a| a.GetDesc())
                .map(|d| {
                    let n = d.Description.iter().position(|&c| c == 0).unwrap_or(128);
                    String::from_utf16_lossy(&d.Description[..n])
                })
                .unwrap_or_default()
        };
        Ok(Self {
            device,
            context,
            is_warp: driver == D3D_DRIVER_TYPE_WARP,
            adapter_name,
        })
    }

    pub fn dxgi_factory(&self) -> Result<IDXGIFactory2> {
        unsafe { self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent() }
    }

    /// 2D texture usable as shader input and render target.
    pub fn texture(
        &self,
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        render_target: bool,
        init: Option<(&[u8], u32)>,
    ) -> Result<ID3D11Texture2D> {
        let mut bind = D3D11_BIND_SHADER_RESOURCE.0 as u32;
        if render_target {
            bind |= D3D11_BIND_RENDER_TARGET.0 as u32;
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let data = init.map(|(bytes, pitch)| D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr() as *const _,
            SysMemPitch: pitch,
            SysMemSlicePitch: 0,
        });
        let mut tex = None;
        unsafe {
            self.device.CreateTexture2D(
                &desc,
                data.as_ref().map(|d| d as *const _),
                Some(&mut tex),
            )?;
        }
        Ok(tex.unwrap())
    }

    pub fn srv(&self, tex: &ID3D11Texture2D) -> Result<ID3D11ShaderResourceView> {
        let mut v = None;
        unsafe {
            self.device
                .CreateShaderResourceView(tex, None, Some(&mut v))?
        };
        Ok(v.unwrap())
    }

    pub fn rtv(&self, tex: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut v = None;
        unsafe {
            self.device
                .CreateRenderTargetView(tex, None, Some(&mut v))?
        };
        Ok(v.unwrap())
    }
}

pub fn texture_size(tex: &ID3D11Texture2D) -> (u32, u32, DXGI_FORMAT) {
    let mut d = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut d) };
    (d.Width, d.Height, d.Format)
}
