//! Settings window built from plain Win32 controls (DECISIONS D-003).

use super::util::pcwstr;
use super::winlist::WindowEntry;
use anyhdr::settings::{ranges, ConvertSettings, HdrPreset, Mode};
use std::collections::HashMap;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

// Control IDs.
pub const ID_WINLIST: u16 = 100;
pub const ID_REFRESH: u16 = 101;
pub const ID_START: u16 = 102;
pub const ID_PICK: u16 = 103;
pub const ID_STOP: u16 = 104;
pub const ID_STATUS: u16 = 105;
pub const ID_HDR_SETTINGS: u16 = 106;
pub const ID_MODE: u16 = 110;
pub const ID_PRESET: u16 = 111;
pub const ID_PEAK_AUTO: u16 = 120;
pub const ID_PAPER_AUTO: u16 = 121;
pub const ID_GAMMA_FIX: u16 = 130;
pub const ID_DITHER: u16 = 131;
pub const ID_STATS: u16 = 132;
pub const ID_HEATMAP: u16 = 133;
pub const ID_SPLIT: u16 = 134;
pub const ID_ENABLED: u16 = 135;
pub const ID_HDR_ON: u16 = 136;
pub const ID_AUTO_HDR: u16 = 137;
pub const ID_SAVE_PROFILE: u16 = 140;
pub const ID_SAVE_DEFAULT: u16 = 141;
pub const ID_RESET: u16 = 142;
pub const ID_SCREENSHOT: u16 = 143;
pub const ID_STATS_TEXT: u16 = 150;

/// Slider definitions: (id, label, min, max, scale) with value = pos · scale.
#[derive(Clone, Copy)]
pub struct SliderDef {
    pub id: u16,
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub scale: f32,
    pub unit: &'static str,
}

pub const S_PEAK: u16 = 200;
pub const S_PAPER: u16 = 201;
pub const S_STRENGTH: u16 = 202;
pub const S_THRESHOLD: u16 = 203;
pub const S_SATURATION: u16 = 204;
pub const S_BLACK: u16 = 205;
pub const S_GAMMA: u16 = 206;
pub const S_WIDE: u16 = 207;
pub const S_SDR: u16 = 208;

fn r(range: (f32, f32), scale: f32) -> (i32, i32) {
    (
        (range.0 / scale).round() as i32,
        (range.1 / scale).round() as i32,
    )
}

pub fn sliders() -> [SliderDef; 9] {
    let d = |id, label, range, scale, unit| {
        let (min, max) = r(range, scale);
        SliderDef {
            id,
            label,
            min,
            max,
            scale,
            unit,
        }
    };
    [
        d(S_PEAK, "Peak brightness", ranges::PEAK, 10.0, "nits"),
        d(S_PAPER, "Paper white", ranges::PAPER_WHITE, 5.0, "nits"),
        d(
            S_STRENGTH,
            "Highlight strength",
            ranges::STRENGTH,
            0.01,
            "%",
        ),
        d(
            S_THRESHOLD,
            "Highlight threshold",
            ranges::THRESHOLD,
            0.01,
            "%",
        ),
        d(S_SATURATION, "Saturation", ranges::SATURATION, 0.01, "%"),
        d(S_BLACK, "Black level", ranges::BLACK_LEVEL, 0.001, "%"),
        d(S_GAMMA, "Gamma", ranges::GAMMA, 0.01, ""),
        d(S_WIDE, "Wide gamut (HDR)", ranges::WIDE_GAMUT, 0.01, "%"),
        d(
            S_SDR,
            "SDR Enhance strength",
            ranges::SDR_STRENGTH,
            0.01,
            "%",
        ),
    ]
}

pub struct Ui {
    pub hwnd: HWND,
    controls: HashMap<u16, HWND>,
    value_labels: HashMap<u16, HWND>,
    font: HFONT,
    windows: Vec<WindowEntry>,
}

pub const CLASS: PCWSTR = w!("AnyHDRSettings");

impl Ui {
    pub fn new(wndproc: WNDPROC) -> Result<Self> {
        unsafe {
            let hinst = GetModuleHandleW(None)?;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: wndproc,
                hInstance: hinst.into(),
                lpszClassName: CLASS,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: super::util::app_icon(),
                hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as isize as *mut _),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
            });
            let dpi = GetDpiForSystem().max(96);
            let s = |v: i32| v * dpi as i32 / 96;
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: s(500),
                bottom: s(790),
            };
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let _ = AdjustWindowRectEx(&mut rc, style, false, WS_EX_TOPMOST);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                CLASS,
                w!("AnyHDR"),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                rc.right - rc.left,
                rc.bottom - rc.top,
                None,
                None,
                Some(hinst.into()),
                None,
            )?;
            let mut lf = LOGFONTW::default();
            let mut ncm = NONCLIENTMETRICSW {
                cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32,
                ..Default::default()
            };
            let font = if SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                ncm.cbSize,
                Some(&mut ncm as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
            {
                lf = ncm.lfMessageFont;
                CreateFontIndirectW(&lf)
            } else {
                let _ = lf;
                HFONT(GetStockObject(DEFAULT_GUI_FONT).0)
            };
            let mut ui = Self {
                hwnd,
                controls: HashMap::new(),
                value_labels: HashMap::new(),
                font,
                windows: vec![],
            };
            ui.build(&s);
            Ok(ui)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        class: PCWSTR,
        text: &str,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        id: u16,
    ) -> HWND {
        unsafe {
            let t = HSTRING::from(text);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                pcwstr(&t),
                WINDOW_STYLE(style) | WS_CHILD | WS_VISIBLE,
                x,
                y,
                w,
                h,
                Some(self.hwnd),
                Some(HMENU(id as usize as *mut _)),
                None,
                None,
            )
            .unwrap_or_default();
            SendMessageW(
                hwnd,
                WM_SETFONT,
                Some(WPARAM(self.font.0 as usize)),
                Some(LPARAM(1)),
            );
            if id != 0 {
                self.controls.insert(id, hwnd);
            }
            hwnd
        }
    }

    fn build(&mut self, s: &dyn Fn(i32) -> i32) {
        let btn = (BS_PUSHBUTTON as u32) | WS_TABSTOP.0;
        let chk = (BS_AUTOCHECKBOX as u32) | WS_TABSTOP.0;
        let combo = (CBS_DROPDOWNLIST as u32) | WS_VSCROLL.0 | WS_TABSTOP.0;
        let st = 0u32; // SS_LEFT
        let x0 = s(12);
        let mut y = s(10);
        self.add(
            w!("STATIC"),
            "Game window:",
            st,
            x0,
            y + s(3),
            s(90),
            s(20),
            0,
        );
        self.add(
            w!("COMBOBOX"),
            "",
            combo,
            x0 + s(92),
            y,
            s(300),
            s(300),
            ID_WINLIST,
        );
        self.add(
            w!("BUTTON"),
            "Refresh",
            btn,
            x0 + s(398),
            y,
            s(78),
            s(24),
            ID_REFRESH,
        );
        y += s(32);
        self.add(w!("BUTTON"), "Start", btn, x0, y, s(110), s(26), ID_START);
        self.add(
            w!("BUTTON"),
            "Pick foreground in 3 s",
            btn,
            x0 + s(116),
            y,
            s(190),
            s(26),
            ID_PICK,
        );
        self.add(
            w!("BUTTON"),
            "Stop",
            btn,
            x0 + s(312),
            y,
            s(80),
            s(26),
            ID_STOP,
        );
        y += s(34);
        self.add(
            w!("STATIC"),
            "Not running.",
            st,
            x0,
            y,
            s(476),
            s(84),
            ID_STATUS,
        );
        y += s(86);
        self.add(
            w!("BUTTON"),
            "Turn on HDR",
            btn,
            x0,
            y,
            s(120),
            s(24),
            ID_HDR_ON,
        );
        self.add(
            w!("BUTTON"),
            "Windows HDR settings…",
            btn,
            x0 + s(126),
            y,
            s(190),
            s(24),
            ID_HDR_SETTINGS,
        );
        self.add(
            w!("BUTTON"),
            "Enabled",
            chk,
            x0 + s(330),
            y,
            s(120),
            s(24),
            ID_ENABLED,
        );
        y += s(28);
        self.add(
            w!("BUTTON"),
            "Turn Windows HDR on while enhancing (and back off afterwards)",
            chk,
            x0,
            y,
            s(476),
            s(22),
            ID_AUTO_HDR,
        );
        y += s(34);
        self.add(w!("STATIC"), "Mode:", st, x0, y + s(3), s(50), s(20), 0);
        let m = self.add(
            w!("COMBOBOX"),
            "",
            combo,
            x0 + s(52),
            y,
            s(160),
            s(200),
            ID_MODE,
        );
        for t in ["Auto", "HDR", "SDR Enhance"] {
            combo_add(m, t);
        }
        self.add(
            w!("STATIC"),
            "HDR curve:",
            st,
            x0 + s(230),
            y + s(3),
            s(80),
            s(20),
            0,
        );
        let p = self.add(
            w!("COMBOBOX"),
            "",
            combo,
            x0 + s(312),
            y,
            s(164),
            s(200),
            ID_PRESET,
        );
        for t in ["Game", "Broadcast (BT.2446a)"] {
            combo_add(p, t);
        }
        y += s(36);
        for d in sliders() {
            self.add(w!("STATIC"), d.label, st, x0, y + s(4), s(140), s(20), 0);
            let tb = self.add(
                TRACKBAR_CLASSW,
                "",
                TBS_HORZ | TBS_NOTICKS | WS_TABSTOP.0,
                x0 + s(140),
                y,
                s(200),
                s(26),
                d.id,
            );
            unsafe {
                SendMessageW(
                    tb,
                    TBM_SETRANGEMIN,
                    Some(WPARAM(0)),
                    Some(LPARAM(d.min as isize)),
                );
                SendMessageW(
                    tb,
                    TBM_SETRANGEMAX,
                    Some(WPARAM(1)),
                    Some(LPARAM(d.max as isize)),
                );
            }
            let lbl = self.add(w!("STATIC"), "", st, x0 + s(344), y + s(4), s(70), s(20), 0);
            self.value_labels.insert(d.id, lbl);
            if d.id == S_PEAK {
                self.add(
                    w!("BUTTON"),
                    "Auto",
                    chk,
                    x0 + s(416),
                    y + s(2),
                    s(60),
                    s(22),
                    ID_PEAK_AUTO,
                );
            }
            if d.id == S_PAPER {
                self.add(
                    w!("BUTTON"),
                    "Auto",
                    chk,
                    x0 + s(416),
                    y + s(2),
                    s(60),
                    s(22),
                    ID_PAPER_AUTO,
                );
            }
            y += s(30);
        }
        y += s(4);
        self.add(
            w!("BUTTON"),
            "Gamma 2.2 fix",
            chk,
            x0,
            y,
            s(140),
            s(22),
            ID_GAMMA_FIX,
        );
        self.add(
            w!("BUTTON"),
            "Dither",
            chk,
            x0 + s(150),
            y,
            s(100),
            s(22),
            ID_DITHER,
        );
        self.add(
            w!("BUTTON"),
            "Stats readout",
            chk,
            x0 + s(260),
            y,
            s(140),
            s(22),
            ID_STATS,
        );
        y += s(26);
        self.add(
            w!("BUTTON"),
            "Nits heatmap",
            chk,
            x0,
            y,
            s(140),
            s(22),
            ID_HEATMAP,
        );
        self.add(
            w!("BUTTON"),
            "A/B split",
            chk,
            x0 + s(150),
            y,
            s(100),
            s(22),
            ID_SPLIT,
        );
        y += s(34);
        self.add(
            w!("BUTTON"),
            "Save game profile",
            btn,
            x0,
            y,
            s(150),
            s(26),
            ID_SAVE_PROFILE,
        );
        self.add(
            w!("BUTTON"),
            "Save as default",
            btn,
            x0 + s(156),
            y,
            s(120),
            s(26),
            ID_SAVE_DEFAULT,
        );
        self.add(
            w!("BUTTON"),
            "Reset",
            btn,
            x0 + s(282),
            y,
            s(70),
            s(26),
            ID_RESET,
        );
        self.add(
            w!("BUTTON"),
            "Screenshot",
            btn,
            x0 + s(358),
            y,
            s(118),
            s(26),
            ID_SCREENSHOT,
        );
        y += s(36);
        self.add(w!("STATIC"), "", st, x0, y, s(476), s(60), ID_STATS_TEXT);
    }

    pub fn ctrl(&self, id: u16) -> HWND {
        self.controls.get(&id).copied().unwrap_or_default()
    }

    pub fn set_text(&self, id: u16, text: &str) {
        unsafe {
            let _ = SetWindowTextW(self.ctrl(id), &HSTRING::from(text));
        }
    }

    pub fn checked(&self, id: u16) -> bool {
        unsafe { SendMessageW(self.ctrl(id), BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize }
    }

    pub fn set_checked(&self, id: u16, on: bool) {
        let v = if on { BST_CHECKED.0 } else { BST_UNCHECKED.0 };
        unsafe {
            SendMessageW(self.ctrl(id), BM_SETCHECK, Some(WPARAM(v as usize)), None);
        }
    }

    fn combo_sel(&self, id: u16) -> usize {
        unsafe {
            SendMessageW(self.ctrl(id), CB_GETCURSEL, None, None)
                .0
                .max(0) as usize
        }
    }

    fn set_combo_sel(&self, id: u16, i: usize) {
        unsafe {
            SendMessageW(self.ctrl(id), CB_SETCURSEL, Some(WPARAM(i)), None);
        }
    }

    fn slider_value(&self, d: &SliderDef) -> f32 {
        // TBM_GETPOS = WM_USER
        let pos = unsafe { SendMessageW(self.ctrl(d.id), WM_USER, None, None).0 as i32 };
        pos as f32 * d.scale
    }

    fn set_slider(&self, d: &SliderDef, v: f32) {
        let pos = (v / d.scale).round() as i32;
        unsafe {
            SendMessageW(
                self.ctrl(d.id),
                TBM_SETPOS,
                Some(WPARAM(1)),
                Some(LPARAM(pos.clamp(d.min, d.max) as isize)),
            );
        }
        self.update_value_label(d);
    }

    pub fn update_value_label(&self, d: &SliderDef) {
        let v = self.slider_value(d);
        let text = match d.unit {
            "%" => format!("{:.0} %", v * 100.0),
            "nits" => format!("{v:.0} nits"),
            _ => format!("{v:.2}"),
        };
        if let Some(l) = self.value_labels.get(&d.id) {
            unsafe {
                let _ = SetWindowTextW(*l, &HSTRING::from(text));
            }
        }
    }

    /// Show `s`. `auto_peak`/`auto_paper` are the values used when "Auto" is on.
    pub fn set_settings(&self, s: &ConvertSettings, auto_peak: f32, auto_paper: f32) {
        self.set_combo_sel(
            ID_MODE,
            match s.mode {
                Mode::Auto => 0,
                Mode::Hdr => 1,
                Mode::SdrEnhance => 2,
            },
        );
        self.set_combo_sel(
            ID_PRESET,
            if s.preset == HdrPreset::Broadcast {
                1
            } else {
                0
            },
        );
        let sl = sliders();
        self.set_slider(&sl[0], s.peak_nits.unwrap_or(auto_peak));
        self.set_slider(&sl[1], s.paper_white_nits.unwrap_or(auto_paper));
        self.set_slider(&sl[2], s.highlight_strength);
        self.set_slider(&sl[3], s.highlight_threshold);
        self.set_slider(&sl[4], s.saturation);
        self.set_slider(&sl[5], s.black_level);
        self.set_slider(&sl[6], s.gamma);
        self.set_slider(&sl[7], s.wide_gamut);
        self.set_slider(&sl[8], s.sdr_strength);
        self.set_checked(ID_PEAK_AUTO, s.peak_nits.is_none());
        self.set_checked(ID_PAPER_AUTO, s.paper_white_nits.is_none());
        self.set_checked(ID_GAMMA_FIX, s.gamma_fix);
        self.set_checked(ID_DITHER, s.dither);
        self.enable(S_PEAK, s.peak_nits.is_some());
        self.enable(S_PAPER, s.paper_white_nits.is_some());
    }

    pub fn enable(&self, id: u16, on: bool) {
        unsafe {
            let _ = EnableWindow(self.ctrl(id), on);
        }
    }

    pub fn read_settings(&self) -> ConvertSettings {
        let sl = sliders();
        let peak_auto = self.checked(ID_PEAK_AUTO);
        let paper_auto = self.checked(ID_PAPER_AUTO);
        self.enable(S_PEAK, !peak_auto);
        self.enable(S_PAPER, !paper_auto);
        for d in &sl {
            self.update_value_label(d);
        }
        ConvertSettings {
            mode: match self.combo_sel(ID_MODE) {
                1 => Mode::Hdr,
                2 => Mode::SdrEnhance,
                _ => Mode::Auto,
            },
            preset: if self.combo_sel(ID_PRESET) == 1 {
                HdrPreset::Broadcast
            } else {
                HdrPreset::Game
            },
            peak_nits: (!peak_auto).then(|| self.slider_value(&sl[0])),
            paper_white_nits: (!paper_auto).then(|| self.slider_value(&sl[1])),
            highlight_strength: self.slider_value(&sl[2]),
            highlight_threshold: self.slider_value(&sl[3]),
            saturation: self.slider_value(&sl[4]),
            black_level: self.slider_value(&sl[5]),
            gamma: self.slider_value(&sl[6]),
            wide_gamut: self.slider_value(&sl[7]),
            sdr_strength: self.slider_value(&sl[8]),
            gamma_fix: self.checked(ID_GAMMA_FIX),
            dither: self.checked(ID_DITHER),
        }
        .sanitized()
    }

    pub fn set_window_list(&mut self, list: Vec<WindowEntry>) {
        let c = self.ctrl(ID_WINLIST);
        unsafe {
            SendMessageW(c, CB_RESETCONTENT, None, None);
        }
        for e in &list {
            combo_add(c, &e.label());
        }
        if !list.is_empty() {
            self.set_combo_sel(ID_WINLIST, 0);
        }
        self.windows = list;
    }

    pub fn selected_window(&self) -> Option<WindowEntry> {
        let i = unsafe { SendMessageW(self.ctrl(ID_WINLIST), CB_GETCURSEL, None, None).0 };
        (i >= 0)
            .then(|| self.windows.get(i as usize).cloned())
            .flatten()
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn is_slider(id: u16) -> Option<SliderDef> {
        sliders().into_iter().find(|d| d.id == id)
    }
}

fn combo_add(c: HWND, text: &str) {
    let t = HSTRING::from(text);
    unsafe {
        SendMessageW(c, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
    }
}
