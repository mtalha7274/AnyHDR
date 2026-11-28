//! AnyHDR executable. The Windows shell lives in `win/`.

#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::run();
    #[cfg(not(windows))]
    eprintln!("AnyHDR runs on Windows only.");
}
