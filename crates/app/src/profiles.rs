//! Config and per-game profiles: JSON files in `%APPDATA%\AnyHDR\`.
//!
//! * `config.json`, app config (hotkeys, defaults, UI prefs)
//! * `profiles/<exe>.json`, `ConvertSettings` for one executable (lower-case name)

use crate::settings::ConvertSettings;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: String,
    pub split: String,
    pub heatmap: String,
    pub screenshot: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle: "Ctrl+Alt+H".into(),
            split: "Ctrl+Alt+S".into(),
            heatmap: "Ctrl+Alt+D".into(),
            screenshot: "Ctrl+Alt+P".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkeys: Hotkeys,
    /// "Pick foreground window after N seconds".
    pub pick_delay_secs: u32,
    /// Stats readout drawn in the overlay.
    pub show_stats: bool,
    /// None = `%USERPROFILE%\Pictures\AnyHDR`.
    pub screenshot_dir: Option<PathBuf>,
    /// Settings for games without a profile.
    pub defaults: ConvertSettings,
    /// Hide the overlay when the game is not the foreground window.
    pub hide_when_unfocused: bool,
    /// Turn Windows HDR on while a game is enhanced, and back off afterwards.
    pub hdr_while_enhancing: bool,
    /// Display whose HDR AnyHDR switched on and must switch off again (kept on
    /// disk so a crash or forced quit is cleaned up on the next launch).
    pub restore_hdr_on: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkeys: Hotkeys::default(),
            pick_delay_secs: 3,
            show_stats: true,
            screenshot_dir: None,
            defaults: ConvertSettings::default(),
            hide_when_unfocused: true,
            hdr_while_enhancing: false,
            restore_hdr_on: None,
        }
    }
}

/// `%APPDATA%\AnyHDR` (or `$HOME/.config/AnyHDR` elsewhere, for tests).
pub fn default_dir() -> PathBuf {
    if let Some(a) = std::env::var_os("APPDATA") {
        PathBuf::from(a).join("AnyHDR")
    } else {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| ".".into());
        home.join(".config").join("AnyHDR")
    }
}

/// Safe, case-insensitive file stem for an executable name ("Game.EXE" → "game.exe").
pub fn profile_key(exe: &str) -> String {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    let k: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "._- ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if k.trim_matches(['.', ' ']).is_empty() {
        "_unnamed".into()
    } else {
        k
    }
}

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    pub fn profile_path(&self, exe: &str) -> PathBuf {
        self.dir
            .join("profiles")
            .join(format!("{}.json", profile_key(exe)))
    }

    /// Missing or broken config → defaults (a broken file is kept as `.bak`).
    pub fn load_config(&self) -> AppConfig {
        read_json(&self.config_path()).unwrap_or_default()
    }

    pub fn save_config(&self, c: &AppConfig) -> std::io::Result<()> {
        write_json(&self.config_path(), c)
    }

    pub fn load_profile(&self, exe: &str) -> Option<ConvertSettings> {
        read_json::<ConvertSettings>(&self.profile_path(exe)).map(|s| s.sanitized())
    }

    pub fn save_profile(&self, exe: &str, s: &ConvertSettings) -> std::io::Result<()> {
        write_json(&self.profile_path(exe), s)
    }

    pub fn delete_profile(&self, exe: &str) -> std::io::Result<()> {
        std::fs::remove_file(self.profile_path(exe))
    }

    /// Settings for `exe`: its profile, else the configured defaults.
    pub fn settings_for(&self, exe: &str, cfg: &AppConfig) -> (ConvertSettings, bool) {
        match self.load_profile(exe) {
            Some(s) => (s, true),
            None => (cfg.defaults.sanitized(), false),
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("invalid JSON in {}: {e}; using defaults", path.display());
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
            None
        }
    }
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(v)?)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(
            profile_key(r"C:\Games\Elden Ring\eldenring.EXE"),
            "eldenring.exe"
        );
        assert_eq!(profile_key("a/b:c?.exe"), "b_c_.exe");
        assert_eq!(profile_key(".."), "_unnamed");
    }

    #[test]
    fn round_trip_profiles_and_config() {
        let dir = tempdir_lite::tempdir().unwrap();
        let store = Store::new(dir.path());
        let cfg = store.load_config();
        assert_eq!(cfg, AppConfig::default());
        let mut c2 = cfg.clone();
        c2.hotkeys.toggle = "Ctrl+Shift+F9".into();
        store.save_config(&c2).unwrap();
        assert_eq!(store.load_config(), c2);

        assert!(store.load_profile("Game.exe").is_none());
        let (s, has) = store.settings_for("Game.exe", &c2);
        assert!(!has);
        let s = ConvertSettings {
            saturation: 1.25,
            ..s
        };
        store.save_profile("Game.exe", &s).unwrap();
        let (s2, has) = store.settings_for("GAME.EXE", &c2);
        assert!(has);
        assert_eq!(s2, s);
        store.delete_profile("game.exe").unwrap();
        assert!(store.load_profile("game.exe").is_none());
    }

    #[test]
    fn broken_json_falls_back() {
        let dir = tempdir_lite::tempdir().unwrap();
        let store = Store::new(dir.path());
        std::fs::write(dir.path().join("config.json"), "{ nope").unwrap();
        assert_eq!(store.load_config(), AppConfig::default());
        assert!(dir.path().join("config.json.bak").exists());
    }
}
