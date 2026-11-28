//! CPU reference of the complete GPU pipeline (`shaders/*.hlsl`).
//!
//! `run` produces exactly what the shaders write to the render target, before
//! the render target's own quantisation (UNORM rounding / FP16 conversion).

use crate::params::*;
use crate::{
    adjust_saturation, dither, enhance, font, gamut, heatmap, itm, luminance, saturate, transfer,
    Rgb, SCRGB_WHITE_NITS,
};

/// RGBA float image, row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<[f32; 4]>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            data: vec![[0.0, 0.0, 0.0, 1.0]; (width * height) as usize],
        }
    }
    pub fn from_fn(width: u32, height: u32, f: impl Fn(u32, u32) -> Rgb) -> Self {
        let mut img = Self::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let c = f(x, y);
                img.data[(y * width + x) as usize] = [c[0], c[1], c[2], 1.0];
            }
        }
        img
    }
    pub fn get(&self, x: u32, y: u32) -> Rgb {
        let p = self.data[(y * self.width + x) as usize];
        [p[0], p[1], p[2]]
    }
    pub fn get_clamped(&self, x: i64, y: i64) -> Rgb {
        let x = x.clamp(0, self.width as i64 - 1) as u32;
        let y = y.clamp(0, self.height as i64 - 1) as u32;
        self.get(x, y)
    }
}

/// Seeds for the two dither layers.
pub const SEED_INPUT: u32 = 0x1234_5678;
pub const SEED_OUTPUT: u32 = 0x0bad_cafe;

fn d_in(p: &GpuParams, x: u32, y: u32) -> f32 {
    if p.has(FLAG_DITHER) && p.tone_mode == TONE_HDR {
        dither::tpdf(x, y, p.frame_seed ^ SEED_INPUT) / 255.0
    } else {
        0.0
    }
}

/// Steps 1–5 of the pipeline: decode, gamma fix (+ input dither),
/// black level / gamma, saturation, optional wide gamut.
/// Returns normalised SDR linear (1.0 = SDR white).
pub fn pre_tone(p: &GpuParams, c: Rgb, x: u32, y: u32) -> Rgb {
    let d = d_in(p, x, y);
    let mut l = [0.0f32; 3];
    for k in 0..3 {
        let v = if p.input_mode == INPUT_SCRGB {
            let n = (c[k] / p.sdr_white_scale).max(0.0);
            let e = transfer::linear_to_srgb(n);
            let dd = if e > 0.0 { d } else { 0.0 };
            if p.has(FLAG_GAMMA_FIX) {
                transfer::gamma22_to_linear(e + dd)
            } else {
                transfer::srgb_to_linear(e + dd)
            }
        } else {
            let e = c[k];
            let dd = if e > 0.0 { d } else { 0.0 };
            transfer::gamma22_to_linear(e + dd)
        };
        let v = v.max(0.0);
        // Black level / gamma.
        let v = (v - p.black_level).max(0.0) / (1.0 - p.black_level);
        l[k] = v.powf(p.gamma);
    }
    let l = adjust_saturation(l, p.saturation);
    if p.tone_mode == TONE_HDR {
        gamut::expand(l, p.wide_gamut)
    } else {
        l
    }
}

/// HDR tone stage: normalised SDR linear → normalised HDR (1.0 = paper white).
pub fn hdr_tone(p: &GpuParams, l: Rgb) -> Rgb {
    let ip = p.itm();
    if p.has(FLAG_BROADCAST) {
        itm::expand_broadcast(l, &ip)
    } else {
        itm::expand_game(l, &ip)
    }
}

/// "Normalised output" (1.0 = paper white / display white) of an untouched pixel.
pub fn passthrough(p: &GpuParams, c: Rgb) -> Rgb {
    if p.input_mode == INPUT_SCRGB {
        let k = SCRGB_WHITE_NITS / p.paper_white;
        [c[0] * k, c[1] * k, c[2] * k]
    } else {
        c.map(transfer::gamma22_to_linear)
    }
}

/// Encode normalised output for the render target. `dither_ok` allows the
/// output dither (off for UI colours and passthrough).
pub fn encode(p: &GpuParams, o: Rgb, x: u32, y: u32, dither_ok: bool) -> Rgb {
    match p.output_mode {
        OUTPUT_SCRGB => {
            let k = p.paper_white / SCRGB_WHITE_NITS;
            [o[0] * k, o[1] * k, o[2] * k]
        }
        OUTPUT_UNORM_G22 => {
            let d = if dither_ok && p.has(FLAG_DITHER) {
                dither::tpdf(x, y, p.frame_seed ^ SEED_OUTPUT) / 255.0
            } else {
                0.0
            };
            o.map(|v| {
                let e = transfer::linear_to_gamma22(saturate(v));
                if e > 0.0 && e < 1.0 {
                    saturate(e + d)
                } else {
                    e
                }
            })
        }
        _ => o,
    }
}

/// Low-resolution blur base for SDR Enhance (blurred perceptual luma).
#[derive(Clone, Debug)]
pub struct BlurBase {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl BlurBase {
    fn at(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        self.data[y * self.width as usize + x]
    }
    /// Bilinear sample at full-resolution pixel (x, y), texel centres at j+0.5.
    pub fn sample(&self, x: u32, y: u32) -> f32 {
        let ds = enhance::DOWNSCALE as f32;
        let fx = (x as f32 + 0.5) / ds - 0.5;
        let fy = (y as f32 + 0.5) / ds - 0.5;
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let a = self.at(x0, y0) + (self.at(x0 + 1, y0) - self.at(x0, y0)) * tx;
        let b = self.at(x0, y0 + 1) + (self.at(x0 + 1, y0 + 1) - self.at(x0, y0 + 1)) * tx;
        a + (b - a) * ty
    }
}

pub fn low_res_size(w: u32, h: u32) -> (u32, u32) {
    let ds = enhance::DOWNSCALE;
    (w.div_ceil(ds), h.div_ceil(ds))
}

/// Pass 1: average perceptual luma over DOWNSCALE² blocks.
pub fn blur_downsample(p: &GpuParams, input: &Image) -> BlurBase {
    let (lw, lh) = low_res_size(input.width, input.height);
    let ds = enhance::DOWNSCALE as i64;
    let mut data = vec![0.0; (lw * lh) as usize];
    for j in 0..lh as i64 {
        for i in 0..lw as i64 {
            let mut sum = 0.0;
            for dy in 0..ds {
                for dx in 0..ds {
                    let x = (i * ds + dx).min(input.width as i64 - 1);
                    let y = (j * ds + dy).min(input.height as i64 - 1);
                    let c = input.get(x as u32, y as u32);
                    sum += enhance::perceptual_luma(pre_tone(p, c, x as u32, y as u32));
                }
            }
            data[(j * lw as i64 + i) as usize] = sum / (ds * ds) as f32;
        }
    }
    BlurBase {
        width: lw,
        height: lh,
        data,
    }
}

/// Pass 2/3: separable Gaussian, clamp-to-edge.
pub fn blur_pass(src: &BlurBase, horizontal: bool) -> BlurBase {
    let w = enhance::blur_weights();
    let mut out = src.clone();
    for y in 0..src.height as i64 {
        for x in 0..src.width as i64 {
            let mut s = w[0] * src.at(x, y);
            for i in 1..=enhance::BLUR_RADIUS as i64 {
                let wi = w[i as usize];
                s += if horizontal {
                    wi * (src.at(x - i, y) + src.at(x + i, y))
                } else {
                    wi * (src.at(x, y - i) + src.at(x, y + i))
                };
            }
            out.data[(y * src.width as i64 + x) as usize] = s;
        }
    }
    out
}

pub fn run_blur(p: &GpuParams, input: &Image) -> BlurBase {
    blur_pass(&blur_pass(&blur_downsample(p, input), true), false)
}

/// The main pixel shader for one pixel.
pub fn shade_pixel(p: &GpuParams, input: &Image, blur: Option<&BlurBase>, x: u32, y: u32) -> Rgb {
    let c = input.get(x, y);

    // Stats text overlay.
    if p.has(FLAG_TEXT) {
        let cols = p.text_dims & 0xffff;
        let rows = p.text_dims >> 16;
        if let Some(lit) = font::sample(&p.text, cols, rows, x, y) {
            let o = if lit { [1.0; 3] } else { [0.0; 3] };
            return encode(p, o, x, y, false);
        }
    }

    // A/B split: divider, then untouched input on the left.
    if p.split_pos >= 0.0 {
        let sx = p.split_pos * p.width as f32;
        let px = x as f32 + 0.5;
        if (px - sx).abs() < 1.0 {
            return encode(p, [1.0; 3], x, y, false);
        }
        if px < sx {
            return raw_passthrough(p, c, x, y);
        }
    }

    if p.tone_mode == TONE_PASSTHROUGH {
        return raw_passthrough(p, c, x, y);
    }

    let l = pre_tone(p, c, x, y);

    if p.has(FLAG_HEATMAP) {
        // Always the HDR-mode nits, so it is meaningful on SDR monitors too.
        let nits = luminance(hdr_tone(p, l)) * p.paper_white;
        return encode(p, heatmap::colour(nits), x, y, false);
    }

    let o = if p.tone_mode == TONE_HDR {
        hdr_tone(p, l)
    } else {
        let base = blur
            .map(|b| b.sample(x, y))
            .unwrap_or_else(|| enhance::perceptual_luma(l));
        enhance::enhance(l, base, p.sdr_strength)
    };
    encode(p, o, x, y, true)
}

/// Exact copy when input and output encodings match, else a plain conversion.
fn raw_passthrough(p: &GpuParams, c: Rgb, x: u32, y: u32) -> Rgb {
    match (p.input_mode, p.output_mode) {
        (INPUT_SCRGB, OUTPUT_SCRGB) | (INPUT_UNORM, OUTPUT_UNORM_G22) => c,
        _ => encode(p, passthrough(p, c), x, y, false),
    }
}

/// Run the whole pipeline (blur passes when needed + main pass).
pub fn run(p: &GpuParams, input: &Image) -> Image {
    let blur = if p.tone_mode == TONE_SDR_ENHANCE && !p.has(FLAG_HEATMAP) {
        Some(run_blur(p, input))
    } else {
        None
    };
    let mut out = Image::new(input.width, input.height);
    for y in 0..input.height {
        for x in 0..input.width {
            let o = shade_pixel(p, input, blur.as_ref(), x, y);
            out.data[(y * input.width + x) as usize] = [o[0], o[1], o[2], 1.0];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdr_params() -> GpuParams {
        GpuParams {
            width: 64,
            height: 16,
            flags: FLAG_GAMMA_FIX,
            ..Default::default()
        }
    }

    #[test]
    fn hdr_black_is_black_and_white_follows_curve() {
        let p = hdr_params();
        let img = Image::from_fn(4, 1, |x, _| [x as f32 / 3.0 * p.sdr_white_scale; 3]);
        let out = run(&p, &img);
        assert_eq!(out.get(0, 0), [0.0; 3]);
        let white = out.get(3, 0)[0] * SCRGB_WHITE_NITS;
        let expect = (1.0 + p.itm().amount()) * p.paper_white;
        assert!((white - expect).abs() < 0.5, "{white} vs {expect}");
    }

    #[test]
    fn passthrough_is_exact() {
        let p = GpuParams {
            tone_mode: TONE_PASSTHROUGH,
            ..hdr_params()
        };
        let img = Image::from_fn(8, 2, |x, y| [x as f32 * 0.3, y as f32, 0.7]);
        assert_eq!(run(&p, &img).data, img.data);
    }

    #[test]
    fn sdr_enhance_zero_strength_is_identity() {
        let p = GpuParams {
            input_mode: INPUT_UNORM,
            output_mode: OUTPUT_UNORM_G22,
            tone_mode: TONE_SDR_ENHANCE,
            sdr_strength: 0.0,
            flags: 0,
            width: 40,
            height: 24,
            ..Default::default()
        };
        let img = Image::from_fn(40, 24, |x, y| [x as f32 / 39.0, y as f32 / 23.0, 0.5]);
        let out = run(&p, &img);
        for (a, b) in out.data.iter().zip(&img.data) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn mid_tones_keep_paper_white_level() {
        // A mid-grey (below the threshold) must come out at x · paper white.
        let p = GpuParams {
            flags: 0,
            ..hdr_params()
        };
        let x = 0.2f32;
        let e = transfer::linear_to_srgb(x);
        let c = transfer::srgb_to_linear(e) * p.sdr_white_scale;
        let out = shade_pixel(&p, &Image::from_fn(1, 1, |_, _| [c; 3]), None, 0, 0);
        assert!((out[0] * 80.0 - x * p.paper_white).abs() < 0.05);
    }

    #[test]
    fn heatmap_and_split_and_text() {
        let mut p = hdr_params();
        p.set(FLAG_HEATMAP, true);
        let img = Image::from_fn(64, 16, |_, _| [p.sdr_white_scale; 3]);
        let out = run(&p, &img);
        // SDR white at strength .75 → 800 nits → orange/red band, shown at paper white.
        let c = out.get(40, 12);
        assert!(c[0] > c[2], "{c:?}");
        p.set(FLAG_HEATMAP, false);
        p.split_pos = 0.5;
        let out = run(&p, &img);
        assert_eq!(out.get(5, 12), img.get(5, 12));
        p.set_text(&["HDR"]);
        let out = run(&p, &img);
        assert_eq!(
            out.get(font::ORIGIN, font::ORIGIN),
            [p.paper_white / 80.0; 3]
        );
    }
}
