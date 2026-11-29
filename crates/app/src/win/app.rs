//! Application state, window procedure and the message/render loop.

use super::session::Session;
use super::tray::{self, Tray};
use super::ui::{self, Ui};
use super::util::message_box;
use super::{logging, winlist};
use anyhdr::profiles::{AppConfig, Store};
use anyhdr::settings::{ConvertSettings, DebugView, ResolvedMode};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const HK_TOGGLE: i32 = 1;
const HK_SPLIT: i32 = 2;
const HK_HEATMAP: i32 = 3;
const HK_SCREENSHOT: i32 = 4;
const TIMER_UI: usize = 1;

struct App {
    ui: Ui,
    tray: Tray,
    store: Store,
    config: AppConfig,
    session: Option<Session>,
    enabled: bool,
    dbg: DebugView,
    pick_deadline: Option<Instant>,
    build: u32,
    hotkey_errors: Vec<String>,
    last_message: String,
    quit: bool,
    last_restart: Option<Instant>,
}

/// Settings window handle for `IsDialogMessageW` (keyboard navigation).
static UI_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app; returns None when the app is busy (re-entrant message).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn run() {
    // Runtime loads (WinRT activation, drivers' helpers via LoadLibrary) also
    // search System32 + the app's own directory only, not the CWD or PATH.
    unsafe {
        use windows::Win32::System::LibraryLoader::*;
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    }
    // One instance only: two would fight over hotkeys and overlays.
    let _instance = match single_instance() {
        Some(h) => h,
        None => {
            message_box(
                HWND::default(),
                "AnyHDR is already running (see the notification area).",
                false,
            );
            return;
        }
    };
    let store = Store::new(anyhdr::profiles::default_dir());
    let log = logging::init(&store.dir);
    tracing::info!(
        "AnyHDR {} starting; log {:?}",
        env!("CARGO_PKG_VERSION"),
        log
    );
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_err() {
            let _ = SetProcessDPIAware();
        }
        if let Err(e) = RoInitialize(RO_INIT_SINGLETHREADED) {
            tracing::warn!("RoInitialize: {e}");
        }
    }
    let build = anyhdr_display::windows_build();
    tracing::info!("Windows build {build}");

    let ui = match Ui::new(Some(wndproc)) {
        Ok(u) => u,
        Err(e) => {
            message_box(
                HWND::default(),
                &format!("Could not create the settings window: {e}"),
                true,
            );
            return;
        }
    };
    let config = store.load_config();
    let tray = Tray::new(ui.hwnd);
    let mut app = App {
        ui,
        tray,
        store,
        config,
        session: None,
        enabled: true,
        dbg: DebugView {
            split_pos: 0.5,
            ..Default::default()
        },
        pick_deadline: None,
        build,
        hotkey_errors: vec![],
        last_message: String::new(),
        quit: false,
        last_restart: None,
    };
    app.register_hotkeys();
    app.refresh_list();
    let defaults = app.config.defaults.clone();
    app.ui.set_settings(&defaults, 1000.0, 200.0);
    app.ui.set_checked(ui::ID_ENABLED, true);
    app.ui.set_checked(ui::ID_STATS, app.config.show_stats);
    app.ui
        .set_checked(ui::ID_AUTO_HDR, app.config.hdr_while_enhancing);
    // A previous run switched HDR on and didn't get to switch it back off.
    app.restore_hdr();
    unsafe {
        SetTimer(Some(app.ui.hwnd), TIMER_UI, 500, None);
    }
    app.ui.show();
    if !anyhdr_capture::is_supported() {
        message_box(
            app.ui.hwnd,
            "Windows.Graphics.Capture is not supported on this system.",
            true,
        );
    }
    if build < anyhdr_display::builds::WIN10_2004 {
        message_box(
            app.ui.hwnd,
            &format!(
                "Windows build {build} is older than Windows 10 2004 (19041).\n\
                 The overlay cannot be excluded from capture and the cursor may be captured.\n\
                 AnyHDR will try to run anyway."
            ),
            true,
        );
    }
    app.update_status();
    UI_HWND.store(app.ui.hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
    APP.with(|a| *a.borrow_mut() = Some(app));
    message_loop();
    APP.with(|a| {
        if let Some(mut app) = a.borrow_mut().take() {
            app.session = None;
            app.restore_hdr();
            let _ = app.store.save_config(&app.config);
        }
    });
    tracing::info!("AnyHDR exiting");
}

/// Named mutex in the session namespace; None if another instance owns it.
fn single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let h = CreateMutexW(None, true, w!("Local\\AnyHDR-single-instance")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(h);
            return None;
        }
        Some(h)
    }
}

/// Windows we refuse to convert: our own, the desktop/shell, the taskbar.
fn is_forbidden_target(hwnd: HWND, own: HWND) -> Option<&'static str> {
    unsafe {
        if hwnd.is_invalid() || !IsWindow(Some(hwnd)).as_bool() {
            return Some("no window");
        }
        if hwnd == own || winlist::pid_of(hwnd) == std::process::id() {
            return Some("AnyHDR itself");
        }
        if hwnd == GetShellWindow() || hwnd == GetDesktopWindow() {
            return Some("the desktop");
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(
            class.as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
        ) {
            return Some("the taskbar or desktop");
        }
        None
    }
}

fn message_loop() {
    loop {
        // Wait for: a captured frame, the swapchain becoming ready (only when
        // there is something to present), or any window message. 16 ms timeout
        // keeps overlay alignment polling going.
        let (handles, waitable_index) = with_app(|a| {
            let mut h = vec![];
            let mut wi = None;
            if let Some(s) = &a.session {
                h.push(s.capture_event());
                if s.dirty && !s.sc_ready {
                    if let Some(w) = s.swapchain_waitable() {
                        wi = Some(h.len());
                        h.push(w);
                    }
                }
            }
            (h, wi)
        })
        .unwrap_or_default();
        let r = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), 16, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if let Some(wi) = waitable_index {
            if r.0 == WAIT_OBJECT_0.0 + wi as u32 {
                with_app(|a| {
                    if let Some(s) = a.session.as_mut() {
                        s.sc_ready = true;
                    }
                });
            }
        }
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                let dlg = HWND(UI_HWND.load(std::sync::atomic::Ordering::Relaxed) as *mut _);
                if !IsDialogMessageW(dlg, &msg).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        let quit = with_app(|a| {
            a.tick();
            a.quit
        })
        .unwrap_or(false);
        if quit {
            unsafe { PostQuitMessage(0) };
        }
    }
}

impl App {
    fn register_hotkeys(&mut self) {
        let hk = self.config.hotkeys.clone();
        self.hotkey_errors.clear();
        for (id, s) in [
            (HK_TOGGLE, hk.toggle),
            (HK_SPLIT, hk.split),
            (HK_HEATMAP, hk.heatmap),
            (HK_SCREENSHOT, hk.screenshot),
        ] {
            unsafe {
                let _ = UnregisterHotKey(Some(self.ui.hwnd), id);
            }
            match anyhdr::hotkey::parse(&s) {
                Ok(k) => unsafe {
                    let mods = HOT_KEY_MODIFIERS(k.modifiers | anyhdr::hotkey::MOD_NOREPEAT);
                    if RegisterHotKey(Some(self.ui.hwnd), id, mods, k.vk).is_err() {
                        self.hotkey_errors
                            .push(format!("{s} is in use by another program"));
                    }
                },
                Err(e) => self.hotkey_errors.push(e),
            }
        }
        for e in &self.hotkey_errors {
            tracing::warn!("hotkey: {e}");
        }
    }

    fn refresh_list(&mut self) {
        self.ui.set_window_list(winlist::list());
    }

    fn message(&mut self, m: impl Into<String>) {
        self.last_message = m.into();
        tracing::info!("{}", self.last_message);
        self.update_status();
    }

    fn start(&mut self, game: HWND) {
        let game = winlist::root(game);
        if let Some(why) = is_forbidden_target(game, self.ui.hwnd) {
            self.message(format!("Can't convert {why}: focus or pick a game window."));
            return;
        }
        self.session = None;
        let exe = winlist::exe_of(game);
        let (settings, has_profile) = self.store.settings_for(&exe, &self.config);
        match Session::start(game, settings, has_profile, self.build) {
            Ok(s) => {
                tracing::info!("session started for {} ({})", s.exe, s.title);
                self.enabled = true;
                self.ui.set_checked(ui::ID_ENABLED, true);
                let device = s.display.device_name.clone();
                self.session = Some(s);
                if self
                    .config
                    .restore_hdr_on
                    .as_deref()
                    .is_some_and(|d| d != device)
                {
                    self.restore_hdr();
                }
                self.auto_hdr_on();
                self.sync_ui_from_session();
                self.message(format!(
                    "Running on {}{}.",
                    exe,
                    if has_profile { " (profile loaded)" } else { "" }
                ));
            }
            Err(e) => {
                tracing::error!("start failed: {e:?}");
                self.message(format!("Could not start: {}", e.message()));
            }
        }
    }

    fn stop(&mut self, why: &str) {
        if self.session.take().is_some() {
            self.restore_hdr();
            self.message(format!("Stopped: {why}"));
        }
    }

    /// Display the HDR buttons act on: the game's monitor, else AnyHDR's own.
    fn hdr_device(&self) -> String {
        match &self.session {
            Some(s) => s.display.device_name.clone(),
            None => anyhdr_display::monitor_device_name(anyhdr_display::monitor_for_window(
                self.ui.hwnd,
            )),
        }
    }

    /// "Turn on HDR" button.
    fn turn_on_hdr(&mut self) {
        let dev = self.hdr_device();
        if anyhdr_display::hdr_state(&dev).is_some_and(|st| st.enabled) {
            self.message("Windows HDR is already on for this monitor.");
            return;
        }
        match anyhdr_display::set_hdr(&dev, true) {
            Ok(()) => {
                if let Some(s) = &mut self.session {
                    let _ = s.refresh_display(true);
                }
                self.message("Windows HDR is on. AnyHDR switches to HDR mode in a moment.");
            }
            Err(e) => self.message(format!(
                "Couldn't turn on HDR ({e}). Turn it on yourself: Settings > System > Display > Use HDR, \
                 or press Win + Alt + B on Windows 11."
            )),
        }
    }

    /// "Turn Windows HDR on while enhancing": switch HDR on for the game's
    /// monitor and remember to switch it back off.
    fn auto_hdr_on(&mut self) {
        if !self.config.hdr_while_enhancing {
            return;
        }
        let Some(s) = &mut self.session else { return };
        let d = &s.display;
        if d.hdr_active || !d.hdr_capable_hint {
            return;
        }
        let dev = d.device_name.clone();
        match anyhdr_display::set_hdr(&dev, true) {
            Ok(()) => {
                let _ = s.refresh_display(true);
                self.config.restore_hdr_on = Some(dev);
                let _ = self.store.save_config(&self.config);
                tracing::info!("Windows HDR switched on for the game");
            }
            Err(e) => self.message(format!("Couldn't turn on Windows HDR automatically: {e}")),
        }
    }

    /// Switch HDR back off if AnyHDR switched it on.
    fn restore_hdr(&mut self) {
        if let Some(dev) = self.config.restore_hdr_on.take() {
            match anyhdr_display::set_hdr(&dev, false) {
                Ok(()) => tracing::info!("Windows HDR switched back off for {dev}"),
                Err(e) => tracing::warn!("couldn't switch HDR back off for {dev}: {e}"),
            }
            let _ = self.store.save_config(&self.config);
        }
    }

    fn sync_ui_from_session(&self) {
        if let Some(s) = &self.session {
            let f = s.facts();
            let peak = ConvertSettings {
                peak_nits: None,
                ..s.settings.clone()
            }
            .effective_peak(&f);
            let paper = ConvertSettings {
                paper_white_nits: None,
                ..s.settings.clone()
            }
            .effective_paper_white(&f);
            self.ui.set_settings(&s.settings, peak, paper);
        }
    }

    fn on_settings_changed(&mut self) {
        let s = self.ui.read_settings();
        match &mut self.session {
            Some(sess) => {
                sess.settings = s;
                sess.dirty = true;
            }
            None => self.config.defaults = s,
        }
        self.config.show_stats = self.ui.checked(ui::ID_STATS);
        self.dbg.heatmap = self.ui.checked(ui::ID_HEATMAP);
        self.dbg.split = self.ui.checked(ui::ID_SPLIT);
        self.set_enabled(self.ui.checked(ui::ID_ENABLED));
    }

    fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        self.ui.set_checked(ui::ID_ENABLED, on);
        if let Some(s) = &mut self.session {
            s.dirty = true;
        }
    }

    fn toggle_debug(&mut self, heatmap: bool) {
        if heatmap {
            self.dbg.heatmap = !self.dbg.heatmap;
        } else {
            self.dbg.split = !self.dbg.split;
        }
        self.ui.set_checked(ui::ID_HEATMAP, self.dbg.heatmap);
        self.ui.set_checked(ui::ID_SPLIT, self.dbg.split);
        if let Some(s) = &mut self.session {
            s.dirty = true;
        }
    }

    fn screenshot(&mut self) {
        let dbg = self.dbg;
        let Some(s) = &mut self.session else {
            self.message("Screenshot: nothing is running.");
            return;
        };
        let exe = s.exe.clone();
        match s.screenshot(&dbg) {
            Ok(Some(shot)) => {
                let dir = self.config.screenshot_dir.clone().unwrap_or_else(|| {
                    std::env::var_os("USERPROFILE")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| self.store.dir.clone())
                        .join("Pictures")
                        .join("AnyHDR")
                });
                let stem = format!(
                    "{}_{}",
                    exe.trim_end_matches(".exe"),
                    anyhdr::timefmt::now_stamp()
                );
                let d2 = dir.clone();
                // Encoding takes a while; never block the render loop.
                std::thread::spawn(move || match anyhdr::screenshot::save(&d2, &stem, &shot) {
                    Ok((e, p)) => {
                        tracing::info!("screenshot saved: {} + {}", e.display(), p.display())
                    }
                    Err(e) => tracing::error!("screenshot failed: {e}"),
                });
                self.message(format!("Screenshot saving to {}", dir.display()));
            }
            Ok(None) => self.message("Screenshot: no frame captured yet."),
            Err(e) => self.message(format!("Screenshot failed: {}", e.message())),
        }
    }

    fn save_profile(&mut self) {
        let Some(s) = &mut self.session else {
            self.message("Start a game first; profiles are per executable.");
            return;
        };
        let (exe, settings) = (s.exe.clone(), s.settings.clone());
        s.has_profile = true;
        match self.store.save_profile(&exe, &settings) {
            Ok(()) => self.message(format!("Saved profile for {exe}.")),
            Err(e) => self.message(format!("Could not save profile: {e}")),
        }
    }

    fn tick(&mut self) {
        if let Some(deadline) = self.pick_deadline {
            if Instant::now() >= deadline {
                self.pick_deadline = None;
                let fg = unsafe { GetForegroundWindow() };
                self.start(fg);
            }
        }
        let Some(s) = &mut self.session else { return };
        if !s.is_alive() {
            self.stop("the game window was closed");
            return;
        }
        if let Err(e) = s.refresh_display(false) {
            tracing::warn!("display refresh: {e}");
        }
        let fg = winlist::root(unsafe { GetForegroundWindow() });
        let focused = fg == s.game || fg == self.ui.hwnd || fg == s.overlay.hwnd;
        let visible = self.enabled && (focused || !self.config.hide_when_unfocused);
        if let Err(e) = s.pull_frame() {
            tracing::warn!("capture: {e}");
        }
        s.align(visible);
        if let Err(e) = s.render(&self.dbg, self.config.show_stats) {
            tracing::error!("render: {e:?}");
            let game = s.game;
            self.session = None;
            // Device lost etc.: restart on the same window, but not in a loop.
            let recent = self
                .last_restart
                .map(|t| t.elapsed().as_secs() < 10)
                .unwrap_or(false);
            if recent {
                self.message(format!("Stopped after repeated errors: {}", e.message()));
            } else {
                self.last_restart = Some(Instant::now());
                self.start(game);
            }
        }
    }

    fn update_status(&mut self) {
        let mut lines = vec![];
        match &self.session {
            Some(s) => {
                let d = &s.display;
                lines.push(format!("Game: {}: {}", s.exe, s.title));
                lines.push(format!(
                    "Display {}: Windows HDR {}, peak {:.0} nits (full-frame {:.0}), SDR white {:.0} nits{}",
                    d.device_name,
                    if d.hdr_active { "ON" } else { "off" },
                    d.max_luminance,
                    d.max_full_frame_luminance,
                    d.sdr_white_nits,
                    if d.sdr_white_from_os { "" } else { " (fallback)" }
                ));
                let mode = match s.mode() {
                    ResolvedMode::Hdr => "HDR (scRGB FP16 output)",
                    ResolvedMode::SdrEnhance => "SDR Enhance (8-bit output; not HDR)",
                };
                lines.push(format!("Mode: {mode}. GPU: {}", d.adapter_name));
                if d.hdr_capable_hint && !d.hdr_active {
                    lines.push(
                        "Your monitor supports HDR, but Windows HDR is off, so AnyHDR uses SDR Enhance. \
                         Click Turn on HDR (or press Win + Alt + B on Windows 11)."
                            .into(),
                    );
                }
                if d.hdr_active && s.mode() == ResolvedMode::Hdr {
                    lines.push(
                        "Tip: turn off Windows Auto HDR for this game to avoid double conversion."
                            .into(),
                    );
                }
                for w in &s.warnings {
                    lines.push(w.clone());
                }
                let st = &s.stats;
                self.ui.set_text(
                    ui::ID_STATS_TEXT,
                    &format!(
                        "GPU {:.3} ms · capture→present {:.1} ms · {:.0} fps · dropped {} · presented {}\n{}",
                        st.gpu_ms, st.latency_ms, st.fps, st.dropped, st.presented,
                        if self.enabled { "" } else { "Disabled (overlay hidden)" }
                    ),
                );
                self.tray
                    .set_tooltip(&format!("AnyHDR: {} ({})", s.exe, s.mode_label()));
            }
            None => {
                lines.push("Not running. Pick a window and press Start, or press the toggle hotkey in a game.".into());
                self.ui.set_text(ui::ID_STATS_TEXT, "");
                self.tray.set_tooltip("AnyHDR: idle");
            }
        }
        if let Some(d) = self.pick_deadline {
            let left = d.saturating_duration_since(Instant::now()).as_secs_f32();
            lines.push(format!(
                "Switch to the game now… capturing the foreground window in {left:.0} s"
            ));
        }
        for e in &self.hotkey_errors {
            lines.push(format!("Hotkey problem: {e}"));
        }
        if !self.last_message.is_empty() {
            lines.push(self.last_message.clone());
        }
        self.ui.set_text(ui::ID_STATUS, &lines.join("\n"));
    }

    fn command(&mut self, id: u16, code: u16) {
        match id {
            ui::ID_REFRESH => self.refresh_list(),
            ui::ID_START => match self.ui.selected_window() {
                Some(e) => self.start(e.hwnd),
                None => self.message("No window selected."),
            },
            ui::ID_PICK => {
                self.pick_deadline =
                    Some(Instant::now() + Duration::from_secs(self.config.pick_delay_secs as u64));
                self.update_status();
            }
            ui::ID_STOP => self.stop("stopped by user"),
            ui::ID_HDR_ON => self.turn_on_hdr(),
            ui::ID_AUTO_HDR => {
                self.config.hdr_while_enhancing = self.ui.checked(ui::ID_AUTO_HDR);
                if self.config.hdr_while_enhancing {
                    let _ = self.store.save_config(&self.config);
                    self.auto_hdr_on();
                    self.message(
                        "AnyHDR will turn Windows HDR on while enhancing and back off afterwards.",
                    );
                } else {
                    // Stop managing HDR; leave the current state as it is.
                    self.config.restore_hdr_on = None;
                    let _ = self.store.save_config(&self.config);
                    self.message("AnyHDR won't switch Windows HDR on or off any more.");
                }
            }
            ui::ID_HDR_SETTINGS => unsafe {
                ShellExecuteW(
                    None,
                    w!("open"),
                    w!("ms-settings:display"),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
            },
            ui::ID_MODE | ui::ID_PRESET if code == CBN_SELCHANGE as u16 => {
                self.on_settings_changed()
            }
            ui::ID_PEAK_AUTO
            | ui::ID_PAPER_AUTO
            | ui::ID_GAMMA_FIX
            | ui::ID_DITHER
            | ui::ID_STATS
            | ui::ID_HEATMAP
            | ui::ID_SPLIT
            | ui::ID_ENABLED => self.on_settings_changed(),
            ui::ID_SAVE_PROFILE => self.save_profile(),
            ui::ID_SAVE_DEFAULT => {
                self.config.defaults = self.ui.read_settings();
                match self.store.save_config(&self.config) {
                    Ok(()) => self.message("Saved as default for games without a profile."),
                    Err(e) => self.message(format!("Could not save config: {e}")),
                }
            }
            ui::ID_RESET => {
                let d = ConvertSettings::default();
                self.ui.set_settings(&d, 1000.0, 200.0);
                if let Some(s) = &mut self.session {
                    s.settings = d;
                    s.dirty = true;
                }
                self.sync_ui_from_session();
            }
            ui::ID_SCREENSHOT => self.screenshot(),
            x if x == tray::CMD_SETTINGS => self.ui.show(),
            x if x == tray::CMD_TOGGLE => self.set_enabled(!self.enabled),
            x if x == tray::CMD_SPLIT => self.toggle_debug(false),
            x if x == tray::CMD_HEATMAP => self.toggle_debug(true),
            x if x == tray::CMD_SCREENSHOT => self.screenshot(),
            x if x == tray::CMD_OPEN_FOLDER => unsafe {
                let _ = std::fs::create_dir_all(&self.store.dir);
                let p = HSTRING::from(self.store.dir.as_os_str());
                ShellExecuteW(None, w!("open"), &p, None, None, SW_SHOWNORMAL);
            },
            x if x == tray::CMD_QUIT => self.quit = true,
            _ => {}
        }
    }

    fn hotkey(&mut self, id: i32) {
        match id {
            HK_TOGGLE => {
                if self.session.is_some() {
                    self.set_enabled(!self.enabled);
                } else {
                    // No session yet: convert the window the user is looking at.
                    let fg = unsafe { GetForegroundWindow() };
                    self.start(fg);
                }
            }
            HK_SPLIT => self.toggle_debug(false),
            HK_HEATMAP => self.toggle_debug(true),
            HK_SCREENSHOT => self.screenshot(),
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Messages that act on the app; if the app is busy (re-entrant call), re-post.
    let handled = match msg {
        WM_COMMAND => {
            let id = (wp.0 & 0xffff) as u16;
            let code = ((wp.0 >> 16) & 0xffff) as u16;
            Some(with_app(|a| a.command(id, code)))
        }
        WM_HSCROLL => {
            let id = GetDlgCtrlID(HWND(lp.0 as *mut _)) as u16;
            Some(with_app(|a| {
                if let Some(d) = Ui::is_slider(id) {
                    a.ui.update_value_label(&d);
                }
                a.on_settings_changed();
            }))
        }
        WM_HOTKEY => Some(with_app(|a| a.hotkey(wp.0 as i32))),
        WM_TIMER if wp.0 == TIMER_UI => Some(with_app(|a| a.update_status())),
        WM_DISPLAYCHANGE => Some(with_app(|a| {
            if let Some(s) = &mut a.session {
                let _ = s.refresh_display(true);
            }
        })),
        tray::WM_TRAY => {
            let ev = (lp.0 & 0xffff) as u32;
            Some(with_app(|a| match ev {
                WM_LBUTTONDBLCLK | WM_LBUTTONUP => a.ui.show(),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    a.tray
                        .show_menu(a.ui.hwnd, a.enabled, a.dbg.split, a.dbg.heatmap)
                }
                _ => {}
            }))
        }
        WM_CLOSE => {
            // While converting, closing hides to the tray; when idle it quits.
            let running = with_app(|a| a.session.is_some()).unwrap_or(false);
            if running {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => None,
    };
    match handled {
        Some(Some(())) => LRESULT(0),
        Some(None) if msg == WM_TIMER || msg == WM_DISPLAYCHANGE => LRESULT(0),
        Some(None) => {
            // Busy: try again shortly (tray menu commands arrive re-entrantly).
            let _ = PostMessageW(Some(hwnd), msg, wp, lp);
            LRESULT(0)
        }
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
