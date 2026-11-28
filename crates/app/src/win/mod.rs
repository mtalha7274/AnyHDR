//! Windows shell: message loop, overlay, settings window, tray, hotkeys.

mod app;
mod logging;
mod overlay;
mod session;
mod tray;
mod ui;
mod util;
mod winlist;

pub fn run() {
    app::run();
}
