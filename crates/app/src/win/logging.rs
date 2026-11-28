//! Log to `%APPDATA%\AnyHDR\logs\anyhdr.log` (brief §4.1: tracing to file).

use std::path::Path;
use std::sync::Mutex;

pub fn init(dir: &Path) -> Option<std::path::PathBuf> {
    let logs = dir.join("logs");
    std::fs::create_dir_all(&logs).ok()?;
    let path = logs.join("anyhdr.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 5 << 20)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, logs.join("anyhdr.old.log"));
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let _ = tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_max_level(if std::env::var_os("ANYHDR_DEBUG").is_some() {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .try_init();
    let p2 = path.clone();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        default(info);
        super::util::message_box(
            Default::default(),
            &format!("AnyHDR crashed: {info}\n\nLog: {}", p2.display()),
            true,
        );
    }));
    Some(path)
}
