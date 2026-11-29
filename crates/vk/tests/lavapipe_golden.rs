//! GPU golden tests on Vulkan: every conversion pass on lavapipe (Mesa's
//! software Vulkan) compared with the CPU reference, same cases and
//! tolerances as the Windows WARP tests. Skips when no Vulkan driver exists.

use anyhdr_color::params::*;
use anyhdr_color::reference::{self, Image};
use anyhdr_color::{dither, transfer, Rgb};
use anyhdr_vk::{to_bgra8_bytes, to_rgba16f_bytes, Context, DeviceChoice};
use ash::vk;

fn scene_srgb8(w: u32, h: u32) -> Image {
    Image::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let c: Rgb = match (fy * 8.0) as u32 {
            0 => [fx; 3],
            1 => [fx, 0.0, 0.0],
            2 => [0.0, fx, 0.0],
            3 => [0.0, 0.0, fx],
            4 => [fx, fx * 0.75, fx * 0.6],
            5 => {
                let v = [0.5, 0.7, 0.8, 0.9, 0.95, 1.0][((fx * 6.0) as usize).min(5)];
                [v, v, v * 0.9]
            }
            6 => {
                let dx = fx - 0.7;
                let dy = (fy - 0.8) * 4.0;
                if dx * dx + dy * dy < 0.004 {
                    [1.0, 0.98, 0.9]
                } else if fx < 0.3 {
                    let n = dither::uniform(dither::hash(x, y, 1));
                    [0.1 + 0.1 * n, 0.3 + 0.25 * n, 0.08]
                } else {
                    [0.35 + 0.3 * fx, 0.55 + 0.25 * fx, 0.85 + 0.1 * fx]
                }
            }
            _ => {
                if (x / 3) % 4 == 0 && (y % 5) < 3 {
                    [1.0; 3]
                } else {
                    [0.08, 0.08, 0.1]
                }
            }
        };
        c.map(|v| (v * 255.0).round() / 255.0)
    })
}

fn to_scrgb_capture(img: &Image, scale: f32) -> Image {
    let mut o = img.clone();
    for p in o.data.iter_mut() {
        for c in p.iter_mut().take(3) {
            *c = half::f16::from_f32(transfer::srgb_to_linear(*c) * scale).to_f32();
        }
    }
    o
}

struct Case {
    name: &'static str,
    params: GpuParams,
    input: Image,
    abs: f32,
    rel: f32,
}

fn run_gpu(ctx: &mut Context, case: &Case) -> Vec<[f32; 4]> {
    let p = &case.params;
    let (w, h) = (case.input.width, case.input.height);
    let src = if p.input_mode == INPUT_SCRGB {
        ctx.upload_image(
            w,
            h,
            vk::Format::R16G16B16A16_SFLOAT,
            &to_rgba16f_bytes(&case.input.data),
        )
    } else {
        ctx.upload_image(
            w,
            h,
            vk::Format::B8G8R8A8_UNORM,
            &to_bgra8_bytes(&case.input.data),
        )
    }
    .unwrap();
    let fmt = if p.output_mode == OUTPUT_UNORM_G22 {
        vk::Format::B8G8R8A8_UNORM
    } else {
        vk::Format::R16G16B16A16_SFLOAT
    };
    let dst = ctx.image(w, h, fmt, true).unwrap();
    ctx.convert(
        &src,
        (dst.view, w, h, fmt),
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        p,
    )
    .unwrap();
    let out = ctx.read_rgba_f32(&dst).unwrap();
    ctx.destroy_image(&src);
    ctx.destroy_image(&dst);
    out
}

fn check(ctx: &mut Context, case: Case) {
    let gpu = run_gpu(ctx, &case);
    let cpu = reference::run(&case.params, &case.input);
    let unorm = case.params.output_mode == OUTPUT_UNORM_G22;
    let (mut worst, mut fails) = (0.0f32, 0usize);
    for (g, c) in gpu.iter().zip(&cpu.data) {
        for k in 0..3 {
            let e = if unorm {
                (c[k].clamp(0.0, 1.0) * 255.0).round() / 255.0
            } else {
                half::f16::from_f32(c[k]).to_f32()
            };
            let tol = if unorm {
                case.abs / 255.0 + 1e-6
            } else {
                case.abs + case.rel * e.abs()
            };
            let err = (g[k] - e).abs();
            worst = worst.max(err / tol.max(1e-9));
            if err > tol {
                fails += 1;
            }
        }
    }
    println!(
        "{:28} worst = {:.3}x tolerance, {} channel(s) out of tolerance",
        case.name, worst, fails
    );
    assert_eq!(
        fails, 0,
        "{}: Vulkan differs from the CPU reference",
        case.name
    );
}

fn context() -> Option<Context> {
    match Context::new(DeviceChoice::Software).or_else(|_| Context::new(DeviceChoice::Best)) {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("skipping Vulkan golden tests: {e}");
            None
        }
    }
}

#[test]
fn vulkan_golden_all_passes() {
    let Some(mut ctx) = context() else { return };
    println!("device: {}", ctx.device_name);
    let (w, h) = (256u32, 128u32);
    let srgb = scene_srgb8(w, h);
    let hb = GpuParams {
        sdr_white_scale: 240.0 / 80.0,
        paper_white: 240.0,
        peak: 1000.0,
        width: w,
        height: h,
        flags: FLAG_GAMMA_FIX,
        ..Default::default()
    };
    let sb = GpuParams {
        input_mode: INPUT_UNORM,
        output_mode: OUTPUT_UNORM_G22,
        tone_mode: TONE_SDR_ENHANCE,
        sdr_strength: 0.5,
        width: w,
        height: h,
        flags: 0,
        ..Default::default()
    };
    let scrgb = to_scrgb_capture(&srgb, hb.sdr_white_scale);
    let (abs, rel) = (2e-4, 3e-3);
    let with = |f: &dyn Fn(&mut GpuParams), mut p: GpuParams| {
        f(&mut p);
        p
    };
    let cases = vec![
        Case {
            name: "hdr_game",
            params: hb,
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_game_dither",
            params: with(&|p| p.set(FLAG_DITHER, true), hb),
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_broadcast",
            params: with(&|p| p.set(FLAG_BROADCAST, true), hb),
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_wide_gamut",
            params: with(&|p| p.wide_gamut = 0.5, hb),
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_heatmap",
            params: with(&|p| p.set(FLAG_HEATMAP, true), hb),
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_split_text",
            params: with(
                &|p| {
                    p.split_pos = 0.5;
                    p.set_text(&["GPU 0.42 MS"])
                },
                hb,
            ),
            input: scrgb.clone(),
            abs,
            rel,
        },
        Case {
            name: "hdr_passthrough",
            params: with(&|p| p.tone_mode = TONE_PASSTHROUGH, hb),
            input: scrgb.clone(),
            abs: 0.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance",
            params: sb,
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_dither",
            params: with(&|p| p.set(FLAG_DITHER, true), sb),
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_zero",
            params: with(&|p| p.sdr_strength = 0.0, sb),
            input: srgb.clone(),
            abs: 1.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_heatmap",
            params: with(&|p| p.set(FLAG_HEATMAP, true), sb),
            input: srgb.clone(),
            abs: 1.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_odd_size",
            params: GpuParams {
                width: 101,
                height: 37,
                ..sb
            },
            input: scene_srgb8(101, 37),
            abs: 2.0,
            rel: 0.0,
        },
    ];
    for c in cases {
        check(&mut ctx, c);
    }
}
