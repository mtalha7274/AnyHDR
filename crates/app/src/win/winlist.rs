//! Visible top-level windows for the picker.

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
pub struct WindowEntry {
    pub hwnd: HWND,
    pub title: String,
    pub exe: String,
}

impl WindowEntry {
    pub fn label(&self) -> String {
        format!("{} — {}", self.exe, self.title)
    }
}

pub fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Executable file name of the process owning `hwnd` ("game.exe").
pub fn exe_of(hwnd: HWND) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid_of(hwnd)) else {
            return "unknown.exe".into();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return "unknown.exe".into();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or(&path).to_string()
    }
}

pub fn root(hwnd: HWND) -> HWND {
    unsafe { GetAncestor(hwnd, GA_ROOT) }
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok()
            && cloaked != 0
    }
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let out = &mut *(lp.0 as *mut Vec<HWND>);
    out.push(hwnd);
    true.into()
}

/// Candidate game windows: visible, titled, not tool windows, not cloaked, not ours.
pub fn list() -> Vec<WindowEntry> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut all as *mut _ as isize));
    }
    let me = std::process::id();
    all.into_iter()
        .filter(|&h| unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            IsWindowVisible(h).as_bool()
                && GetWindow(h, GW_OWNER)
                    .map(|o| o.is_invalid())
                    .unwrap_or(true)
                && ex & WS_EX_TOOLWINDOW.0 == 0
                && !is_cloaked(h)
                && pid_of(h) != me
        })
        .filter_map(|h| {
            let title = title_of(h);
            if title.trim().is_empty() || title == "Program Manager" {
                return None;
            }
            Some(WindowEntry {
                hwnd: h,
                exe: exe_of(h),
                title,
            })
        })
        .collect()
}
