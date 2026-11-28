//! One active conversion: game window → capture → convert → overlay.

use super::overlay::Overlay;
use super::util::{qpc_100ns, rect_size};
use super::winlist;
use anyhdr::screenshot::{Kind, Shot};
use anyhdr::settings::{ConvertSettings, DebugView, DisplayFacts, ResolvedMode};
use anyhdr::stats::Stats;
use anyhdr_capture::Capture;
use anyhdr_color::params::{GpuParams, FLAG_DITHER, FLAG_TEXT, OUTPUT_LINEAR, OUTPUT_SCRGB};
use anyhdr_display::DisplayInfo;
use anyhdr_render::swapchain::{OutputKind, Swapchain};
use anyhdr_render::timing::GpuTimer;
use anyhdr_render::{gpu::texture_size, ConversionStage, Gpu, ShaderStage};
use std::time::Instant;
use windows::core::Result;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, HMONITOR};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::WindowsAndMessaging::*;

struct Source {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    size: (u32, u32),
    format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
}

pub struct Session {
    pub game: HWND,
    pub exe: String,
    pub title: String,
    pub settings: ConvertSettings,
    pub has_profile: bool,
    pub display: DisplayInfo,
    pub hmon: HMONITOR,
    gpu: Gpu,
    stage: Box<dyn ConversionStage>,
    timer: GpuTimer,
    capture: Capture,
    pub overlay: Overlay,
    swapchain: Option<Swapchain>,
    pub sc_ready: bool,
    source: Option<Source>,
    last_ts: i64,
    pending_frames: u32,
    pub dirty: bool,
    pub stats: Stats,
    last_display_check: Instant,
    pub warnings: Vec<String>,
}

pub fn client_rect_screen(hwnd: HWND) -> RECT {
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        let mut p = POINT::default();
        let _ = ClientToScreen(hwnd, &mut p);
        RECT {
            left: p.x,
            top: p.y,
            right: p.x + r.right,
            bottom: p.y + r.bottom,
        }
    }
}

impl Session {
    pub fn start(
        game: HWND,
        settings: ConvertSettings,
        has_profile: bool,
        build: u32,
    ) -> Result<Self> {
        let hmon = anyhdr_display::monitor_for_window(game);
        let display = anyhdr_display::query_monitor(hmon);
        let dinfo = &display;
        tracing::info!("display: {:?}", dinfo);
        let adapter = anyhdr_display::find_output(hmon)
            .ok()
            .flatten()
            .map(|(a, _)| a);
        let gpu = match adapter.as_ref().map(|a| Gpu::new(Some(a))) {
            Some(Ok(g)) => g,
            _ => Gpu::new(None)?,
        };
        tracing::info!("GPU: {}", gpu.adapter_name);
        let stage = Box::new(ShaderStage::new(&gpu)?);
        let timer = GpuTimer::new(&gpu)?;
        let capture = Capture::new(&gpu.device, game, display.hdr_active)?;
        let overlay = Overlay::new(build)?;
        let mut warnings = vec![];
        if !overlay.excluded_from_capture {
            warnings.push(
                "Overlay could not be excluded from capture (needs Windows 10 2004+).".into(),
            );
        }
        if !capture.flags.border_disabled {
            warnings.push("Yellow capture border cannot be hidden on this Windows build.".into());
        }
        let exe = winlist::exe_of(game);
        Ok(Self {
            game,
            title: winlist::title_of(game),
            exe,
            settings,
            has_profile,
            display,
            hmon,
            gpu,
            stage,
            timer,
            capture,
            overlay,
            swapchain: None,
            sc_ready: false,
            source: None,
            last_ts: 0,
            pending_frames: 0,
            dirty: false,
            stats: Stats::default(),
            last_display_check: Instant::now(),
            warnings,
        })
    }

    pub fn facts(&self) -> DisplayFacts {
        DisplayFacts {
            hdr_active: self.display.hdr_active,
            max_luminance: self.display.max_luminance,
            sdr_white_nits: self.display.sdr_white_nits,
        }
    }

    pub fn mode(&self) -> ResolvedMode {
        self.settings.resolve_mode(&self.facts())
    }

    pub fn mode_label(&self) -> &'static str {
        match self.mode() {
            ResolvedMode::Hdr => match self.settings.preset {
                anyhdr::settings::HdrPreset::Game => "HDR GAME",
                anyhdr::settings::HdrPreset::Broadcast => "HDR BT2446A",
            },
            ResolvedMode::SdrEnhance => "SDR ENHANCE",
        }
    }

    pub fn capture_event(&self) -> HANDLE {
        self.capture.event()
    }

    pub fn swapchain_waitable(&self) -> Option<HANDLE> {
        self.swapchain.as_ref().map(|s| s.waitable)
    }

    pub fn is_alive(&self) -> bool {
        unsafe { IsWindow(Some(self.game)).as_bool() && !self.capture.is_closed() }
    }

    /// Re-query the display (monitor change, WM_DISPLAYCHANGE, or every 2 s).
    pub fn refresh_display(&mut self, force: bool) -> Result<()> {
        let hmon = anyhdr_display::monitor_for_window(self.game);
        if !force && hmon == self.hmon && self.last_display_check.elapsed().as_secs() < 2 {
            return Ok(());
        }
        self.last_display_check = Instant::now();
        let info = anyhdr_display::query_monitor(hmon);
        if info != self.display || hmon != self.hmon {
            tracing::info!("display changed: {info:?}");
            if info.hdr_active != self.display.hdr_active {
                self.capture.set_fp16(info.hdr_active)?;
                self.source = None;
            }
            self.display = info;
            self.hmon = hmon;
            self.dirty = true;
        }
        Ok(())
    }

    /// Keep the overlay on the game's client area; decide visibility.
    pub fn align(&mut self, want_visible: bool) {
        let iconic = unsafe { IsIconic(self.game).as_bool() };
        let r = client_rect_screen(self.game);
        let (w, h) = rect_size(&r);
        self.overlay.place(r);
        let show = want_visible && !iconic && w > 0 && h > 0 && self.source.is_some();
        if show && !self.overlay.visible {
            self.dirty = true;
        }
        self.overlay.show(show);
    }

    /// Fetch the newest captured frame (drops stale ones) into the source texture.
    pub fn pull_frame(&mut self) -> Result<bool> {
        let Some(frame) = self.capture.latest_frame()? else {
            return Ok(false);
        };
        self.stats.dropped += frame.dropped as u64 + self.pending_frames as u64;
        let (bx, size) = anyhdr_capture::client_box(self.game, frame.content_size);
        if size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }
        let (_, _, format) = texture_size(&frame.texture);
        let recreate = self
            .source
            .as_ref()
            .map(|s| s.size != size || s.format != format)
            .unwrap_or(true);
        if recreate {
            let tex = self.gpu.texture(size.0, size.1, format, false, None)?;
            let srv = self.gpu.srv(&tex)?;
            self.source = Some(Source {
                tex,
                srv,
                size,
                format,
            });
        }
        let src = self.source.as_ref().unwrap();
        unsafe {
            self.gpu.context.CopySubresourceRegion(
                &src.tex,
                0,
                0,
                0,
                0,
                &frame.texture,
                0,
                Some(&bx),
            );
        }
        self.last_ts = frame.timestamp_100ns;
        // A frame copied but not yet presented counts as dropped if replaced.
        self.pending_frames = 1;
        self.dirty = true;
        Ok(true)
    }

    fn params(&self, w: u32, h: u32, dbg: &DebugView, show_stats: bool) -> GpuParams {
        let mut p = self
            .settings
            .to_gpu(&self.facts(), self.capture.is_fp16(), w, h, dbg);
        if show_stats {
            let l = self.stats.lines(self.mode_label(), p.peak, p.paper_white);
            p.set_text(&[&l[0], &l[1], &l[2]]);
        }
        p
    }

    /// Check the waitable without blocking.
    pub fn poll_swapchain_ready(&mut self) {
        if let Some(sc) = &self.swapchain {
            if !self.sc_ready && unsafe { WaitForSingleObject(sc.waitable, 0) } == WAIT_OBJECT_0 {
                self.sc_ready = true;
            }
        }
    }

    /// Convert + present if there is something new and the swapchain is ready.
    pub fn render(&mut self, dbg: &DebugView, show_stats: bool) -> Result<()> {
        if !self.dirty || !self.overlay.visible {
            return Ok(());
        }
        let Some(src) = &self.source else {
            return Ok(());
        };
        let size = src.size;
        let kind = match self.mode() {
            ResolvedMode::Hdr => OutputKind::ScRgb,
            ResolvedMode::SdrEnhance => OutputKind::Sdr,
        };
        if self
            .swapchain
            .as_ref()
            .map(|s| s.kind != kind)
            .unwrap_or(true)
        {
            // A window can hold one flip swapchain: release the old one first.
            self.swapchain = None;
            unsafe {
                self.gpu.context.ClearState();
                self.gpu.context.Flush();
            }
            let sc = Swapchain::new(&self.gpu, self.overlay.hwnd, size, kind)?;
            if !sc.color_space_ok {
                self.warnings.push(format!(
                    "Swapchain colour space for {kind:?} not supported."
                ));
            }
            self.swapchain = Some(sc);
            self.sc_ready = false;
        }
        self.poll_swapchain_ready();
        if !self.sc_ready {
            return Ok(());
        }
        let p = self.params(size.0, size.1, dbg, show_stats);
        let srv = self.source.as_ref().unwrap().srv.clone();
        let sc = self.swapchain.as_mut().unwrap();
        sc.resize(size)?;
        let rtv = sc.rtv(&self.gpu)?;
        let (gpu, stage) = (&self.gpu, &mut self.stage);
        self.timer
            .measure(gpu, || stage.convert(gpu, &srv, &rtv, &p))?;
        let hr = sc.present();
        self.sc_ready = false;
        self.dirty = false;
        self.pending_frames = 0;
        if hr == DXGI_ERROR_DEVICE_REMOVED || hr == DXGI_ERROR_DEVICE_RESET {
            return Err(windows::core::Error::new(hr, "GPU device lost"));
        }
        let lat = (qpc_100ns() - self.last_ts) as f64 / 10_000.0;
        self.stats.on_present(Some(lat));
        self.timer.poll(&self.gpu);
        self.stats.gpu_ms = self.timer.avg_ms;
        Ok(())
    }

    /// Render the current source offscreen at full float precision and read it back.
    pub fn screenshot(&mut self, dbg: &DebugView) -> Result<Option<Shot>> {
        let Some(src) = &self.source else {
            return Ok(None);
        };
        let (w, h) = src.size;
        let srv = src.srv.clone();
        let mut p = self.params(w, h, dbg, false);
        let hdr = self.mode() == ResolvedMode::Hdr;
        p.output_mode = if hdr { OUTPUT_SCRGB } else { OUTPUT_LINEAR };
        p.set(FLAG_DITHER, false);
        p.set(FLAG_TEXT, false);
        let dst = self.gpu.texture(
            w,
            h,
            windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16B16A16_FLOAT,
            true,
            None,
        )?;
        let rtv = self.gpu.rtv(&dst)?;
        self.stage.convert(&self.gpu, &srv, &rtv, &p)?;
        let (w, h, data) = anyhdr_render::readback::read_rgba_f32(&self.gpu, &dst)?;
        self.dirty = true;
        Ok(Some(Shot {
            width: w,
            height: h,
            data,
            kind: if hdr { Kind::HdrScRgb } else { Kind::SdrLinear },
            paper_white: p.paper_white,
        }))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.swapchain = None;
        unsafe { self.gpu.context.ClearState() };
    }
}

#[allow(dead_code)]
fn _assert_adapter(_: &IDXGIAdapter1) {}
