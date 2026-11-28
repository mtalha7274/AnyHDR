//! Windows.Graphics.Capture session for one window, written directly on
//! windows-rs (DECISIONS D-001).
//!
//! The `FrameArrived` handler only signals a manual-reset event; the owner
//! thread drains the pool with [`Capture::latest_frame`], which keeps the newest
//! frame and drops stale ones.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{h, Interface, Result, HSTRING};
use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D, D3D11_BOX};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

const BUFFERS: i32 = 2;

/// Event handle owned by an `Arc`: WGC callbacks may still be running on a
/// worker thread while the session is torn down, so the handle is closed only
/// when the last callback clone is dropped (never a SetEvent on a closed or
/// recycled handle).
struct OwnedEvent(HANDLE);
unsafe impl Send for OwnedEvent {}
unsafe impl Sync for OwnedEvent {}
impl OwnedEvent {
    fn set(&self) {
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
}
impl Drop for OwnedEvent {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn is_supported() -> bool {
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

/// What the best-effort session flags actually did.
#[derive(Clone, Debug, Default)]
pub struct CaptureFlags {
    pub cursor_disabled: bool,
    pub border_disabled: bool,
}

pub struct Frame {
    frame: Direct3D11CaptureFrame,
    pub texture: ID3D11Texture2D,
    pub content_size: (u32, u32),
    /// QPC-based system-relative time in 100 ns units.
    pub timestamp_100ns: i64,
    /// Older frames drained and discarded while fetching this one.
    pub dropped: u32,
}

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = self.frame.Close();
    }
}

pub struct Capture {
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: IDirect3DDevice,
    format: DirectXPixelFormat,
    size: SizeInt32,
    event: Arc<OwnedEvent>,
    closed: Arc<AtomicBool>,
    frame_token: i64,
    closed_token: i64,
    pub flags: CaptureFlags,
}

fn has_property(name: &str) -> bool {
    ApiInformation::IsPropertyPresent(
        h!("Windows.Graphics.Capture.GraphicsCaptureSession"),
        &HSTRING::from(name),
    )
    .unwrap_or(false)
}

impl Capture {
    /// Start capturing `hwnd`. `fp16` = R16G16B16A16Float pool (Windows HDR on),
    /// else B8G8R8A8UIntNormalized.
    pub fn new(device: &ID3D11Device, hwnd: HWND, fp16: bool) -> Result<Self> {
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
        let dxgi: IDXGIDevice = device.cast()?;
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        let format = if fp16 {
            DirectXPixelFormat::R16G16B16A16Float
        } else {
            DirectXPixelFormat::B8G8R8A8UIntNormalized
        };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, BUFFERS, size)?;
        let event = Arc::new(OwnedEvent(unsafe {
            CreateEventW(None, true, false, None)?
        }));
        let ev = event.clone();
        let frame_token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            ev.set();
            Ok(())
        }))?;
        let ev = event.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let c2 = closed.clone();
        let closed_token = item.Closed(&TypedEventHandler::new(move |_, _| {
            c2.store(true, Ordering::SeqCst);
            ev.set();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let mut flags = CaptureFlags::default();
        if has_property("IsCursorCaptureEnabled") {
            flags.cursor_disabled = session.SetIsCursorCaptureEnabled(false).is_ok();
        }
        if has_property("IsBorderRequired") {
            match session.SetIsBorderRequired(false) {
                Ok(()) => flags.border_disabled = true,
                Err(e) => tracing::info!("IsBorderRequired=false not allowed: {e}"),
            }
        }
        if !flags.cursor_disabled {
            tracing::info!("cursor capture flag unavailable (needs Windows 10 2004+)");
        }
        if !flags.border_disabled {
            tracing::info!(
                "capture border cannot be disabled on this build (needs 20348+ / Win11)"
            );
        }
        session.StartCapture()?;
        tracing::info!(
            "capture started: {}x{} fp16={fp16}",
            size.Width,
            size.Height
        );
        Ok(Self {
            item,
            pool,
            session,
            device,
            format,
            size,
            event,
            closed,
            frame_token,
            closed_token,
            flags,
        })
    }

    /// Manual-reset event set on every new frame and on close.
    pub fn event(&self) -> HANDLE {
        self.event.0
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn is_fp16(&self) -> bool {
        self.format == DirectXPixelFormat::R16G16B16A16Float
    }

    /// Drain the pool, returning only the newest frame. Recreates the pool when
    /// the window size changed.
    pub fn latest_frame(&mut self) -> Result<Option<Frame>> {
        unsafe {
            let _ = windows::Win32::System::Threading::ResetEvent(self.event.0);
        }
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        let mut dropped = 0u32;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            if let Some(old) = newest.replace(f) {
                let _ = old.Close();
                dropped += 1;
            }
        }
        let Some(frame) = newest else { return Ok(None) };
        let cs = frame.ContentSize()?;
        if cs.Width != self.size.Width || cs.Height != self.size.Height {
            tracing::debug!(
                "capture size {}x{} -> {}x{}",
                self.size.Width,
                self.size.Height,
                cs.Width,
                cs.Height
            );
            self.size = cs;
            self.pool.Recreate(&self.device, self.format, BUFFERS, cs)?;
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let ts = frame.SystemRelativeTime()?.Duration;
        // While a window grows, ContentSize already reports the new size but the
        // surface is still the old pool size: never let a copy box exceed it.
        let mut desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let content_size = (
            (cs.Width.max(0) as u32).min(desc.Width),
            (cs.Height.max(0) as u32).min(desc.Height),
        );
        Ok(Some(Frame {
            frame,
            texture,
            content_size,
            timestamp_100ns: ts,
            dropped,
        }))
    }

    /// Switch between FP16 and BGRA8 (e.g. Windows HDR toggled).
    pub fn set_fp16(&mut self, fp16: bool) -> Result<()> {
        let f = if fp16 {
            DirectXPixelFormat::R16G16B16A16Float
        } else {
            DirectXPixelFormat::B8G8R8A8UIntNormalized
        };
        if f != self.format {
            self.format = f;
            self.pool.Recreate(&self.device, f, BUFFERS, self.size)?;
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
        // The event closes when the last handler clone drops (see OwnedEvent).
    }
}

/// The client area of `hwnd` inside a WGC window frame, as a copy box.
/// WGC captures the DWM extended frame bounds; the client rect sits at
/// `client_origin − frame_origin`. Returns (box, client size).
pub fn client_box(hwnd: HWND, frame_size: (u32, u32)) -> (D3D11_BOX, (u32, u32)) {
    unsafe {
        let mut frame = RECT::default();
        let have_frame = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut frame as *mut _ as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok();
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let mut origin = POINT::default();
        let _ = ClientToScreen(hwnd, &mut origin);
        let (ox, oy) = if have_frame {
            (origin.x - frame.left, origin.y - frame.top)
        } else {
            (0, 0)
        };
        let ox = ox.clamp(0, frame_size.0 as i32) as u32;
        let oy = oy.clamp(0, frame_size.1 as i32) as u32;
        let w = (client.right - client.left).max(0) as u32;
        let h = (client.bottom - client.top).max(0) as u32;
        let w = w.min(frame_size.0 - ox);
        let h = h.min(frame_size.1 - oy);
        (
            D3D11_BOX {
                left: ox,
                top: oy,
                front: 0,
                right: ox + w,
                bottom: oy + h,
                back: 1,
            },
            (w, h),
        )
    }
}
