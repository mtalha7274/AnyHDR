//! Generates the README illustrations with AnyHDR's real colour engine
//! (`anyhdr_color::reference`, the CPU twin of the GPU shader) applied to a
//! procedurally drawn test scene. Not screenshots of a real game.
//!
//! cargo run --release -p anyhdr --example readme_images

use anyhdr_color::params::*;
use anyhdr_color::reference::{self, Image};
use anyhdr_color::{dither, font, heatmap, transfer};
use std::path::Path;

fn noise(x: u32, y: u32, s: u32) -> f32 {
    dither::uniform(dither::hash(x, y, s))
}

/// Smooth value noise for hills/foliage.
fn vnoise(x: f32, y: f32, s: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (fx, fy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let g = |dx: f32, dy: f32| noise((xi + dx) as i32 as u32, (yi + dy) as i32 as u32, s);
    let a = g(0.0, 0.0) + (g(1.0, 0.0) - g(0.0, 0.0)) * fx;
    let b = g(0.0, 1.0) + (g(1.0, 1.0) - g(0.0, 1.0)) * fx;
    a + (b - a) * fy
}

fn scene(w: u32, h: u32) -> Image {
    Image::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        // sky
        let mut c = [0.32 + 0.45 * v, 0.52 + 0.35 * v, 0.88 + 0.08 * v];
        // sun + glow
        let (dx, dy) = (u - 0.62, (v - 0.22) * h as f32 / w as f32);
        let d = (dx * dx + dy * dy).sqrt();
        let glow = (-(d / 0.06)).exp() * 0.6;
        c = [c[0] + glow, c[1] + glow * 0.9, c[2] + glow * 0.6];
        if d < 0.025 {
            c = [1.0, 0.98, 0.92];
        }
        // clouds
        let cl = vnoise(u * 12.0, v * 30.0, 3) * vnoise(u * 5.0, v * 9.0, 4);
        if v < 0.4 && cl > 0.35 {
            let k = ((cl - 0.35) * 3.0).min(0.8);
            c = [
                c[0] + (0.97 - c[0]) * k,
                c[1] + (0.97 - c[1]) * k,
                c[2] + (0.98 - c[2]) * k,
            ];
        }
        // mountains
        let m = 0.48 - 0.12 * vnoise(u * 6.0, 0.5, 7) - 0.05 * vnoise(u * 20.0, 0.5, 8);
        if v > m {
            c = [0.42, 0.47, 0.58];
        }
        // hills with foliage
        let hl = 0.62 - 0.08 * vnoise(u * 4.0, 1.5, 9);
        if v > hl {
            let f = vnoise(u * 90.0, v * 90.0, 11);
            let shade = 0.6 + 0.4 * (1.0 - (v - hl) * 2.0).clamp(0.0, 1.0);
            c = [
                (0.12 + 0.12 * f) * shade,
                (0.32 + 0.25 * f) * shade,
                (0.08 + 0.05 * f) * shade,
            ];
        }
        // lake with sun reflection
        if v > 0.8 && u > 0.4 {
            let r = (-((u - 0.62).abs() / 0.03)).exp() * (0.5 + 0.5 * noise(x / 3, y, 5));
            c = [0.2 + 0.7 * r, 0.33 + 0.65 * r, 0.5 + 0.45 * r];
        }
        // character skin + shirt
        let (cx, cy) = ((u - 0.22) / 0.05, (v - 0.70) / 0.06);
        if cx * cx + cy * cy < 1.0 {
            c = [0.86, 0.62, 0.48];
        }
        if (u - 0.22).abs() < 0.065 && v > 0.76 && v < 0.95 {
            c = [0.70, 0.12, 0.12];
        }
        // HUD: dark panel, health bar, white "text"
        if u < 0.36 && v > 0.88 {
            c = [0.05, 0.05, 0.07];
            if v > 0.905 && v < 0.925 && u > 0.03 && u < 0.24 {
                c = [0.85, 0.1, 0.1];
            }
            if v > 0.945
                && v < 0.975
                && u > 0.03
                && u < 0.33
                && (x / 4) % 3 != 0
                && (y / 2) % 3 != 0
            {
                c = [1.0, 1.0, 1.0];
            }
        }
        c.map(|ch| (ch.clamp(0.0, 1.0) * 255.0).round() / 255.0)
    })
}

fn save_png(path: &Path, img: &Image, encode: impl Fn(f32) -> f32) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width, img.height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    let data: Vec<u8> = img
        .data
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]].map(|v| (encode(v).clamp(0.0, 1.0) * 255.0 + 0.5) as u8))
        .collect();
    w.write_image_data(&data).unwrap();
}

/// Draw text with AnyHDR's own 3×5 font at an integer scale.
fn draw_text(img: &mut Image, text: &str, x0: u32, y0: u32, scale: u32, col: [f32; 3]) {
    for (i, ch) in text.chars().enumerate() {
        let g = font::GLYPHS[font::glyph_index(ch) as usize];
        for gy in 0..5 {
            for gx in 0..3 {
                if (g >> (14 - (gy * 3 + gx))) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let x = x0 + (i as u32 * 4 + gx) * scale + sx;
                            let y = y0 + gy * scale + sy;
                            if x < img.width && y < img.height {
                                img.data[(y * img.width + x) as usize] =
                                    [col[0], col[1], col[2], 1.0];
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Original on the left, converted on the right, 6-px divider, captions.
fn side_by_side(a: &Image, b: &Image, left: &str, right: &str) -> Image {
    let gap = 6;
    let w = a.width * 2 + gap;
    let mut out = Image::from_fn(w, a.height, |x, y| {
        if x < a.width {
            a.get(x, y)
        } else if x < a.width + gap {
            [1.0; 3]
        } else {
            b.get(x - a.width - gap, y)
        }
    });
    for (text, x0) in [(left, 0), (right, a.width + gap)] {
        // dark caption plate
        for y in 8..40 {
            for x in x0 + 8..x0 + 8 + text.len() as u32 * 16 + 12 {
                if x < out.width {
                    out.data[(y * out.width + x) as usize] = [0.0, 0.0, 0.0, 1.0];
                }
            }
        }
        draw_text(&mut out, text, x0 + 14, 14, 4, [1.0; 3]);
    }
    out
}

fn main() {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/images");
    std::fs::create_dir_all(&out).unwrap();
    let (w, h) = (640, 480);
    let src = scene(w, h);

    // 1. SDR Enhance (what you see on any monitor).
    let mut p = GpuParams {
        input_mode: INPUT_UNORM,
        output_mode: OUTPUT_UNORM_G22,
        tone_mode: TONE_SDR_ENHANCE,
        sdr_strength: 0.5, // the default
        width: w,
        height: h,
        flags: FLAG_DITHER,
        ..Default::default()
    };
    let enhanced = reference::run(&p, &src);
    let img = side_by_side(&src, &enhanced, "ORIGINAL", "SDR ENHANCE");
    save_png(&out.join("sdr-enhance.png"), &img, |v| v);

    // 2. Brightness map of HDR mode (1000-nit display, 200-nit paper white).
    p.set(FLAG_HEATMAP, true);
    p.peak = 1000.0;
    p.paper_white = 200.0;
    p.strength = 0.75;
    let heat = reference::run(&p, &src);
    let img = side_by_side(&src, &heat, "ORIGINAL", "HDR BRIGHTNESS MAP");
    save_png(&out.join("brightness-map.png"), &img, |v| v);

    // 3. Brightness map legend (nits).
    let (lw, lh) = (img.width, 70u32);
    let (l0, l1) = (0.0f32, 3.25f32); // 1 .. ~1800 nits, log scale
    let mut leg = Image::from_fn(lw, lh, |x, y| {
        if y < 30 {
            let n = 10f32.powf(l0 + (l1 - l0) * x as f32 / lw as f32);
            heatmap::colour(n).map(transfer::linear_to_gamma22)
        } else {
            [0.08, 0.08, 0.1]
        }
    });
    for n in [1.0f32, 10.0, 50.0, 100.0, 200.0, 400.0, 1000.0] {
        let x = ((n.log10() - l0) / (l1 - l0) * lw as f32) as u32;
        draw_text(
            &mut leg,
            &format!("{n:.0}"),
            x.saturating_sub(6).clamp(4, lw - 60),
            40,
            3,
            [1.0; 3],
        );
    }
    save_png(&out.join("brightness-legend.png"), &leg, |v| v);
    println!("wrote images to {}", out.display());
}
