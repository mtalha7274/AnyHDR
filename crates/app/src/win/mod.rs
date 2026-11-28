//! Windows shell: message loop, overlay, settings window, tray, hotkeys.

mod app;
mod bench;
mod logging;
mod overlay;
mod session;
mod tray;
mod ui;
mod util;
mod winlist;

pub fn run() {
    if std::env::args().any(|a| a == "--bench") {
        let report = bench::run();
        let path = anyhdr::profiles::default_dir().join("bench.txt");
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let _ = std::fs::write(&path, &report);
        println!("{report}");
        util::message_box(
            Default::default(),
            &format!("{report}\nSaved to {}", path.display()),
            false,
        );
        return;
    }
    app::run();
}
