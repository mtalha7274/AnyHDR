//! Click-through, topmost, non-activating overlay window excluded from capture.

use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const WDA_EXCLUDEFROMCAPTURE: WINDOW_DISPLAY_AFFINITY = WINDOW_DISPLAY_AFFINITY(0x11);

pub struct Overlay {
    pub hwnd: HWND,
    pub rect: RECT,
    pub visible: bool,
    /// True when WDA_EXCLUDEFROMCAPTURE was applied (Win10 2004+).
    pub excluded_from_capture: bool,
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn register() -> Result<()> {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let mut r = Ok(());
    ONCE.call_once(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinst.into(),
            lpszClassName: w!("AnyHDROverlay"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH::default(),
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            r = Err(windows::core::Error::from_thread());
        }
    });
    r
}

impl Overlay {
    pub fn new(build: u32) -> Result<Self> {
        register()?;
        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW,
                w!("AnyHDROverlay"),
                w!("AnyHDR overlay"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            )?
        };
        unsafe {
            // Fully opaque; LWA_ALPHA makes the layered window click-through-able
            // while DXGI flip presentation still works (same approach as Magpie).
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        }
        let excluded = if build >= anyhdr_display::builds::WIN10_2004 {
            unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() }
        } else {
            false
        };
        if !excluded {
            tracing::warn!("WDA_EXCLUDEFROMCAPTURE unavailable (build {build}); overlay may appear in screen captures");
        }
        Ok(Self {
            hwnd,
            rect: RECT::default(),
            visible: false,
            excluded_from_capture: excluded,
        })
    }

    /// Cover `r` (screen coordinates). Z-order is only touched when showing.
    pub fn place(&mut self, r: RECT) {
        if r == self.rect {
            return;
        }
        self.rect = r;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn show(&mut self, on: bool) {
        if on == self.visible {
            return;
        }
        self.visible = on;
        unsafe {
            if on {
                let r = self.rect;
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
