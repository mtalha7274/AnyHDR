//! SDR Enhance maths ("HDR-like" look for SDR displays). Not HDR.
//!
//! Works on display-referred linear RGB in [0, 1] (gamma-2.2 decoded) and a
//! blurred perceptual-luma base `base` (see `reference::blur_*`).

use crate::{adjust_saturation, luminance, saturate, scale, transfer, Rgb};

/// Full-resolution pixels per low-resolution blur texel (each axis).
pub const DOWNSCALE: u32 = 8;
/// Blur taps on each side of the centre.
pub const BLUR_RADIUS: i32 = 6;
pub const BLUR_SIGMA: f32 = 2.5;
/// Local-contrast gain at strength 1.
pub const LC_GAIN: f32 = 1.0;
/// Soft limiter on the detail signal (halo control): d / (1 + |d|·LC_SOFT).
pub const LC_SOFT: f32 = 8.0;
/// S-curve amount at strength 1 (slope 1 − 2a at the ends, 1 + a at mid-grey).
pub const SHAPE: f32 = 0.15;
/// Extra saturation at strength 1.
pub const SAT_BOOST: f32 = 0.2;

/// Normalised Gaussian weights for offsets 0..=BLUR_RADIUS.
pub fn blur_weights() -> [f32; BLUR_RADIUS as usize + 1] {
    let mut w = [0.0f32; BLUR_RADIUS as usize + 1];
    let mut sum = 0.0;
    for (i, wi) in w.iter_mut().enumerate() {
        let x = i as f32;
        *wi = (-(x * x) / (2.0 * BLUR_SIGMA * BLUR_SIGMA)).exp();
        sum += if i == 0 { *wi } else { 2.0 * *wi };
    }
    for wi in w.iter_mut() {
        *wi /= sum;
    }
    w
}

/// Perceptual luma used for the blur base.
pub fn perceptual_luma(c: Rgb) -> f32 {
    transfer::linear_to_gamma22(luminance(c).max(0.0))
}

/// Mild toe/shoulder S-curve on perceptual luma. Monotonic for a < 0.5.
pub fn s_curve(v: f32, a: f32) -> f32 {
    v + 4.0 * a * (v - 0.5) * v * (1.0 - v)
}

/// Apply SDR Enhance. `strength` 0 = identity (up to clamping to [0, 1]).
pub fn enhance(c: Rgb, base: f32, strength: f32) -> Rgb {
    let y = luminance(c);
    let v = transfer::linear_to_gamma22(y.max(0.0));
    let mut d = v - base;
    d /= 1.0 + d.abs() * LC_SOFT;
    let v2 = saturate(v + strength * LC_GAIN * d);
    let v3 = s_curve(v2, SHAPE * strength);
    let y3 = transfer::gamma22_to_linear(v3);
    let o = if y > 1e-6 { scale(c, y3 / y) } else { [y3; 3] };
    let o = adjust_saturation(o, 1.0 + SAT_BOOST * strength);
    [saturate(o[0]), saturate(o[1]), saturate(o[2])]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_at_zero_strength() {
        for i in 0..=20 {
            for j in 0..=4 {
                let c = [i as f32 / 20.0, j as f32 / 4.0, 0.3];
                let o = enhance(c, 0.123, 0.0);
                for k in 0..3 {
                    assert!((o[k] - c[k]).abs() < 1e-5, "{c:?} {o:?}");
                }
            }
        }
    }
    #[test]
    fn black_white_fixed_and_curve_monotonic() {
        assert_eq!(s_curve(0.0, SHAPE), 0.0);
        assert!((s_curve(1.0, SHAPE) - 1.0).abs() < 1e-6);
        let mut prev = -1.0;
        for i in 0..=1000 {
            let v = s_curve(i as f32 / 1000.0, SHAPE);
            assert!(v > prev);
            prev = v;
        }
        // Flat field (base == own luma): only the S-curve acts, black/white fixed.
        assert_eq!(enhance([0.0; 3], 0.0, 1.0), [0.0; 3]);
        let w = enhance([1.0; 3], 1.0, 1.0);
        assert!(w.iter().all(|&x| (x - 1.0).abs() < 1e-5));
    }
    #[test]
    fn local_contrast_pushes_away_from_base() {
        let c = [0.3; 3];
        let v = perceptual_luma(c);
        let brighter = enhance(c, v - 0.1, 1.0);
        let darker = enhance(c, v + 0.1, 1.0);
        let flat = enhance(c, v, 1.0);
        assert!(brighter[0] > flat[0] && darker[0] < flat[0]);
    }
    #[test]
    fn weights_normalised() {
        let w = blur_weights();
        let s: f32 = w[0] + 2.0 * w[1..].iter().sum::<f32>();
        assert!((s - 1.0).abs() < 1e-6);
    }
}
