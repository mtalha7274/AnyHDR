//! Pure-Rust colour maths for AnyHDR.
//!
//! Everything the GPU does is defined here first. The HLSL in `shaders/` mirrors
//! these functions line by line, and the WARP golden tests compare the two.
//!
//! Conventions:
//! * "normalised SDR linear": 1.0 = SDR (diffuse/UI) white.
//! * nits: absolute luminance, cd/m².
//! * scRGB: linear Rec.709 primaries, 1.0 = 80 nits.

#![forbid(unsafe_code)]

pub mod bt2446a;
pub mod dither;
pub mod enhance;
pub mod font;
pub mod gamut;
pub mod heatmap;
pub mod itm;
pub mod oklab;
pub mod params;
pub mod reference;
pub mod tonemap;
pub mod transfer;

/// Nits represented by scRGB 1.0.
pub const SCRGB_WHITE_NITS: f32 = 80.0;

pub type Rgb = [f32; 3];

/// Rec.709 / sRGB relative luminance.
#[inline]
pub fn luminance(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[inline]
pub fn max3(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}

#[inline]
pub fn scale(c: Rgb, k: f32) -> Rgb {
    [c[0] * k, c[1] * k, c[2] * k]
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn lerp3(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

#[inline]
pub fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// HLSL `smoothstep`.
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = saturate((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

/// Saturation around Rec.709 luminance; `s = 1` is identity. Result clamped ≥ 0.
#[inline]
pub fn adjust_saturation(c: Rgb, s: f32) -> Rgb {
    let y = luminance(c);
    [
        (y + s * (c[0] - y)).max(0.0),
        (y + s * (c[1] - y)).max(0.0),
        (y + s * (c[2] - y)).max(0.0),
    ]
}
