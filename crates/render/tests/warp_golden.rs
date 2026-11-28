//! GPU golden tests: run every shader pass on the WARP software rasteriser and
//! compare against the CPU reference in `anyhdr-color` (brief §6.2).
//! Set `ANYHDR_GOLDEN_OUT` to a directory to also write the GPU outputs as EXR.
#![cfg(windows)]

use anyhdr_color::params::*;
use anyhdr_color::reference::{self, Image};
use anyhdr_color::{transfer, Rgb};
use anyhdr_render::readback::{read_rgba_f32, to_bgra8_bytes, to_rgba16f_bytes};
use anyhdr_render::{ConversionStage, Gpu, ShaderStage};
use windows::Win32::Graphics::Dxgi::Common::*;

// ---- synthetic test images (DECISIONS D-012) -------------------------------

/// sRGB-encoded 8-bit content, as a game would render it.
fn scene_srgb8(w: u32, h: u32) -> Image {
    Image::from_fn(w, h, |x, y| {
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        let band = (fy * 8.0) as u32;
        let c: Rgb = match band {
            0 => [fx; 3],                   // grey ramp
            1 => [fx, 0.0, 0.0],            // red ramp
            2 => [0.0, fx, 0.0],            // green ramp
            3 => [0.0, 0.0, fx],            // blue ramp
            4 => [fx, fx * 0.75, fx * 0.6], // skin-tone ramp
            5 => {
                // highlight patches
                let v = [0.5, 0.7, 0.8, 0.9, 0.95, 1.0][((fx * 6.0) as usize).min(5)];
                [v, v, v * 0.9]
            }
            6 => {
                // "game-like": sky gradient, sun disc, foliage noise
                let dx = fx - 0.7;
                let dy = (fy - 0.8) * 4.0;
                if dx * dx + dy * dy < 0.004 {
                    [1.0, 0.98, 0.9]
                } else if fx < 0.3 {
                    let n = anyhdr_color::dither::uniform(anyhdr_color::dither::hash(x, y, 1));
                    [0.1 + 0.1 * n, 0.3 + 0.25 * n, 0.08]
                } else {
                    [0.35 + 0.3 * fx, 0.55 + 0.25 * fx, 0.85 + 0.1 * fx]
                }
            }
            _ => {
                // UI: white text-like strokes on dark panel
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

/// What WGC returns with Windows HDR on: piecewise-sRGB-decoded × SDR white / 80,
/// quantised to FP16 like the capture texture.
fn to_scrgb_capture(img: &Image, sdr_white_scale: f32) -> Image {
    let mut o = img.clone();
    for p in o.data.iter_mut() {
        for c in p.iter_mut().take(3) {
            *c = half::f16::from_f32(transfer::srgb_to_linear(*c) * sdr_white_scale).to_f32();
        }
    }
    o
}

// ---- harness -------------------------------------------------------------------

struct Case {
    name: &'static str,
    params: GpuParams,
    input: Image,
    /// Tolerance: absolute + relative (FP16 outputs) or LSBs (UNORM outputs).
    abs: f32,
    rel: f32,
}

fn run_gpu(gpu: &Gpu, stage: &mut ShaderStage, case: &Case) -> Vec<[f32; 4]> {
    let p = &case.params;
    let (w, h) = (case.input.width, case.input.height);
    let (in_fmt, bytes, pitch) = if p.input_mode == INPUT_SCRGB {
        (
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            to_rgba16f_bytes(&case.input.data),
            w * 8,
        )
    } else {
        (
            DXGI_FORMAT_B8G8R8A8_UNORM,
            to_bgra8_bytes(&case.input.data),
            w * 4,
        )
    };
    let src = gpu
        .texture(w, h, in_fmt, false, Some((&bytes, pitch)))
        .unwrap();
    let out_fmt = if p.output_mode == OUTPUT_UNORM_G22 {
        DXGI_FORMAT_B8G8R8A8_UNORM
    } else {
        DXGI_FORMAT_R16G16B16A16_FLOAT
    };
    let dst = gpu.texture(w, h, out_fmt, true, None).unwrap();
    stage
        .convert(gpu, &gpu.srv(&src).unwrap(), &gpu.rtv(&dst).unwrap(), p)
        .unwrap();
    read_rgba_f32(gpu, &dst).unwrap().2
}

fn quantise_expected(p: &GpuParams, v: f32) -> f32 {
    if p.output_mode == OUTPUT_UNORM_G22 {
        (v.clamp(0.0, 1.0) * 255.0).round() / 255.0
    } else {
        half::f16::from_f32(v).to_f32()
    }
}

fn write_exr(name: &str, w: u32, data: &[[f32; 4]]) {
    let Ok(dir) = std::env::var("ANYHDR_GOLDEN_OUT") else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let h = data.len() / w as usize;
    let path = std::path::Path::new(&dir).join(format!("{name}.exr"));
    exr::prelude::write_rgba_file(path, w as usize, h, |x, y| {
        let p = data[y * w as usize + x];
        (p[0], p[1], p[2], 1.0f32)
    })
    .unwrap();
}

fn check(gpu: &Gpu, stage: &mut ShaderStage, case: Case) {
    let gpu_out = run_gpu(gpu, stage, &case);
    let cpu_out = reference::run(&case.params, &case.input);
    write_exr(case.name, case.input.width, &gpu_out);
    let (mut worst, mut worst_at, mut fails) = (0.0f32, (0, 0, 0), 0usize);
    let unorm = case.params.output_mode == OUTPUT_UNORM_G22;
    for (i, (g, c)) in gpu_out.iter().zip(&cpu_out.data).enumerate() {
        for k in 0..3 {
            let e = quantise_expected(&case.params, c[k]);
            let err = (g[k] - e).abs();
            let tol = if unorm {
                case.abs / 255.0 + 1e-6
            } else {
                case.abs + case.rel * e.abs()
            };
            let norm = err / tol.max(1e-9);
            if norm > worst {
                worst = norm;
                worst_at = (i as u32 % case.input.width, i as u32 / case.input.width, k);
            }
            if err > tol {
                fails += 1;
            }
        }
    }
    let (x, y, k) = worst_at;
    let i = (y * case.input.width + x) as usize;
    println!(
        "{:28} worst = {:.3}× tolerance at ({x},{y}) ch{k}: gpu {:.6} cpu {:.6}; {} channel(s) out of tolerance",
        case.name, worst, gpu_out[i][k], cpu_out.data[i][k], fails
    );
    assert_eq!(fails, 0, "{}: GPU differs from CPU reference", case.name);
}

fn hdr_base(w: u32, h: u32) -> GpuParams {
    GpuParams {
        sdr_white_scale: 240.0 / 80.0,
        paper_white: 240.0,
        peak: 1000.0,
        width: w,
        height: h,
        flags: FLAG_GAMMA_FIX,
        ..Default::default()
    }
}

fn sdr_base(w: u32, h: u32) -> GpuParams {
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

#[test]
fn warp_golden_all_passes() {
    let gpu = Gpu::new_warp().expect("WARP device");
    let mut stage = ShaderStage::new(&gpu)
        .unwrap_or_else(|e| panic!("shader compile failed:\n{}", e.message()));
    let (w, h) = (256u32, 128u32);
    let srgb = scene_srgb8(w, h);
    let hb = hdr_base(w, h);
    let scrgb = to_scrgb_capture(&srgb, hb.sdr_white_scale);
    // FP16 output: half-ULP ≈ 4.9e-4 relative, plus transcendental differences.
    let (abs, rel) = (2e-4, 3e-3);

    let with = |f: &dyn Fn(&mut GpuParams), base: GpuParams| {
        let mut p = base;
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
            name: "hdr_game_no_gammafix",
            params: with(&|p| p.set(FLAG_GAMMA_FIX, false), hb),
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
            name: "hdr_game_full_strength_2000",
            params: with(
                &|p| {
                    p.strength = 1.0;
                    p.peak = 2000.0;
                    p.threshold = 0.6
                },
                hb,
            ),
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
            name: "hdr_levels_saturation",
            params: with(
                &|p| {
                    p.black_level = 0.02;
                    p.gamma = 1.1;
                    p.saturation = 1.3
                },
                hb,
            ),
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
                    p.set_text(&["GPU 0.42 MS", "LAT 13.1 MS"])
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
            params: sdr_base(w, h),
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_dither",
            params: with(&|p| p.set(FLAG_DITHER, true), sdr_base(w, h)),
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_strong",
            params: with(&|p| p.sdr_strength = 1.0, sdr_base(w, h)),
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_enhance_zero",
            params: with(&|p| p.sdr_strength = 0.0, sdr_base(w, h)),
            input: srgb.clone(),
            abs: 1.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_heatmap",
            params: with(&|p| p.set(FLAG_HEATMAP, true), sdr_base(w, h)),
            input: srgb.clone(),
            abs: 1.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_split_text",
            params: with(
                &|p| {
                    p.split_pos = 0.3;
                    p.set_text(&["SDR ENHANCE"])
                },
                sdr_base(w, h),
            ),
            input: srgb.clone(),
            abs: 2.0,
            rel: 0.0,
        },
        Case {
            name: "sdr_screenshot_linear",
            params: with(&|p| p.output_mode = OUTPUT_LINEAR, sdr_base(w, h)),
            input: srgb.clone(),
            abs: 3e-3,
            rel: 1e-2,
        },
        // Odd size exercises the ⅛-res edge handling.
        Case {
            name: "sdr_enhance_odd_size",
            params: sdr_base(101, 37),
            input: scene_srgb8(101, 37),
            abs: 2.0,
            rel: 0.0,
        },
    ];
    for case in cases {
        check(&gpu, &mut stage, case);
    }
}

/// Write the CPU reference too, so testers can diff in an EXR viewer.
#[test]
fn reference_exrs() {
    let (w, h) = (256u32, 128u32);
    let p = hdr_base(w, h);
    let out = reference::run(&p, &to_scrgb_capture(&scene_srgb8(w, h), p.sdr_white_scale));
    write_exr("cpu_reference_hdr_game", w, &out.data);
}

/// GPU timing on WARP is not representative of real GPUs; printed, not asserted.
#[test]
fn warp_timing_smoke() {
    let gpu = Gpu::new_warp().unwrap();
    let mut stage = ShaderStage::new(&gpu).unwrap();
    let mut timer = anyhdr_render::timing::GpuTimer::new(&gpu).unwrap();
    let (w, h) = (640u32, 360u32);
    let p = hdr_base(w, h);
    let input = to_scrgb_capture(&scene_srgb8(w, h), p.sdr_white_scale);
    let src = gpu
        .texture(
            w,
            h,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            false,
            Some((&to_rgba16f_bytes(&input.data), w * 8)),
        )
        .unwrap();
    let dst = gpu
        .texture(w, h, DXGI_FORMAT_R16G16B16A16_FLOAT, true, None)
        .unwrap();
    let (srv, rtv) = (gpu.srv(&src).unwrap(), gpu.rtv(&dst).unwrap());
    for _ in 0..20 {
        timer.measure(&gpu, || stage.convert(&gpu, &srv, &rtv, &p).unwrap());
        unsafe { gpu.context.Flush() };
        std::thread::sleep(std::time::Duration::from_millis(20));
        timer.poll(&gpu);
    }
    println!(
        "WARP 640x360 HDR pass: {:.3} ms (not representative)",
        timer.avg_ms
    );
}
