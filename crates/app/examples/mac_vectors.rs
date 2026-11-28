//! Test vectors for the macOS Metal port: the CPU reference output for the
//! SDR paths, consumed by `macos/Tests/AnyHDRCoreTests` (Metal vs Rust).
//!
//! cargo run --release -p anyhdr --example mac_vectors -- <out.bin>
//!
//! Format (little-endian): "AHV1", u32 case count, then per case:
//! u32 name length, name, 36×u32 params, u32 w, u32 h, w·h·4 u8 input RGBA,
//! w·h·3 f32 expected (encoded, before UNORM rounding), u32 tolerance in LSB.

use anyhdr_color::params::*;
use anyhdr_color::reference::{self, Image};
use anyhdr_color::{dither, Rgb};
use std::io::Write;

fn scene(w: u32, h: u32) -> Image {
    Image::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let c: Rgb = match (fy * 6.0) as u32 {
            0 => [fx; 3],
            1 => [fx, fx * 0.75, fx * 0.6],
            2 => [fx, 0.2, 1.0 - fx],
            3 => {
                let n = dither::uniform(dither::hash(x, y, 1));
                [0.1 + 0.2 * n, 0.3 + 0.3 * n, 0.08]
            }
            4 => [0.35 + 0.3 * fx, 0.55 + 0.25 * fx, 0.9],
            _ => {
                if (x / 3) % 4 == 0 && y % 5 < 3 {
                    [1.0; 3]
                } else {
                    [0.08, 0.08, 0.1]
                }
            }
        };
        c.map(|v| (v * 255.0).round() / 255.0)
    })
}

fn base(w: u32, h: u32) -> GpuParams {
    GpuParams {
        input_mode: INPUT_UNORM,
        output_mode: OUTPUT_UNORM_G22,
        tone_mode: TONE_SDR_ENHANCE,
        sdr_strength: 0.5,
        width: w,
        height: h,
        flags: 0,
        ..Default::default()
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let mut cases: Vec<(&str, GpuParams, Image, u32)> = vec![];
    let (w, h) = (200, 120);
    let img = scene(w, h);
    let b = base(w, h);
    let with = |f: &dyn Fn(&mut GpuParams), mut p: GpuParams| {
        f(&mut p);
        p
    };
    cases.push(("sdr_enhance", b, img.clone(), 2));
    cases.push((
        "sdr_enhance_dither",
        with(&|p| p.set(FLAG_DITHER, true), b),
        img.clone(),
        2,
    ));
    cases.push((
        "sdr_enhance_strong",
        with(&|p| p.sdr_strength = 1.0, b),
        img.clone(),
        2,
    ));
    cases.push((
        "sdr_enhance_zero",
        with(&|p| p.sdr_strength = 0.0, b),
        img.clone(),
        1,
    ));
    cases.push((
        "sdr_levels_saturation",
        with(
            &|p| {
                p.black_level = 0.02;
                p.gamma = 1.1;
                p.saturation = 1.3
            },
            b,
        ),
        img.clone(),
        2,
    ));
    cases.push((
        "sdr_heatmap_game",
        with(&|p| p.set(FLAG_HEATMAP, true), b),
        img.clone(),
        1,
    ));
    cases.push((
        "sdr_heatmap_broadcast",
        with(
            &|p| {
                p.set(FLAG_HEATMAP, true);
                p.set(FLAG_BROADCAST, true)
            },
            b,
        ),
        img.clone(),
        1,
    ));
    cases.push((
        "sdr_split_text",
        with(
            &|p| {
                p.split_pos = 0.4;
                p.set_text(&["SDR ENHANCE", "GPU 0.12MS"])
            },
            b,
        ),
        img.clone(),
        2,
    ));
    cases.push((
        "sdr_passthrough",
        with(&|p| p.tone_mode = TONE_PASSTHROUGH, b),
        img.clone(),
        0,
    ));
    cases.push(("sdr_odd_size", base(101, 37), scene(101, 37), 2));

    let mut out = Vec::new();
    out.extend_from_slice(b"AHV1");
    out.extend_from_slice(&(cases.len() as u32).to_le_bytes());
    for (name, p, img, tol) in &cases {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&p.to_bytes());
        out.extend_from_slice(&img.width.to_le_bytes());
        out.extend_from_slice(&img.height.to_le_bytes());
        for px in &img.data {
            for c in &px[..4] {
                out.push((c.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        let expected = reference::run(p, img);
        for px in &expected.data {
            for c in &px[..3] {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.extend_from_slice(&tol.to_le_bytes());
    }
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&out)
        .unwrap();
    println!("wrote {} cases to {path}", cases.len());
}
