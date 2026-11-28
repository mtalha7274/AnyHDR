//! Oklab (Björn Ottosson, 2020; published formulas) — used by tests to measure hue drift.
#![allow(clippy::excessive_precision)]

use crate::Rgb;

pub fn from_linear_srgb(c: Rgb) -> Rgb {
    let l = 0.412_221_46 * c[0] + 0.536_332_55 * c[1] + 0.051_445_995 * c[2];
    let m = 0.211_903_5 * c[0] + 0.680_699_5 * c[1] + 0.107_396_96 * c[2];
    let s = 0.088_302_46 * c[0] + 0.281_718_85 * c[1] + 0.629_978_7 * c[2];
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn chroma(c: Rgb) -> f32 {
    let lab = from_linear_srgb(c);
    (lab[1] * lab[1] + lab[2] * lab[2]).sqrt()
}

pub fn hue_deg(c: Rgb) -> f32 {
    let lab = from_linear_srgb(c);
    lab[2].atan2(lab[1]).to_degrees()
}

pub fn hue_difference_deg(a: Rgb, b: Rgb) -> f32 {
    let d = (hue_deg(a) - hue_deg(b)).abs() % 360.0;
    d.min(360.0 - d)
}
