//! HDR → SDR tone mapping for the PNG preview of HDR screenshots.

use crate::{max3, scale, transfer, Rgb};

/// Knee (in paper-white units) below which the preview is untouched.
pub const KNEE: f32 = 0.8;

/// Identity below `KNEE`, exponential shoulder approaching 1 above (C¹).
pub fn shoulder(s: f32) -> f32 {
    if s <= KNEE {
        s
    } else {
        KNEE + (1.0 - KNEE) * (1.0 - (-(s - KNEE) / (1.0 - KNEE)).exp())
    }
}

/// scRGB (1.0 = 80 nits) → 8-bit sRGB, paper white mapped to SDR white.
pub fn scrgb_to_srgb8(c: Rgb, paper_white_nits: f32) -> [u8; 3] {
    let k = crate::SCRGB_WHITE_NITS / paper_white_nits;
    let n = [c[0].max(0.0) * k, c[1].max(0.0) * k, c[2].max(0.0) * k];
    let m = max3(n);
    let n = if m > 0.0 {
        scale(n, shoulder(m) / m)
    } else {
        n
    };
    n.map(|x| (transfer::linear_to_srgb(x.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shoulder_props() {
        assert_eq!(shoulder(0.5), 0.5);
        assert!(shoulder(100.0) <= 1.0);
        let e = 1e-3;
        assert!(((shoulder(KNEE + e) - shoulder(KNEE)) / e - 1.0).abs() < 0.01);
        assert_eq!(scrgb_to_srgb8([0.0; 3], 200.0), [0, 0, 0]);
        assert_eq!(scrgb_to_srgb8([100.0; 3], 200.0), [255, 255, 255]);
    }
}
