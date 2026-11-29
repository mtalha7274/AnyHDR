use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn message_box(owner: HWND, text: &str, warn: bool) {
    let flags = if warn {
        MB_ICONWARNING
    } else {
        MB_ICONINFORMATION
    };
    unsafe {
        MessageBoxW(
            Some(owner),
            &HSTRING::from(text),
            &HSTRING::from("AnyHDR"),
            flags | MB_OK,
        );
    }
}

pub fn pcwstr(h: &HSTRING) -> PCWSTR {
    PCWSTR(h.as_ptr())
}

pub fn rect_size(r: &RECT) -> (u32, u32) {
    (
        (r.right - r.left).max(0) as u32,
        (r.bottom - r.top).max(0) as u32,
    )
}

/// QueryPerformanceCounter in 100 ns units (same clock as WGC SystemRelativeTime).
pub fn qpc_100ns() -> i64 {
    use windows::Win32::System::Performance::*;
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    if f == 0 {
        return 0;
    }
    ((c as i128) * 10_000_000 / f as i128) as i64
}

/// The app icon embedded as resource 1 (see crates/app/anyhdr.rc), or the
/// generic application icon if it is missing.
pub fn app_icon() -> HICON {
    unsafe {
        let hinst =
            windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    }
}
