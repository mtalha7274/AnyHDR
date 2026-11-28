//! Notification-area icon and its context menu.

use super::util::pcwstr;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;

pub const CMD_SETTINGS: u16 = 9001;
pub const CMD_TOGGLE: u16 = 9002;
pub const CMD_SPLIT: u16 = 9003;
pub const CMD_HEATMAP: u16 = 9004;
pub const CMD_SCREENSHOT: u16 = 9005;
pub const CMD_QUIT: u16 = 9006;
pub const CMD_OPEN_FOLDER: u16 = 9007;

pub struct Tray {
    data: NOTIFYICONDATAW,
}

impl Tray {
    pub fn new(owner: HWND) -> Self {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() },
            ..Default::default()
        };
        set_tip(&mut data, "AnyHDR");
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                tracing::warn!("tray icon could not be added");
            }
        }
        Self { data }
    }

    pub fn set_tooltip(&mut self, text: &str) {
        set_tip(&mut self.data, text);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.data);
        }
    }

    pub fn show_menu(&self, owner: HWND, enabled: bool, split: bool, heatmap: bool) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let item = |id: u16, text: &str, checked: bool| {
                let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
                let t = HSTRING::from(text);
                let _ = AppendMenuW(menu, flags, id as usize, pcwstr(&t));
            };
            item(CMD_SETTINGS, "Settings…", false);
            item(CMD_TOGGLE, "Enabled\tCtrl+Alt+H", enabled);
            item(CMD_SPLIT, "A/B split\tCtrl+Alt+S", split);
            item(CMD_HEATMAP, "Nits heatmap\tCtrl+Alt+D", heatmap);
            item(CMD_SCREENSHOT, "Screenshot (EXR + PNG)\tCtrl+Alt+P", false);
            item(CMD_OPEN_FOLDER, "Open data folder (profiles, logs)", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            item(CMD_QUIT, "Quit", false);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(owner);
            let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, Some(0), owner, None);
            let _ = DestroyMenu(menu);
        }
    }
}

fn set_tip(d: &mut NOTIFYICONDATAW, text: &str) {
    let w: Vec<u16> = text.encode_utf16().take(d.szTip.len() - 1).collect();
    d.szTip = [0; 128];
    d.szTip[..w.len()].copy_from_slice(&w);
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
    }
}
