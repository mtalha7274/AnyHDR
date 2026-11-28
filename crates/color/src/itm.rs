//! Inverse tone mapping (SDR → HDR), non-ML.
//!
//! Both curves work on the max-channel signal `s = max(r, g, b)` of normalised
//! SDR linear input and scale RGB together (hue preserving). The output is
//! "normalised HDR" where 1.0 = paper white; multiply by paper white for nits.

use crate::{bt2446a, lerp, lerp3, luminance, max3, scale, smoothstep, Rgb};

/// Fraction of desaturation towards equal-luminance grey right at peak.
pub const HIGHLIGHT_DESAT: f32 = 0.25;
/// Desaturation starts at this fraction of peak.
pub const DESAT_START: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItmParams {
    /// Nits that SDR mid-tones / diffuse white map to.
    pub paper_white: f32,
    /// Display peak in nits.
    pub peak: f32,
    /// Normalised signal above which highlights expand (0 < t < 1).
    pub threshold: f32,
    /// 0 = no expansion (identity), 1 = SDR white reaches peak.
    pub strength: f32,
}

impl Default for ItmParams {
    fn default() -> Self {
        Self {
            paper_white: 200.0,
            peak: 1000.0,
            threshold: 0.7,
            strength: 0.75,
        }
    }
}

impl ItmParams {
    /// Peak relative to paper white, never below 1.
    pub fn ratio(&self) -> f32 {
        (self.peak / self.paper_white).max(1.0)
    }
    /// Expansion amount `A = h·(R−1)`.
    pub fn amount(&self) -> f32 {
        self.strength.clamp(0.0, 1.0) * (self.ratio() - 1.0)
    }
}

/// "Game" curve on the scalar signal. Identity below `t`; above, adds `A·u²`
/// with `u = min((s−t)/(1−t), 1)`. `f(t) = t`, `f'(t) = 1` (C¹), monotonic.
pub fn game_curve(s: f32, t: f32, a: f32) -> f32 {
    if s <= t {
        s
    } else {
        let u = ((s - t) / (1.0 - t)).min(1.0);
        s + a * u * u
    }
}

/// Derivative of [`game_curve`] (for tests and documentation).
pub fn game_curve_slope(s: f32, t: f32, a: f32) -> f32 {
    if s <= t || s >= 1.0 {
        1.0
    } else {
        1.0 + 2.0 * a * (s - t) / ((1.0 - t) * (1.0 - t))
    }
}

/// Desaturate near peak, then hue-preserving clamp so no channel exceeds `r`.
pub fn highlight_rolloff(o: Rgb, r: f32) -> Rgb {
    let m = max3(o);
    let k = HIGHLIGHT_DESAT * smoothstep(DESAT_START, 1.0, m / r);
    let y = luminance(o);
    let o = lerp3(o, [y, y, y], k);
    let m2 = max3(o);
    if m2 > r {
        scale(o, r / m2)
    } else {
        o
    }
}

/// Ratio-scale `c` so its max channel goes from `s` to `fs`, then roll off.
fn apply(c: Rgb, s: f32, fs: f32, p: &ItmParams) -> Rgb {
    if s <= 0.0 {
        return c;
    }
    let o = scale(c, fs / s);
    let r = p.peak / p.paper_white;
    if r < 1.0 {
        // Peak below paper white: plain hue-preserving clip at peak.
        let m = max3(o);
        return if m > r { scale(o, r / m) } else { o };
    }
    highlight_rolloff(o, r)
}

/// "Game" preset: normalised SDR linear → normalised HDR (1.0 = paper white).
pub fn expand_game(c: Rgb, p: &ItmParams) -> Rgb {
    let s = max3(c);
    let fs = game_curve(s, p.threshold, p.amount());
    apply(c, s, fs, p)
}

/// "Broadcast" preset: BT.2446 Method A inverse blended with the identity
/// (paper-white anchored) mapping by `strength`.
pub fn expand_broadcast(c: Rgb, p: &ItmParams) -> Rgb {
    let s = max3(c);
    if s <= 0.0 {
        return c;
    }
    let lin = s * p.paper_white;
    let bt = bt2446a::inverse_nits(s.min(1.0), p.peak.max(p.paper_white));
    let target = lerp(lin, bt, p.strength.clamp(0.0, 1.0));
    apply(c, s, target / p.paper_white, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oklab;

    fn params() -> Vec<ItmParams> {
        let mut v = vec![];
        for &pw in &[80.0, 200.0, 300.0] {
            for &pk in &[400.0, 1000.0, 2000.0] {
                for &t in &[0.6, 0.7, 0.75] {
                    for &h in &[0.0, 0.5, 1.0] {
                        v.push(ItmParams {
                            paper_white: pw,
                            peak: pk,
                            threshold: t,
                            strength: h,
                        });
                    }
                }
            }
        }
        v
    }

    #[test]
    fn curve_is_c1_and_monotonic() {
        for p in params() {
            let (t, a) = (p.threshold, p.amount());
            // C⁰ and C¹ at the threshold.
            let e = 1e-3;
            assert!((game_curve(t + e, t, a) - (t + e)).abs() < 1e-3 * (1.0 + a));
            let slope_right = (game_curve(t + e, t, a) - game_curve(t, t, a)) / e;
            assert!((slope_right - 1.0).abs() < 2.0 * a * e / ((1.0 - t) * (1.0 - t)) + 1e-3);
            assert!((game_curve_slope(t + 1e-6, t, a) - 1.0).abs() < 1e-3);
            let mut prev = -1.0;
            for i in 0..=2000 {
                let s = i as f32 / 1000.0;
                let f = game_curve(s, t, a);
                assert!(f >= prev, "not monotonic at {s}");
                prev = f;
            }
        }
    }

    #[test]
    fn black_stays_black_and_shadows_untouched() {
        for p in params() {
            assert_eq!(expand_game([0.0; 3], &p), [0.0; 3]);
            assert_eq!(expand_broadcast([0.0; 3], &p), [0.0; 3]);
            // Below threshold the Game curve is exactly identity (in paper-white units).
            for i in 0..=50 {
                let x = i as f32 / 50.0 * p.threshold;
                let o = expand_game([x, x * 0.5, x * 0.25], &p);
                assert!((o[0] - x).abs() < 1e-6 && (o[1] - x * 0.5).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn sdr_white_maps_to_paper_white_without_expansion_and_to_target_with() {
        for p in params() {
            let o = expand_game([1.0; 3], &ItmParams { strength: 0.0, ..p });
            assert!((o[0] - 1.0).abs() < 1e-6, "{p:?}");
            let o = expand_broadcast([1.0; 3], &ItmParams { strength: 0.0, ..p });
            assert!((o[0] - 1.0).abs() < 1e-5, "{p:?}");
            // With expansion SDR white goes to 1 + h(R−1), i.e. peak at h = 1.
            let o = expand_game([1.0; 3], &p);
            let expect = (1.0 + p.amount()).min(p.peak / p.paper_white);
            assert!((o[0] - expect).abs() < 1e-4, "{p:?} {o:?}");
        }
    }

    #[test]
    fn never_exceeds_peak() {
        for p in params() {
            let r = p.peak / p.paper_white;
            for i in 0..=40 {
                for j in 0..=10 {
                    let s = i as f32 / 20.0; // up to 2.0 (over-range input)
                    let c = [s, s * j as f32 / 10.0, s * 0.3];
                    for o in [expand_game(c, &p), expand_broadcast(c, &p)] {
                        assert!(max3(o) <= r * (1.0 + 1e-5), "{p:?} {c:?} {o:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn broadcast_monotonic() {
        for p in params() {
            let mut prev = -1.0;
            for i in 0..=1000 {
                let s = i as f32 / 1000.0;
                let o = expand_broadcast([s; 3], &p)[0];
                assert!(o >= prev - 1e-6, "{p:?} at {s}: {o} < {prev}");
                prev = o;
            }
        }
    }

    /// Hue drift across a palette must stay below a tolerance (Oklab hue angle).
    #[test]
    fn hue_drift_bounded() {
        let palette: [Rgb; 10] = [
            [0.8, 0.1, 0.1],
            [0.1, 0.7, 0.1],
            [0.1, 0.2, 0.9],
            [0.9, 0.8, 0.1],
            [0.9, 0.6, 0.45],  // skin
            [0.75, 0.5, 0.38], // skin
            [0.2, 0.8, 0.9],
            [0.9, 0.2, 0.8],
            [1.0, 0.5, 0.0],
            [0.95, 0.9, 0.85],
        ];
        // Uniform RGB scaling is exactly hue-preserving; the near-peak desaturation
        // (mixing towards grey) moves Oklab hue slightly. See DECISIONS D-007.
        const TOL_DEG: f32 = 5.0;
        for p in params() {
            for &c in &palette {
                for f in [expand_game, expand_broadcast] {
                    let o = f(c, &p);
                    let d = oklab::hue_difference_deg(c, o);
                    // Grey-ish colours have unstable hue; only test chromatic ones.
                    if oklab::chroma(c) > 0.03 {
                        assert!(d < TOL_DEG, "{p:?} {c:?} -> {o:?}: {d}°");
                    }
                }
            }
        }
    }
}
