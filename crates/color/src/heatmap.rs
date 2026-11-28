//! False-colour nits heatmap (log scale). Colours are SDR-safe [0, 1] values.

use crate::Rgb;

/// (nits, colour) stops; interpolated in log10(nits).
pub const STOPS: [(f32, Rgb); 11] = [
    (0.5, [0.0, 0.0, 0.0]),
    (1.0, [0.1, 0.0, 0.3]),
    (10.0, [0.0, 0.0, 1.0]),
    (50.0, [0.0, 0.8, 1.0]),
    (100.0, [0.0, 1.0, 0.0]),
    (200.0, [0.6, 1.0, 0.0]),
    (400.0, [1.0, 1.0, 0.0]),
    (700.0, [1.0, 0.5, 0.0]),
    (1000.0, [1.0, 0.0, 0.0]),
    (2000.0, [1.0, 0.0, 1.0]),
    (4000.0, [1.0, 1.0, 1.0]),
];

pub fn colour(nits: f32) -> Rgb {
    if nits <= STOPS[0].0 {
        return STOPS[0].1;
    }
    let t = nits.log10();
    for i in 0..STOPS.len() - 1 {
        let (n0, c0) = STOPS[i];
        let (n1, c1) = STOPS[i + 1];
        if nits <= n1 {
            let (l0, l1) = (n0.log10(), n1.log10());
            let f = (t - l0) / (l1 - l0);
            return crate::lerp3(c0, c1, f);
        }
    }
    STOPS[STOPS.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stops_hit_exactly() {
        for (n, c) in STOPS {
            let o = colour(n);
            for k in 0..3 {
                assert!((o[k] - c[k]).abs() < 1e-5, "{n}");
            }
        }
        assert_eq!(colour(0.0), [0.0; 3]);
        assert_eq!(colour(1e6), [1.0; 3]);
    }
}
