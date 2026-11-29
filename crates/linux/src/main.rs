//! `anyhdr-linux`: AnyHDR for Linux (SteamOS, Bazzite, other distros).
//!
//!   anyhdr-linux doctor                    what applies to this system and what to do next
//!   anyhdr-linux gamemode show [options]   gamescope HDR settings and Steam launch options
//!   anyhdr-linux gamemode apply --appid ID [options]   write a ScopeBuddy per-game config (Bazzite)
//!   anyhdr-linux gamemode restore --appid ID           undo apply
//!   anyhdr-linux bench [--all]             GPU cost of the conversion passes (Vulkan)
//!
//! options: --preset subtle|balanced|vivid   --peak NITS   --paper-white NITS

use anyhdr_linux::doctor::{analyze, Snapshot};
use anyhdr_linux::gamemode::{HdrSettings, Preset, LAUNCH_OPTIONS_SCOPEBUDDY};
use anyhdr_linux::scopebuddy;
use std::process::ExitCode;

const HELP: &str = "AnyHDR for Linux

Usage:
  anyhdr-linux doctor
      Show what AnyHDR can do on this system (distro, session, HDR path) and what to do next.

  anyhdr-linux gamemode show [--preset P] [--peak N] [--paper-white N]
      Print gamescope's HDR settings for Game Mode and the Steam launch options.

  anyhdr-linux gamemode apply --appid ID [--preset P] [--peak N] [--paper-white N]
      Bazzite (ScopeBuddy): write the HDR settings into the game's ScopeBuddy config.
      Your existing settings are kept and backed up. Steam launch options: scb -- %command%

  anyhdr-linux gamemode restore --appid ID
      Undo 'apply' for that game.

  anyhdr-linux bench [--all]
      Measure the GPU cost of the conversion (hardware GPUs; --all includes software).

Options:
  --preset subtle|balanced|vivid   (default: balanced)
  --peak N           your display's peak brightness in nits (default 1000)
  --paper-white N    brightness of normal content in nits (default 203)
  ID                 Steam AppID (from the game's store URL), or launcher/name for non-Steam games
";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn settings(args: &[String]) -> Result<HdrSettings, String> {
    let preset = match flag(args, "--preset") {
        Some(p) => Preset::parse(&p)
            .ok_or_else(|| format!("unknown preset '{p}' (subtle, balanced, vivid)"))?,
        None => Preset::Balanced,
    };
    let num = |name: &str, default: f32| -> Result<f32, String> {
        match flag(args, name) {
            Some(v) => v
                .parse::<f32>()
                .map_err(|_| format!("{name} needs a number, got '{v}'")),
            None => Ok(default),
        }
    };
    Ok(HdrSettings::from_preset(
        preset,
        num("--peak", 1000.0)?,
        num("--paper-white", 203.0)?,
    ))
}

fn doctor() -> ExitCode {
    let r = analyze(&Snapshot::current());
    println!("AnyHDR doctor");
    println!("  System:      {} ({:?})", r.distro_name, r.distro);
    println!(
        "  Session:     {:?}{}",
        r.session,
        if r.desktop.is_empty() {
            String::new()
        } else {
            format!(" ({})", r.desktop)
        }
    );
    println!(
        "  gamescope:   {}",
        if r.has_gamescope {
            "found"
        } else {
            "not found"
        }
    );
    println!(
        "  ScopeBuddy:  {}",
        if r.has_scopebuddy {
            "found"
        } else {
            "not found"
        }
    );
    println!("  Flatpak:     {}", if r.in_flatpak { "yes" } else { "no" });
    #[cfg(target_os = "linux")]
    match anyhdr_vk::enumerate_devices() {
        Ok(d) if !d.is_empty() => {
            for dev in d {
                println!(
                    "  GPU:         {}{}",
                    dev.name,
                    if dev.software { " (software)" } else { "" }
                );
            }
        }
        Ok(_) => println!("  GPU:         no Vulkan device found"),
        Err(e) => println!("  GPU:         Vulkan not available ({e})"),
    }
    println!();
    for a in r.advice {
        println!("- {a}");
    }
    ExitCode::SUCCESS
}

fn gamemode(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("show") | None => {
            let h = settings(args)?;
            println!("gamescope HDR settings:\n  {}\n", h.args().join(" "));
            println!("Steam launch options (Bazzite with ScopeBuddy, after `gamemode apply`):\n  {LAUNCH_OPTIONS_SCOPEBUDDY}\n");
            println!("Steam launch options (game in its own gamescope; desktop mode or other distros):\n  {}\n", h.launch_options_gamescope());
            println!("In Game Mode, also turn on HDR in Steam > Settings > Display.");
            Ok(())
        }
        Some("apply") => {
            let id = flag(args, "--appid").ok_or("--appid is required")?;
            let h = settings(args)?;
            let path = scopebuddy::apply(&scopebuddy::config_root(), &id, &h)
                .map_err(|e| e.to_string())?;
            println!("Saved HDR settings for {id} in {}", path.display());
            println!("Now set the game's Steam launch options to:  {LAUNCH_OPTIONS_SCOPEBUDDY}");
            Ok(())
        }
        Some("restore") => {
            let id = flag(args, "--appid").ok_or("--appid is required")?;
            match scopebuddy::restore(&scopebuddy::config_root(), &id).map_err(|e| e.to_string())? {
                Some(p) => println!("Restored {}", p.display()),
                None => println!("Nothing to restore for {id}."),
            }
            Ok(())
        }
        Some(other) => Err(format!(
            "unknown gamemode command '{other}' (show, apply, restore)"
        )),
    }
}

#[cfg(target_os = "linux")]
fn bench(all: bool) -> Result<(), String> {
    use anyhdr_color::params::*;
    use anyhdr_vk::{to_bgra8_bytes, to_rgba16f_bytes, Context, DeviceChoice};
    use ash::vk;
    let devices = anyhdr_vk::enumerate_devices().map_err(|e| e.to_string())?;
    println!("AnyHDR GPU benchmark (conversion passes only, synthetic frame)\n");
    for d in devices.iter().filter(|d| all || !d.software) {
        let mut ctx = Context::new(DeviceChoice::Index(d.index)).map_err(|e| e.to_string())?;
        println!("{}", ctx.device_name);
        for (w, h) in [(1280u32, 800u32), (1920, 1080), (2560, 1440)] {
            let px: Vec<[f32; 4]> = (0..w * h)
                .map(|i| {
                    let v = (i % w) as f32 / w as f32;
                    [v, v * ((i / w) as f32 / h as f32), 0.3 * v, 1.0]
                })
                .collect();
            let hdr_src = ctx
                .upload_image(
                    w,
                    h,
                    vk::Format::R16G16B16A16_SFLOAT,
                    &to_rgba16f_bytes(&px),
                )
                .map_err(|e| e.to_string())?;
            let sdr_src = ctx
                .upload_image(w, h, vk::Format::B8G8R8A8_UNORM, &to_bgra8_bytes(&px))
                .map_err(|e| e.to_string())?;
            let hdr_dst = ctx
                .image(w, h, vk::Format::R16G16B16A16_SFLOAT, true)
                .map_err(|e| e.to_string())?;
            let sdr_dst = ctx
                .image(w, h, vk::Format::B8G8R8A8_UNORM, true)
                .map_err(|e| e.to_string())?;
            let hdr = GpuParams {
                width: w,
                height: h,
                flags: FLAG_GAMMA_FIX | FLAG_DITHER,
                ..Default::default()
            };
            let sdr = GpuParams {
                input_mode: INPUT_UNORM,
                output_mode: OUTPUT_UNORM_G22,
                tone_mode: TONE_SDR_ENHANCE,
                flags: FLAG_DITHER,
                width: w,
                height: h,
                ..Default::default()
            };
            for (name, p, src, dst, fmt) in [
                (
                    "HDR",
                    hdr,
                    &hdr_src,
                    &hdr_dst,
                    vk::Format::R16G16B16A16_SFLOAT,
                ),
                (
                    "SDR Enhance",
                    sdr,
                    &sdr_src,
                    &sdr_dst,
                    vk::Format::B8G8R8A8_UNORM,
                ),
            ] {
                let mut best = f64::MAX;
                for _ in 0..8 {
                    if let Ok(Some(ms)) = ctx.convert_n(
                        src,
                        (dst.view, w, h, fmt),
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        &p,
                        4,
                    ) {
                        best = best.min(ms);
                    }
                }
                if best < f64::MAX {
                    println!("  {w}x{h} {name:12} {best:.3} ms/frame");
                } else {
                    println!("  {w}x{h} {name:12} (no GPU timestamps on this device)");
                }
            }
            for i in [&hdr_src, &sdr_src, &hdr_dst, &sdr_dst] {
                ctx.destroy_image(i);
            }
        }
        println!();
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn bench(_all: bool) -> Result<(), String> {
    Err("bench is available on Linux only".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("doctor") => return doctor(),
        Some("gamemode") => gamemode(&args[1..]),
        Some("bench") => bench(args.iter().any(|a| a == "--all")),
        Some("help" | "--help" | "-h") | None => {
            print!("{HELP}");
            Ok(())
        }
        Some(other) => Err(format!(
            "unknown command '{other}'. Run `anyhdr-linux help`."
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
