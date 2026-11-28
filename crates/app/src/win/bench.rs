//! `AnyHDR.exe --bench`: GPU cost of the conversion pass on every hardware
//! adapter, at 1080p and 1440p, for each mode (brief §3 performance targets).

use anyhdr_color::params::*;
use anyhdr_render::readback::to_rgba16f_bytes;
use anyhdr_render::timing::GpuTimer;
use anyhdr_render::{ConversionStage, Gpu, ShaderStage};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const ITER: u32 = 100;

fn adapters() -> Vec<IDXGIAdapter1> {
    let mut v = vec![];
    unsafe {
        if let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut i = 0;
            while let Ok(a) = f.EnumAdapters1(i) {
                if let Ok(d) = a.GetDesc1() {
                    if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                        v.push(a);
                    }
                }
                i += 1;
            }
        }
    }
    v
}

fn bench_one(
    gpu: &Gpu,
    stage: &mut ShaderStage,
    w: u32,
    h: u32,
    p: &GpuParams,
) -> windows::core::Result<f64> {
    let fp16 = p.input_mode == INPUT_SCRGB;
    let px: Vec<[f32; 4]> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let v = (x as f32 / w as f32) * if fp16 { p.sdr_white_scale } else { 1.0 };
            [v, (y as f32 / h as f32) * v, 0.3 * v, 1.0]
        })
        .collect();
    let (fmt, bytes, pitch) = if fp16 {
        (DXGI_FORMAT_R16G16B16A16_FLOAT, to_rgba16f_bytes(&px), w * 8)
    } else {
        (
            DXGI_FORMAT_B8G8R8A8_UNORM,
            anyhdr_render::readback::to_bgra8_bytes(&px),
            w * 4,
        )
    };
    let src = gpu.texture(w, h, fmt, false, Some((&bytes, pitch)))?;
    let out_fmt = if p.output_mode == OUTPUT_SCRGB {
        DXGI_FORMAT_R16G16B16A16_FLOAT
    } else {
        DXGI_FORMAT_B8G8R8A8_UNORM
    };
    let dst = gpu.texture(w, h, out_fmt, true, None)?;
    let (srv, rtv) = (gpu.srv(&src)?, gpu.rtv(&dst)?);
    let mut timer = GpuTimer::new(gpu)?;
    for _ in 0..20 {
        stage.convert(gpu, &srv, &rtv, p)?;
    }
    timer.wait_last(gpu);
    timer.measure(gpu, || -> windows::core::Result<()> {
        for _ in 0..ITER {
            stage.convert(gpu, &srv, &rtv, p)?;
        }
        Ok(())
    })?;
    Ok(timer.wait_last(gpu) / ITER as f64)
}

pub fn run() -> String {
    let mut out = String::from("AnyHDR GPU benchmark (conversion passes only, synthetic frame)\n");
    out += &format!("Windows build {}\n\n", anyhdr_display::windows_build());
    for a in adapters() {
        let gpu = match Gpu::new(Some(&a)) {
            Ok(g) => g,
            Err(e) => {
                out += &format!("adapter failed: {e}\n");
                continue;
            }
        };
        out += &format!("{}\n", gpu.adapter_name);
        let mut stage = match ShaderStage::new(&gpu) {
            Ok(s) => s,
            Err(e) => {
                out += &format!("  shader compile failed: {e}\n");
                continue;
            }
        };
        let hdr = GpuParams {
            flags: FLAG_GAMMA_FIX | FLAG_DITHER,
            ..Default::default()
        };
        let mut broadcast = hdr;
        broadcast.set(FLAG_BROADCAST, true);
        let sdr = GpuParams {
            input_mode: INPUT_UNORM,
            output_mode: OUTPUT_UNORM_G22,
            tone_mode: TONE_SDR_ENHANCE,
            flags: FLAG_DITHER,
            ..Default::default()
        };
        for (w, h) in [(1920u32, 1080u32), (2560, 1440)] {
            for (name, base) in [
                ("HDR Game", hdr),
                ("HDR Broadcast", broadcast),
                ("SDR Enhance", sdr),
            ] {
                let p = GpuParams {
                    width: w,
                    height: h,
                    ..base
                };
                match bench_one(&gpu, &mut stage, w, h, &p) {
                    Ok(ms) => out += &format!("  {w}x{h} {name:14} {ms:.3} ms/frame\n"),
                    Err(e) => out += &format!("  {w}x{h} {name:14} failed: {e}\n"),
                }
            }
        }
        out += "\n";
    }
    out += "Targets: <= 0.5 ms at 1440p on RX 6600; <= 1.5 ms at 1080p on Intel UHD 630.\n";
    out
}
