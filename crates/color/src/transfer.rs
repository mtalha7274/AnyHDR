//! Transfer functions (EOTF / inverse EOTF). All operate on one channel.
//! Negative inputs are handled sign-symmetrically (scRGB can carry negatives).

#[inline]
fn signed(x: f32, f: impl Fn(f32) -> f32) -> f32 {
    if x < 0.0 {
        -f(-x)
    } else {
        f(x)
    }
}

/// Piecewise sRGB EOTF (IEC 61966-2-1): encoded → linear.
pub fn srgb_to_linear(e: f32) -> f32 {
    signed(e, |e| {
        if e <= 0.04045 {
            e / 12.92
        } else {
            ((e + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// Piecewise sRGB inverse EOTF: linear → encoded.
pub fn linear_to_srgb(l: f32) -> f32 {
    signed(l, |l| {
        if l <= 0.0031308 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// Pure power-law gamma 2.2 decode.
pub fn gamma22_to_linear(e: f32) -> f32 {
    signed(e, |e| e.powf(2.2))
}

/// Pure power-law gamma 2.2 encode.
pub fn linear_to_gamma22(l: f32) -> f32 {
    signed(l, |l| l.powf(1.0 / 2.2))
}

/// Windows decodes SDR content with piecewise sRGB in HDR mode, but games are
/// graded on ~2.2 displays. Re-encode with inverse sRGB and decode with 2.2.
/// `dither` is added in the encoded domain (units of encoded value).
pub fn gamma_fix(l: f32, dither: f32) -> f32 {
    gamma22_to_linear(linear_to_srgb(l) + dither)
}

// SMPTE ST 2084 (PQ) constants.
const PQ_M1: f32 = 2610.0 / 16384.0;
const PQ_M2: f32 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f32 = 3424.0 / 4096.0;
const PQ_C2: f32 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f32 = 2392.0 / 4096.0 * 32.0;

/// PQ inverse EOTF: absolute nits → encoded [0, 1].
pub fn nits_to_pq(nits: f32) -> f32 {
    let y = (nits / 10000.0).clamp(0.0, 1.0);
    let ym = y.powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * ym) / (1.0 + PQ_C3 * ym)).powf(PQ_M2)
}

/// PQ EOTF: encoded [0, 1] → absolute nits.
pub fn pq_to_nits(e: f32) -> f32 {
    let e = e.clamp(0.0, 1.0);
    let ep = e.powf(1.0 / PQ_M2);
    let num = (ep - PQ_C1).max(0.0);
    let den = PQ_C2 - PQ_C3 * ep;
    10000.0 * (num / den).powf(1.0 / PQ_M1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_known_values() {
        assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1e-6);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((linear_to_srgb(0.18) - 0.461_356_1).abs() < 1e-5);
        // 8-bit 128 → linear
        assert!((srgb_to_linear(128.0 / 255.0) - 0.215_860_5).abs() < 1e-5);
    }

    #[test]
    fn round_trips() {
        for i in 0..=1000 {
            let x = i as f32 / 1000.0 * 1.5;
            assert!(
                (srgb_to_linear(linear_to_srgb(x)) - x).abs() < 1e-5,
                "srgb {x}"
            );
            assert!(
                (gamma22_to_linear(linear_to_gamma22(x)) - x).abs() < 1e-5,
                "g22 {x}"
            );
            let n = x * 6000.0;
            assert!(
                (pq_to_nits(nits_to_pq(n)) - n).abs() < n * 5e-4 + 1e-3,
                "pq {n}"
            );
        }
        assert!((linear_to_srgb(-0.25) + linear_to_srgb(0.25)).abs() < 1e-7);
    }

    #[test]
    fn pq_known_values() {
        // Reference values from ST 2084 / BT.2100 tables.
        assert!((nits_to_pq(100.0) - 0.508_078).abs() < 1e-4);
        assert!((nits_to_pq(1000.0) - 0.751_827).abs() < 1e-4);
        assert!((nits_to_pq(10000.0) - 1.0).abs() < 1e-6);
        assert!(nits_to_pq(0.0) < 1e-6);
        assert!((pq_to_nits(0.580_689) - 203.0).abs() < 0.5);
    }

    #[test]
    fn gamma_fix_darkens_shadows_only() {
        // piecewise sRGB vs 2.2: 2.2 is darker near black, equal at 0 and 1.
        assert_eq!(gamma_fix(0.0, 0.0), 0.0);
        assert!((gamma_fix(1.0, 0.0) - 1.0).abs() < 1e-6);
        let dark = srgb_to_linear(0.05);
        assert!(gamma_fix(dark, 0.0) < dark * 0.75);
        let mid = srgb_to_linear(0.5);
        assert!((gamma_fix(mid, 0.0) - 0.5f32.powf(2.2)).abs() < 1e-5);
    }
}
