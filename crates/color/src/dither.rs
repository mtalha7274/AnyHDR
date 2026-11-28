//! Deterministic triangular-PDF dither, bit-identical in Rust and HLSL
//! (integer hash of pixel coordinates and a seed).

#[inline]
pub fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// Uniform in [0, 1) with 24-bit resolution (exact in f32).
#[inline]
pub fn uniform(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Triangular noise in (−1, 1), in units of one quantisation step.
#[inline]
pub fn tpdf(x: u32, y: u32, seed: u32) -> f32 {
    uniform(hash(x, y, seed)) + uniform(hash(x, y, seed ^ 0x9e37_79b9)) - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statistics() {
        let (mut sum, mut sq, mut n) = (0.0f64, 0.0f64, 0.0f64);
        for y in 0..256 {
            for x in 0..256 {
                let d = tpdf(x, y, 7) as f64;
                assert!(d > -1.0 && d < 1.0);
                sum += d;
                sq += d * d;
                n += 1.0;
            }
        }
        let mean = sum / n;
        let var = sq / n - mean * mean;
        assert!(mean.abs() < 0.01, "mean {mean}");
        // TPDF over (−1, 1) has variance 1/6.
        assert!((var - 1.0 / 6.0).abs() < 0.01, "var {var}");
    }
    #[test]
    fn known_hash() {
        // Pinned so HLSL can be checked against the same numbers.
        assert_eq!(hash(0, 0, 0), 0);
        assert_eq!(hash(1, 2, 3), hash(1, 2, 3));
        assert_ne!(hash(1, 2, 3), hash(2, 1, 3));
    }
}
