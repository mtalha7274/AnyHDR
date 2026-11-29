//! gamescope HDR settings for Game Mode (plan B1).
//!
//! gamescope already converts SDR to HDR (inverse tone mapping). AnyHDR picks
//! the values from the same presets as the desktop apps and produces the
//! gamescope arguments, the Steam launch options, or a ScopeBuddy config.

/// Look presets, shared wording with the Windows and Mac apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Subtle,
    Balanced,
    Vivid,
}

impl Preset {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "subtle" => Some(Preset::Subtle),
            "balanced" => Some(Preset::Balanced),
            "vivid" => Some(Preset::Vivid),
            _ => None,
        }
    }

    /// Fraction of the way from paper white to peak that highlights reach.
    fn reach(self) -> f32 {
        match self {
            Preset::Subtle => 0.4,
            Preset::Balanced => 0.7,
            Preset::Vivid => 1.0,
        }
    }
}

pub const PEAK_RANGE: (f32, f32) = (400.0, 4000.0);
pub const PAPER_WHITE_RANGE: (f32, f32) = (80.0, 500.0);
/// gamescope's reference level for SDR input to the ITM (its default).
pub const ITM_SDR_NITS: u32 = 100;

/// The gamescope values AnyHDR manages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdrSettings {
    /// `--hdr-sdr-content-nits`: brightness of normal (SDR) content.
    pub sdr_content_nits: u32,
    /// `--hdr-itm-sdr-nits`
    pub itm_sdr_nits: u32,
    /// `--hdr-itm-target-nits`: how bright converted highlights may get.
    pub itm_target_nits: u32,
}

impl HdrSettings {
    pub fn from_preset(preset: Preset, peak: f32, paper_white: f32) -> Self {
        let clamp =
            |v: f32, r: (f32, f32), d: f32| if v.is_finite() { v.clamp(r.0, r.1) } else { d };
        let peak = clamp(peak, PEAK_RANGE, 1000.0);
        let paper = clamp(paper_white, PAPER_WHITE_RANGE, 203.0).min(peak);
        let target = paper + (peak - paper) * preset.reach();
        HdrSettings {
            sdr_content_nits: paper.round() as u32,
            itm_sdr_nits: ITM_SDR_NITS,
            itm_target_nits: target.round() as u32,
        }
    }

    /// gamescope arguments, one token per element (never joined into a shell string
    /// before quoting).
    pub fn args(&self) -> Vec<String> {
        vec![
            "--hdr-enabled".into(),
            "--hdr-itm-enable".into(),
            "--hdr-sdr-content-nits".into(),
            self.sdr_content_nits.to_string(),
            "--hdr-itm-sdr-nits".into(),
            self.itm_sdr_nits.to_string(),
            "--hdr-itm-target-nits".into(),
            self.itm_target_nits.to_string(),
        ]
    }

    /// Steam launch options for running a game inside its own gamescope
    /// (desktop mode or distros without ScopeBuddy).
    pub fn launch_options_gamescope(&self) -> String {
        format!("gamescope {} -f -- %command%", self.args().join(" "))
    }
}

/// Launch options when ScopeBuddy holds the arguments (Bazzite).
pub const LAUNCH_OPTIONS_SCOPEBUDDY: &str = "scb -- %command%";

/// Flags AnyHDR adds and removes. `true` = takes a value.
pub const MANAGED_FLAGS: [(&str, bool); 5] = [
    ("--hdr-enabled", false),
    ("--hdr-itm-enable", false),
    ("--hdr-sdr-content-nits", true),
    ("--hdr-itm-sdr-nits", true),
    ("--hdr-itm-target-nits", true),
];

/// Remove every managed flag (with its value; `--flag=value` too).
pub fn strip_managed(tokens: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        let name = t.split('=').next().unwrap_or(t);
        match MANAGED_FLAGS.iter().find(|(f, _)| *f == name) {
            Some((_, takes_value)) => {
                i += if *takes_value && !t.contains('=') {
                    2
                } else {
                    1
                };
            }
            None => {
                out.push(t.clone());
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_order_and_bounds() {
        let s = HdrSettings::from_preset(Preset::Subtle, 1000.0, 200.0);
        let b = HdrSettings::from_preset(Preset::Balanced, 1000.0, 200.0);
        let v = HdrSettings::from_preset(Preset::Vivid, 1000.0, 200.0);
        assert!(s.itm_target_nits < b.itm_target_nits && b.itm_target_nits < v.itm_target_nits);
        assert_eq!(v.itm_target_nits, 1000);
        assert_eq!(b.sdr_content_nits, 200);
        // Garbage in, sane values out.
        let x = HdrSettings::from_preset(Preset::Vivid, f32::NAN, 99999.0);
        assert_eq!((x.itm_target_nits, x.sdr_content_nits), (1000, 500));
        // Paper white never above peak.
        let y = HdrSettings::from_preset(Preset::Vivid, 400.0, 500.0);
        assert!(y.sdr_content_nits <= y.itm_target_nits);
    }

    #[test]
    fn args_and_launch_options() {
        let h = HdrSettings::from_preset(Preset::Balanced, 1000.0, 203.0);
        let a = h.args();
        assert_eq!(a[0], "--hdr-enabled");
        assert!(h.launch_options_gamescope().ends_with("-- %command%"));
        // Every token is shell-safe.
        for t in &a {
            assert!(
                t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                "{t}"
            );
        }
    }

    #[test]
    fn strip_removes_only_ours() {
        let t: Vec<String> =
            "-w 1920 -h 1080 --hdr-enabled --hdr-itm-target-nits 900 -f --hdr-sdr-content-nits=300"
                .split(' ')
                .map(String::from)
                .collect();
        assert_eq!(strip_managed(&t), vec!["-w", "1920", "-h", "1080", "-f"]);
    }
}
