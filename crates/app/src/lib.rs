//! AnyHDR application library: settings model, profiles, hotkey parsing,
//! screenshot encoding and stats formatting (cross-platform, unit tested).
//! The Windows shell (windows, tray, overlay, loop) lives in `win/` in the binary.

pub mod hotkey;
pub mod profiles;
pub mod screenshot;
pub mod settings;
pub mod stats;
pub mod timefmt;
