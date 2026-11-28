//! ITU-R BT.2446 Method A, implemented from the published equations.
//!
//! The Recommendation specifies the HDR→SDR (forward) luma mapping. The SDR→HDR
//! inverse here is the algebraic inverse of each step, derived for AnyHDR.
//! Signals are linear, normalised: SDR 1.0 = L_SDR (100 nits), HDR output in nits.

pub const L_SDR: f32 = 100.0;

/// ρ(L) = 1 + 32·(L / 10000)^(1/2.4)
pub fn rho(l: f32) -> f32 {
    1.0 + 32.0 * (l / 10000.0).powf(1.0 / 2.4)
}

/// Forward tone curve segment: Y'p (perceptual HDR) → Y'c.
pub fn forward_tone(yp: f32) -> f32 {
    if yp <= 0.7399 {
        1.0770 * yp
    } else if yp < 0.9909 {
        -1.1510 * yp * yp + 2.7811 * yp - 0.6302
    } else {
        0.5 * yp + 0.5
    }
}

/// Inverse of [`forward_tone`]. The spec's linear and quadratic segments meet
/// with a 5e-4 step; the inverse clamps the quadratic branch at 0.7399 so the
/// result is monotonic non-decreasing.
pub fn inverse_tone(yc: f32) -> f32 {
    if yc <= 0.7399 * 1.0770 {
        yc / 1.0770
    } else if yc <= 0.5 * 0.9909 + 0.5 {
        // Solve 1.1510·y² − 2.7811·y + (0.6302 + yc) = 0, smaller root.
        let disc = (2.7811f32 * 2.7811 - 4.0 * 1.1510 * (0.6302 + yc)).max(0.0);
        ((2.7811 - disc.sqrt()) / (2.0 * 1.1510)).max(0.7399)
    } else {
        2.0 * yc - 1.0
    }
}

/// Forward luma mapping: HDR nits (peak `l_hdr`) → SDR normalised linear.
pub fn forward(nits: f32, l_hdr: f32) -> f32 {
    let yh = (nits / l_hdr).clamp(0.0, 1.0).powf(1.0 / 2.4);
    let ph = rho(l_hdr);
    let yp = (1.0 + (ph - 1.0) * yh).ln() / ph.ln();
    let yc = forward_tone(yp);
    let ps = rho(L_SDR);
    let ys = (ps.powf(yc) - 1.0) / (ps - 1.0);
    ys.powf(2.4)
}

/// Inverse luma mapping: SDR normalised linear [0, 1] → HDR nits (peak `l_hdr`).
pub fn inverse_nits(s: f32, l_hdr: f32) -> f32 {
    let ys = s.clamp(0.0, 1.0).powf(1.0 / 2.4);
    let ps = rho(L_SDR);
    let yc = (1.0 + (ps - 1.0) * ys).ln() / ps.ln();
    let yp = inverse_tone(yc);
    let ph = rho(l_hdr);
    let yh = (ph.powf(yp) - 1.0) / (ph - 1.0);
    yh.powf(2.4) * l_hdr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        for l in [400.0, 1000.0, 2000.0] {
            assert!(inverse_nits(0.0, l).abs() < 1e-6);
            assert!((inverse_nits(1.0, l) - l).abs() < l * 1e-4);
        }
    }

    #[test]
    fn inverse_round_trips_forward() {
        for l in [400.0f32, 1000.0, 2000.0] {
            for i in 1..=200 {
                let s = i as f32 / 200.0;
                let n = inverse_nits(s, l);
                let back = forward(n, l);
                // The spec's 5e-4 segment step near Y'p=0.74 limits accuracy there.
                assert!(
                    (back - s).abs() < 2e-3 + s * 2e-3,
                    "L={l} s={s} n={n} back={back}"
                );
            }
        }
    }

    #[test]
    fn monotonic() {
        let mut prev = -1.0;
        for i in 0..=10000 {
            let v = inverse_nits(i as f32 / 10000.0, 1000.0);
            assert!(v >= prev);
            prev = v;
        }
    }
}
