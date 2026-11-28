// Embed a Common Controls v6 manifest via the MSVC linker (no rc.exe needed),
// so the settings window gets themed controls.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows-msvc") {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
        // DLL-planting hardening: resolve the exe's static imports (d3d11, dxgi,
        // d3dcompiler_47, ...) from System32 only, never from the exe's folder
        // (the portable zip is often unpacked into Downloads). Win10 1607+.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // GUI subsystem for release builds (no console window).
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:WINDOWS");
            println!("cargo:rustc-link-arg-bins=/ENTRY:mainCRTStartup");
        }
    }
}
