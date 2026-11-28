//! User-facing settings and their mapping to shader parameters.

use anyhdr_color::params::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    /// HDR when Windows HDR is on for the game's monitor, else SDR Enhance.
    #[default]
    Auto,
    Hdr,
    SdrEnhance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HdrPreset {
    #[default]
    Game,
    Broadcast,
}

/// Conversion settings; stored per game (profile) and as the global default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvertSettings {
    pub mode: Mode,
    pub preset: HdrPreset,
    /// None = display MaxLuminance (clamped 400–2000).
    pub peak_nits: Option<f32>,
    /// None = Windows SDR white level (HDR on) or 200.
    pub paper_white_nits: Option<f32>,
    pub highlight_strength: f32,
    pub highlight_threshold: f32,
    pub saturation: f32,
    pub black_level: f32,
    pub gamma: f32,
    pub gamma_fix: bool,
    pub wide_gamut: f32,
    pub sdr_strength: f32,
    pub dither: bool,
}

impl Default for ConvertSettings {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            preset: HdrPreset::Game,
            peak_nits: None,
            paper_white_nits: None,
            highlight_strength: 0.75,
            highlight_threshold: 0.7,
            saturation: 1.0,
            black_level: 0.0,
            gamma: 1.0,
            gamma_fix: true,
            wide_gamut: 0.0,
            sdr_strength: 0.5,
            dither: true,
        }
    }
}

/// Slider ranges (UI and validation).
pub mod ranges {
    pub const PEAK: (f32, f32) = (400.0, 2000.0);
    pub const PAPER_WHITE: (f32, f32) = (80.0, 500.0);
    pub const STRENGTH: (f32, f32) = (0.0, 1.0);
    pub const THRESHOLD: (f32, f32) = (0.5, 0.9);
    pub const SATURATION: (f32, f32) = (0.5, 1.5);
    pub const BLACK_LEVEL: (f32, f32) = (-0.05, 0.10);
    pub const GAMMA: (f32, f32) = (0.8, 1.2);
    pub const WIDE_GAMUT: (f32, f32) = (0.0, 1.0);
    pub const SDR_STRENGTH: (f32, f32) = (0.0, 1.0);
}

impl ConvertSettings {
    /// Clamp every value into its valid range (profiles are user-editable JSON).
    pub fn sanitized(&self) -> Self {
        use ranges::*;
        let c = |v: f32, r: (f32, f32), d: f32| if v.is_finite() { v.clamp(r.0, r.1) } else { d };
        let d = Self::default();
        Self {
            peak_nits: self.peak_nits.map(|v| c(v, PEAK, 1000.0)),
            paper_white_nits: self.paper_white_nits.map(|v| c(v, PAPER_WHITE, 200.0)),
            highlight_strength: c(self.highlight_strength, STRENGTH, d.highlight_strength),
            highlight_threshold: c(self.highlight_threshold, THRESHOLD, d.highlight_threshold),
            saturation: c(self.saturation, SATURATION, 1.0),
            black_level: c(self.black_level, BLACK_LEVEL, 0.0),
            gamma: c(self.gamma, GAMMA, 1.0),
            wide_gamut: c(self.wide_gamut, WIDE_GAMUT, 0.0),
            sdr_strength: c(self.sdr_strength, SDR_STRENGTH, d.sdr_strength),
            ..self.clone()
        }
    }
}

/// Display facts the mapping needs (filled from `anyhdr-display` on Windows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayFacts {
    pub hdr_active: bool,
    pub max_luminance: f32,
    pub sdr_white_nits: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedMode {
    Hdr,
    SdrEnhance,
}

/// Debug view toggles (not stored in profiles).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DebugView {
    pub heatmap: bool,
    pub split: bool,
    pub split_pos: f32,
}

impl ConvertSettings {
    pub fn resolve_mode(&self, d: &DisplayFacts) -> ResolvedMode {
        match self.mode {
            Mode::Auto if d.hdr_active => ResolvedMode::Hdr,
            Mode::Auto => ResolvedMode::SdrEnhance,
            Mode::Hdr => ResolvedMode::Hdr,
            Mode::SdrEnhance => ResolvedMode::SdrEnhance,
        }
    }

    pub fn effective_peak(&self, d: &DisplayFacts) -> f32 {
        let r = ranges::PEAK;
        self.peak_nits
            .unwrap_or(if d.max_luminance > 0.0 {
                d.max_luminance
            } else {
                1000.0
            })
            .clamp(r.0, r.1)
    }

    pub fn effective_paper_white(&self, d: &DisplayFacts) -> f32 {
        let r = ranges::PAPER_WHITE;
        self.paper_white_nits
            .unwrap_or(if d.hdr_active {
                d.sdr_white_nits
            } else {
                200.0
            })
            .clamp(r.0, r.1)
    }

    /// Build the shader constants. `capture_is_fp16` = the capture delivers
    /// scRGB FP16 (Windows HDR on); `output_hdr` = scRGB swapchain.
    pub fn to_gpu(
        &self,
        d: &DisplayFacts,
        capture_is_fp16: bool,
        width: u32,
        height: u32,
        dbg: &DebugView,
    ) -> GpuParams {
        let s = self.sanitized();
        let mode = s.resolve_mode(d);
        let mut p = GpuParams {
            sdr_white_scale: d.sdr_white_nits.max(1.0) / 80.0,
            paper_white: s.effective_paper_white(d),
            peak: s.effective_peak(d),
            threshold: s.highlight_threshold,
            strength: s.highlight_strength,
            saturation: s.saturation,
            black_level: s.black_level,
            gamma: s.gamma,
            wide_gamut: s.wide_gamut,
            sdr_strength: s.sdr_strength,
            split_pos: if dbg.split {
                dbg.split_pos.clamp(0.0, 1.0)
            } else {
                -1.0
            },
            input_mode: if capture_is_fp16 {
                INPUT_SCRGB
            } else {
                INPUT_UNORM
            },
            output_mode: match mode {
                ResolvedMode::Hdr => OUTPUT_SCRGB,
                ResolvedMode::SdrEnhance => OUTPUT_UNORM_G22,
            },
            tone_mode: match mode {
                ResolvedMode::Hdr => TONE_HDR,
                ResolvedMode::SdrEnhance => TONE_SDR_ENHANCE,
            },
            flags: 0,
            width,
            height,
            ..Default::default()
        };
        p.set(FLAG_GAMMA_FIX, s.gamma_fix);
        p.set(FLAG_DITHER, s.dither);
        p.set(FLAG_BROADCAST, s.preset == HdrPreset::Broadcast);
        p.set(FLAG_HEATMAP, dbg.heatmap);
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HDR: DisplayFacts = DisplayFacts {
        hdr_active: true,
        max_luminance: 800.0,
        sdr_white_nits: 240.0,
    };
    const SDR: DisplayFacts = DisplayFacts {
        hdr_active: false,
        max_luminance: 250.0,
        sdr_white_nits: 80.0,
    };

    #[test]
    fn auto_mode_follows_display() {
        let s = ConvertSettings::default();
        let p = s.to_gpu(&HDR, true, 10, 10, &DebugView::default());
        assert_eq!(
            (p.tone_mode, p.output_mode, p.input_mode),
            (TONE_HDR, OUTPUT_SCRGB, INPUT_SCRGB)
        );
        assert_eq!(
            (p.peak, p.paper_white, p.sdr_white_scale),
            (800.0, 240.0, 3.0)
        );
        let p = s.to_gpu(&SDR, false, 10, 10, &DebugView::default());
        assert_eq!(
            (p.tone_mode, p.output_mode, p.input_mode),
            (TONE_SDR_ENHANCE, OUTPUT_UNORM_G22, INPUT_UNORM)
        );
        // Peak from an SDR panel is clamped into the HDR range (used by the heatmap).
        assert_eq!(p.peak, 400.0);
        assert_eq!(p.paper_white, 200.0);
        assert!(p.split_pos < 0.0);
    }

    #[test]
    fn overrides_and_sanitising() {
        let s = ConvertSettings {
            peak_nits: Some(5000.0),
            paper_white_nits: Some(150.0),
            saturation: f32::NAN,
            preset: HdrPreset::Broadcast,
            ..Default::default()
        };
        let p = s.to_gpu(
            &HDR,
            true,
            1,
            1,
            &DebugView {
                heatmap: true,
                split: true,
                split_pos: 0.5,
            },
        );
        assert_eq!(
            (p.peak, p.paper_white, p.saturation, p.split_pos),
            (2000.0, 150.0, 1.0, 0.5)
        );
        assert!(p.has(FLAG_BROADCAST) && p.has(FLAG_HEATMAP) && p.has(FLAG_GAMMA_FIX));
    }

    #[test]
    fn json_round_trip_and_partial_json() {
        let s = ConvertSettings {
            mode: Mode::Hdr,
            peak_nits: Some(1200.0),
            ..Default::default()
        };
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<ConvertSettings>(&j).unwrap(), s);
        // Missing fields fall back to defaults (forward compatible profiles).
        let p: ConvertSettings = serde_json::from_str(r#"{"saturation": 1.2}"#).unwrap();
        assert_eq!(p.saturation, 1.2);
        assert_eq!(
            p.highlight_strength,
            ConvertSettings::default().highlight_strength
        );
    }
}
