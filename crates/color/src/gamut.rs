//! Gamut matrices (linear RGB, D65).
#![allow(clippy::excessive_precision)]

use crate::{lerp3, Rgb};

/// Linear Display-P3 → linear Rec.709. Used for the optional "wide gamut"
/// expansion: interpreting Rec.709 values as P3 pushes saturated colours
/// outside Rec.709 (negative scRGB channels), which scRGB can carry.
pub const P3_TO_709: [[f32; 3]; 3] = [
    [1.224_940, -0.224_940, 0.0],
    [-0.042_057, 1.042_057, 0.0],
    [-0.019_638, -0.078_636, 1.098_274],
];

/// Linear Rec.709 → linear Rec.2020 (reserved for the v2 HDR10 path).
pub const REC709_TO_2020: [[f32; 3]; 3] = [
    [0.627_404, 0.329_283, 0.043_313],
    [0.069_097, 0.919_540, 0.011_362],
    [0.016_391, 0.088_013, 0.895_595],
];

pub fn mul(m: &[[f32; 3]; 3], c: Rgb) -> Rgb {
    [
        m[0][0] * c[0] + m[0][1] * c[1] + m[0][2] * c[2],
        m[1][0] * c[0] + m[1][1] * c[1] + m[1][2] * c[2],
        m[2][0] * c[0] + m[2][1] * c[1] + m[2][2] * c[2],
    ]
}

/// Mild gamut expansion: `amount` 0 = off, 1 = full "treat as P3".
pub fn expand(c: Rgb, amount: f32) -> Rgb {
    if amount <= 0.0 {
        return c;
    }
    lerp3(c, mul(&P3_TO_709, c), amount)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn white_and_grey_preserved() {
        for g in [0.0, 0.2, 1.0] {
            let o = expand([g; 3], 1.0);
            for ch in o {
                assert!((ch - g).abs() < 1e-5);
            }
            let o = mul(&REC709_TO_2020, [g; 3]);
            for ch in o {
                assert!((ch - g).abs() < 1e-5);
            }
        }
    }
    #[test]
    fn saturated_red_goes_out_of_gamut() {
        let o = expand([1.0, 0.0, 0.0], 1.0);
        assert!(o[0] > 1.0 && o[1] < 0.0);
        assert_eq!(expand([1.0, 0.0, 0.0], 0.0), [1.0, 0.0, 0.0]);
    }
}
