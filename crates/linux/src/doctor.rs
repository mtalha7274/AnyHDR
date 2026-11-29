//! Environment detection: which distro, which session, which AnyHDR mode
//! applies, and the next step for the user. Pure logic on a snapshot so it
//! is unit-tested; `Snapshot::current()` reads the real system.

use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Contents of /etc/os-release.
    pub os_release: String,
    pub env: HashMap<String, String>,
    /// `scb` (ScopeBuddy) found on PATH.
    pub has_scopebuddy: bool,
    /// `gamescope` found on PATH.
    pub has_gamescope: bool,
    /// Running inside a Flatpak sandbox.
    pub in_flatpak: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distro {
    SteamOs,
    Bazzite,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    /// Game mode: Steam inside a gamescope session.
    GameMode,
    WaylandDesktop,
    X11Desktop,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub distro: Distro,
    pub distro_name: String,
    pub session: Session,
    pub desktop: String,
    pub has_scopebuddy: bool,
    pub has_gamescope: bool,
    pub in_flatpak: bool,
    pub advice: Vec<String>,
}

fn os_field(os: &str, key: &str) -> Option<String> {
    os.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}=")))
        .map(|v| v.trim().trim_matches('"').to_string())
}

pub fn analyze(s: &Snapshot) -> Report {
    let id = os_field(&s.os_release, "ID")
        .unwrap_or_default()
        .to_lowercase();
    let name = os_field(&s.os_release, "PRETTY_NAME")
        .or_else(|| os_field(&s.os_release, "NAME"))
        .unwrap_or_else(|| "Linux".into());
    let lower_all = s.os_release.to_lowercase();
    let distro = if id == "steamos" {
        Distro::SteamOs
    } else if id == "bazzite" || lower_all.contains("bazzite") {
        Distro::Bazzite
    } else {
        Distro::Other
    };
    let get = |k: &str| s.env.get(k).map(|v| v.to_lowercase()).unwrap_or_default();
    let desktop = s
        .env
        .get("XDG_CURRENT_DESKTOP")
        .cloned()
        .unwrap_or_default();
    let session = if get("XDG_SESSION_DESKTOP") == "gamescope"
        || get("XDG_CURRENT_DESKTOP") == "gamescope"
        || s.env.contains_key("GAMESCOPE_WAYLAND_DISPLAY")
    {
        Session::GameMode
    } else if get("XDG_SESSION_TYPE") == "wayland" || s.env.contains_key("WAYLAND_DISPLAY") {
        Session::WaylandDesktop
    } else if get("XDG_SESSION_TYPE") == "x11" || s.env.contains_key("DISPLAY") {
        Session::X11Desktop
    } else {
        Session::Unknown
    };

    let mut advice = Vec::new();
    match session {
        Session::GameMode => advice.push(
            "You are in Game Mode. Overlays are not possible here; AnyHDR sets up gamescope's own SDR to HDR \
             conversion per game instead. Run `anyhdr-linux gamemode show` from Desktop Mode or a terminal."
                .into(),
        ),
        Session::WaylandDesktop => {
            if desktop.to_lowercase().contains("kde") {
                advice.push(
                    "KDE Plasma on Wayland: the AnyHDR desktop overlay is supported here (fullscreen and borderless \
                     games). HDR output needs HDR turned on in System Settings > Display."
                        .into(),
                )
            } else if desktop.to_lowercase().contains("gnome") {
                advice.push(
                    "GNOME on Wayland: the AnyHDR overlay works with fullscreen or borderless games only \
                     (GNOME has no API for windows on top of other windows)."
                        .into(),
                )
            } else {
                advice.push(format!(
                    "Wayland desktop '{desktop}': the overlay needs the wlr-layer-shell protocol; support depends on \
                     your compositor."
                ))
            }
        }
        Session::X11Desktop => advice.push(
            "X11 session: HDR is not available on X11. Switch to a Wayland session for HDR (Plasma: choose \
             'Plasma (Wayland)' at login)."
                .into(),
        ),
        Session::Unknown => advice.push("Could not detect the desktop session.".into()),
    }
    match distro {
        Distro::Bazzite if s.has_scopebuddy => advice.push(
            "Bazzite with ScopeBuddy: `anyhdr-linux gamemode apply --appid <AppID>` writes the HDR settings for a \
             game; then set the game's Steam launch options to `scb -- %command%`."
                .into(),
        ),
        Distro::Bazzite => {
            advice.push("Bazzite without ScopeBuddy found: update Bazzite or use the gamescope launch options.".into())
        }
        Distro::SteamOs => advice.push(
            "SteamOS: turn on HDR in Steam > Settings > Display (Steam Deck OLED or an HDR TV). For per-game \
             settings, use the launch options from `anyhdr-linux gamemode show`."
                .into(),
        ),
        Distro::Other if !s.has_gamescope => {
            advice.push("gamescope not found: install it to use Game Mode HDR settings.".into())
        }
        Distro::Other => {}
    }
    Report {
        distro,
        distro_name: name,
        session,
        desktop,
        has_scopebuddy: s.has_scopebuddy,
        has_gamescope: s.has_gamescope,
        in_flatpak: s.in_flatpak,
        advice,
    }
}

fn on_path(bin: &str, path: &str) -> bool {
    path.split(':')
        .filter(|d| !d.is_empty())
        .any(|d| Path::new(d).join(bin).is_file())
}

impl Snapshot {
    pub fn current() -> Self {
        let env: HashMap<String, String> = std::env::vars().collect();
        let path = env.get("PATH").cloned().unwrap_or_default();
        let os_release = std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/run/host/os-release"))
            .unwrap_or_default();
        Snapshot {
            os_release,
            has_scopebuddy: on_path("scb", &path) || on_path("scopebuddy", &path),
            has_gamescope: on_path("gamescope", &path),
            in_flatpak: Path::new("/.flatpak-info").exists(),
            env,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(os: &str, env: &[(&str, &str)], scb: bool) -> Snapshot {
        Snapshot {
            os_release: os.into(),
            env: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            has_scopebuddy: scb,
            has_gamescope: true,
            in_flatpak: false,
        }
    }

    #[test]
    fn steam_deck_game_mode() {
        let r = analyze(&snap(
            "ID=steamos\nPRETTY_NAME=\"SteamOS\"\n",
            &[
                ("XDG_SESSION_DESKTOP", "gamescope"),
                ("WAYLAND_DISPLAY", "gamescope-0"),
            ],
            false,
        ));
        assert_eq!((r.distro, r.session), (Distro::SteamOs, Session::GameMode));
        assert!(r
            .advice
            .iter()
            .any(|a| a.contains("Steam > Settings > Display")));
    }

    #[test]
    fn bazzite_kde_desktop() {
        let r = analyze(&snap(
            "NAME=\"Bazzite\"\nID=bazzite\nID_LIKE=\"fedora\"\n",
            &[
                ("XDG_SESSION_TYPE", "wayland"),
                ("XDG_CURRENT_DESKTOP", "KDE"),
            ],
            true,
        ));
        assert_eq!(
            (r.distro, r.session),
            (Distro::Bazzite, Session::WaylandDesktop)
        );
        assert!(r.advice.iter().any(|a| a.contains("scb -- %command%")));
    }

    #[test]
    fn x11_and_unknown() {
        let r = analyze(&snap("ID=arch\n", &[("XDG_SESSION_TYPE", "x11")], false));
        assert_eq!((r.distro, r.session), (Distro::Other, Session::X11Desktop));
        let r = analyze(&snap("", &[], false));
        assert_eq!(r.session, Session::Unknown);
    }
}
