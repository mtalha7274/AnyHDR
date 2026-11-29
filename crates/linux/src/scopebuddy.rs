//! Safe editing of ScopeBuddy per-game configs (Bazzite):
//! `~/.config/scopebuddy/AppID/<AppID>.conf` with a
//! `SCB_GAMESCOPE_ARGS="..."` line. ScopeBuddy *sources* these files with a
//! shell, so everything written here is validated to be plain tokens.

use crate::gamemode::{strip_managed, HdrSettings};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const KEY: &str = "SCB_GAMESCOPE_ARGS";
const MARKER: &str =
    "# AnyHDR: HDR flags on the next line are managed by AnyHDR (anyhdr-linux gamemode restore)";
const CREATED_MARKER: &str = "# AnyHDR: file created by AnyHDR";
const BACKUP_SUFFIX: &str = "anyhdr-backup";

#[derive(Debug, PartialEq, Eq)]
pub enum EditError {
    BadAppId(String),
    UnsafeContent(String),
    Symlink(PathBuf),
    Io(String),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::BadAppId(s) => write!(f, "'{s}' is not a valid Steam AppID (digits) or launcher/name id"),
            EditError::UnsafeContent(s) => write!(
                f,
                "the existing {KEY} line uses shell syntax AnyHDR won't rewrite ({s}); add the flags by hand or remove that line"
            ),
            EditError::Symlink(p) => write!(f, "{} is a symbolic link; refusing to write through it", p.display()),
            EditError::Io(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for EditError {}

fn io(e: std::io::Error) -> EditError {
    EditError::Io(e.to_string())
}

/// Steam AppID (digits) or ScopeBuddy's `launcher/name` form.
pub fn validate_app_id(id: &str) -> Result<(), EditError> {
    let ok_seg = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s != "."
            && s != ".."
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let parts: Vec<&str> = id.split('/').collect();
    let ok = match parts.as_slice() {
        [n] => !n.is_empty() && n.len() <= 12 && n.chars().all(|c| c.is_ascii_digit()),
        [a, b] => ok_seg(a) && ok_seg(b),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(EditError::BadAppId(id.to_string()))
    }
}

pub fn config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"))
        .join("scopebuddy")
}

pub fn game_config_path(root: &Path, app_id: &str) -> Result<PathBuf, EditError> {
    validate_app_id(app_id)?;
    Ok(root.join("AppID").join(format!("{app_id}.conf")))
}

fn token_safe(t: &str) -> bool {
    !t.is_empty()
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._,:=+/-".contains(c))
}

/// Parse `KEY="a b"`, `KEY='a b'` or `KEY=a`. Returns None if the line is not
/// a plain assignment of KEY.
fn parse_assignment(line: &str) -> Option<Result<Vec<String>, EditError>> {
    let rest = line.trim().strip_prefix(KEY)?.strip_prefix('=')?;
    let value = if let Some(v) = rest.strip_prefix('"') {
        v.strip_suffix('"')
    } else if let Some(v) = rest.strip_prefix('\'') {
        v.strip_suffix('\'')
    } else {
        Some(rest)
    };
    let Some(value) = value else {
        return Some(Err(EditError::UnsafeContent("unbalanced quotes".into())));
    };
    let tokens: Vec<String> = value.split_whitespace().map(String::from).collect();
    if let Some(bad) = tokens.iter().find(|t| !token_safe(t)) {
        return Some(Err(EditError::UnsafeContent(format!("token '{bad}'"))));
    }
    Some(Ok(tokens))
}

/// New file content with our flags merged into the KEY line.
pub fn merge(existing: Option<&str>, hdr: &HdrSettings) -> Result<String, EditError> {
    let ours = hdr.args();
    let mut lines: Vec<String> = Vec::new();
    let mut done = false;
    if let Some(text) = existing {
        let assignments = text
            .lines()
            .filter(|l| parse_assignment(l).is_some())
            .count();
        if assignments > 1 {
            return Err(EditError::UnsafeContent(format!(
                "{assignments} {KEY} lines"
            )));
        }
        if text.lines().any(|l| {
            l.contains(KEY) && parse_assignment(l).is_none() && !l.trim_start().starts_with('#')
        }) {
            return Err(EditError::UnsafeContent(format!(
                "{KEY} used in a complex statement"
            )));
        }
        for line in text.lines() {
            if line == MARKER {
                continue;
            }
            match parse_assignment(line) {
                Some(Ok(tokens)) => {
                    let mut kept = strip_managed(&tokens);
                    kept.extend(ours.iter().cloned());
                    lines.push(MARKER.to_string());
                    lines.push(format!("{KEY}=\"{}\"", kept.join(" ")));
                    done = true;
                }
                Some(Err(e)) => return Err(e),
                None => lines.push(line.to_string()),
            }
        }
    } else {
        lines.push(CREATED_MARKER.to_string());
    }
    if !done {
        lines.push(MARKER.to_string());
        lines.push(format!("{KEY}=\"{}\"", ours.join(" ")));
    }
    Ok(lines.join("\n") + "\n")
}

/// Content with our flags removed (and our marker), or None if the file only
/// existed because of AnyHDR.
pub fn unmerge(text: &str) -> Result<Option<String>, EditError> {
    let created = text.lines().next() == Some(CREATED_MARKER);
    let mut lines = Vec::new();
    for line in text.lines() {
        if line == MARKER || line == CREATED_MARKER {
            continue;
        }
        match parse_assignment(line) {
            Some(Ok(tokens)) => {
                let kept = strip_managed(&tokens);
                if !kept.is_empty() {
                    lines.push(format!("{KEY}=\"{}\"", kept.join(" ")));
                } else if !created {
                    lines.push(format!("{KEY}=\"\""));
                }
            }
            Some(Err(e)) => return Err(e),
            None => lines.push(line.to_string()),
        }
    }
    let only_blank = lines.iter().all(|l| l.trim().is_empty());
    if created && only_blank {
        Ok(None)
    } else {
        Ok(Some(lines.join("\n") + "\n"))
    }
}

fn refuse_symlink(p: &Path) -> Result<(), EditError> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_symlink() => Err(EditError::Symlink(p.to_path_buf())),
        _ => Ok(()),
    }
}

fn atomic_write(path: &Path, content: &str) -> Result<(), EditError> {
    let dir = path
        .parent()
        .ok_or_else(|| EditError::Io("no parent directory".into()))?;
    std::fs::create_dir_all(dir).map_err(io)?;
    let tmp = path.with_extension("conf.anyhdr-tmp");
    refuse_symlink(&tmp)?;
    {
        let mut f = std::fs::File::create(&tmp).map_err(io)?;
        f.write_all(content.as_bytes()).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    std::fs::rename(&tmp, path).map_err(io)
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension(format!("conf.{BACKUP_SUFFIX}"))
}

/// Add/refresh AnyHDR's flags for one game. Keeps a one-time backup of the
/// user's original file.
pub fn apply(root: &Path, app_id: &str, hdr: &HdrSettings) -> Result<PathBuf, EditError> {
    let path = game_config_path(root, app_id)?;
    refuse_symlink(&path)?;
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(e)),
    };
    let content = merge(existing.as_deref(), hdr)?;
    if let Some(orig) = &existing {
        let bak = backup_path(&path);
        refuse_symlink(&bak)?;
        if !bak.exists() && !orig.contains(MARKER) {
            std::fs::write(&bak, orig).map_err(io)?;
        }
    }
    atomic_write(&path, &content)?;
    Ok(path)
}

/// Undo `apply`: restore the backup if there is one, otherwise remove only
/// AnyHDR's flags (and the file if AnyHDR created it).
pub fn restore(root: &Path, app_id: &str) -> Result<Option<PathBuf>, EditError> {
    let path = game_config_path(root, app_id)?;
    refuse_symlink(&path)?;
    let bak = backup_path(&path);
    refuse_symlink(&bak)?;
    if bak.exists() {
        std::fs::rename(&bak, &path).map_err(io)?;
        return Ok(Some(path));
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    match unmerge(&text)? {
        Some(c) => atomic_write(&path, &c)?,
        None => std::fs::remove_file(&path).map_err(io)?,
    }
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamemode::Preset;

    fn hdr() -> HdrSettings {
        HdrSettings::from_preset(Preset::Balanced, 1000.0, 203.0)
    }

    #[test]
    fn app_ids() {
        assert!(validate_app_id("230410").is_ok());
        assert!(validate_app_id("lutris/vice-city_1.0").is_ok());
        for bad in ["", "../x", "a/../b", "a/b/c", "12;rm", "/etc", "x/.."] {
            assert!(validate_app_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn merge_keeps_user_args_and_is_idempotent() {
        let user = "# my settings\nSCB_GAMESCOPE_ARGS=\"-w 1920 -h 1080 -f\"\nSCB_DEBUG=1\n";
        let once = merge(Some(user), &hdr()).unwrap();
        let twice = merge(Some(&once), &hdr()).unwrap();
        assert_eq!(once, twice);
        assert!(once.contains("-w 1920 -h 1080 -f --hdr-enabled"));
        assert!(once.contains("SCB_DEBUG=1") && once.contains("# my settings"));
        // Unmerge gives the user's line back.
        let back = unmerge(&once).unwrap().unwrap();
        assert!(back.contains("SCB_GAMESCOPE_ARGS=\"-w 1920 -h 1080 -f\""));
        assert!(!back.contains("AnyHDR"));
    }

    #[test]
    fn refuses_shell_syntax() {
        for bad in [
            "SCB_GAMESCOPE_ARGS=\"-f $(whoami)\"\n",
            "SCB_GAMESCOPE_ARGS=\"-f `id`\"\n",
            "SCB_GAMESCOPE_ARGS=\"-f; rm -rf ~\"\n",
            "SCB_GAMESCOPE_ARGS=\"-f\nSCB_GAMESCOPE_ARGS=\"-w 1\"\n",
            "export SCB_GAMESCOPE_ARGS=\"-f\"\n",
            "SCB_GAMESCOPE_ARGS=\"-f\n",
        ] {
            assert!(merge(Some(bad), &hdr()).is_err(), "{bad}");
        }
    }

    #[test]
    fn apply_restore_round_trip_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("scopebuddy");
        // New file: created, then removed by restore.
        let p = apply(&root, "230410", &hdr()).unwrap();
        assert!(std::fs::read_to_string(&p)
            .unwrap()
            .contains("--hdr-itm-enable"));
        restore(&root, "230410").unwrap();
        assert!(!p.exists());
        // Existing file: backed up, restored byte-for-byte.
        let orig = "SCB_GAMESCOPE_ARGS=\"-W 2560 -H 1440\"\n";
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, orig).unwrap();
        apply(&root, "230410", &hdr()).unwrap();
        apply(
            &root,
            "230410",
            &HdrSettings::from_preset(Preset::Vivid, 1400.0, 250.0),
        )
        .unwrap();
        let cur = std::fs::read_to_string(&p).unwrap();
        assert!(cur.contains("--hdr-itm-target-nits 1400") && !cur.contains(" 900 "));
        restore(&root, "230410").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), orig);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("scopebuddy");
        let p = game_config_path(&root, "1").unwrap();
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let target = dir.path().join("elsewhere");
        std::fs::write(&target, "x").unwrap();
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert!(matches!(
            apply(&root, "1", &hdr()),
            Err(EditError::Symlink(_))
        ));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "x");
    }
}
