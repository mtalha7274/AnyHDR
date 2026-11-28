//! Flip-model overlay swapchain (scRGB FP16 for HDR, BGRA8 for SDR).

use crate::gpu::Gpu;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    /// R16G16B16A16_FLOAT + DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709.
    ScRgb,
    /// B8G8R8A8_UNORM + DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709.
    Sdr,
}

impl OutputKind {
    pub fn format(self) -> DXGI_FORMAT {
        match self {
            OutputKind::ScRgb => DXGI_FORMAT_R16G16B16A16_FLOAT,
            OutputKind::Sdr => DXGI_FORMAT_B8G8R8A8_UNORM,
        }
    }
    pub fn color_space(self) -> DXGI_COLOR_SPACE_TYPE {
        match self {
            OutputKind::ScRgb => DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709,
            OutputKind::Sdr => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        }
    }
}

const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

pub struct Swapchain {
    pub swapchain: IDXGISwapChain2,
    pub kind: OutputKind,
    pub size: (u32, u32),
    pub waitable: HANDLE,
    rtv: Option<ID3D11RenderTargetView>,
    pub color_space_ok: bool,
}

impl Swapchain {
    pub fn new(gpu: &Gpu, hwnd: HWND, size: (u32, u32), kind: OutputKind) -> Result<Self> {
        let factory = gpu.dxgi_factory()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0.max(1),
            Height: size.1.max(1),
            Format: kind.format(),
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: FLAGS.0 as u32,
        };
        let sc1 = unsafe { factory.CreateSwapChainForHwnd(&gpu.device, hwnd, &desc, None, None)? };
        unsafe {
            let _ = factory
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
        }
        let swapchain: IDXGISwapChain2 = sc1.cast()?;
        let waitable = unsafe {
            swapchain.SetMaximumFrameLatency(1)?;
            swapchain.GetFrameLatencyWaitableObject()
        };
        let mut sc = Self {
            swapchain,
            kind,
            size,
            waitable,
            rtv: None,
            color_space_ok: false,
        };
        sc.apply_color_space();
        Ok(sc)
    }

    fn apply_color_space(&mut self) {
        let cs = self.kind.color_space();
        self.color_space_ok = match self.swapchain.cast::<IDXGISwapChain3>() {
            Ok(sc3) => unsafe {
                let support = sc3.CheckColorSpaceSupport(cs).unwrap_or(0);
                if support & DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT.0 as u32 != 0 {
                    sc3.SetColorSpace1(cs).is_ok()
                } else {
                    false
                }
            },
            Err(_) => false,
        };
        if !self.color_space_ok {
            tracing::warn!("swapchain colour space {:?} not supported", cs);
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        if size == self.size {
            return Ok(());
        }
        self.rtv = None;
        unsafe {
            self.swapchain.ResizeBuffers(
                0,
                size.0.max(1),
                size.1.max(1),
                DXGI_FORMAT_UNKNOWN,
                FLAGS,
            )?;
        }
        self.size = size;
        self.apply_color_space();
        Ok(())
    }

    /// Render target for the current back buffer (cached; D3D11 rotates buffer 0).
    pub fn rtv(&mut self, gpu: &Gpu) -> Result<ID3D11RenderTargetView> {
        if self.rtv.is_none() {
            let bb: ID3D11Texture2D = unsafe { self.swapchain.GetBuffer(0)? };
            self.rtv = Some(gpu.rtv(&bb)?);
        }
        Ok(self.rtv.clone().unwrap())
    }

    pub fn present(&self) -> windows::core::HRESULT {
        unsafe { self.swapchain.Present(1, DXGI_PRESENT(0)) }
    }

    /// Wait until the swapchain can accept a frame (≤ one refresh).
    pub fn wait(&self, timeout_ms: u32) {
        unsafe {
            windows::Win32::System::Threading::WaitForSingleObjectEx(
                self.waitable,
                timeout_ms,
                true,
            );
        }
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.waitable);
        }
    }
}
