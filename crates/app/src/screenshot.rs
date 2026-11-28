//! Screenshot encoding: OpenEXR (linear, float) + PNG preview.

use anyhdr_color::{tonemap, transfer};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Data is scRGB (1.0 = 80 nits). PNG is tone-mapped with paper white → SDR white.
    HdrScRgb,
    /// Data is display-linear [0, 1] (1.0 = display white). PNG = gamma-2.2 encode.
    SdrLinear,
}

pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub data: Vec<[f32; 4]>,
    pub kind: Kind,
    pub paper_white: f32,
}

pub fn write_exr(path: &Path, s: &Shot) -> Result<(), String> {
    let w = s.width as usize;
    exr::prelude::write_rgb_file(path, w, s.height as usize, |x, y| {
        let p = s.data[y * w + x];
        (p[0], p[1], p[2])
    })
    .map_err(|e| e.to_string())
}

pub fn png_rgb8(s: &Shot) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.data.len() * 3);
    for p in &s.data {
        let rgb = match s.kind {
            Kind::HdrScRgb => tonemap::scrgb_to_srgb8([p[0], p[1], p[2]], s.paper_white),
            Kind::SdrLinear => [p[0], p[1], p[2]]
                .map(|v| (transfer::linear_to_gamma22(v.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8),
        };
        out.extend_from_slice(&rgb);
    }
    out
}

pub fn write_png(path: &Path, s: &Shot) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), s.width, s.height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&png_rgb8(s)).map_err(|e| e.to_string())
}

/// Write `<dir>/<stem>.exr` and `<dir>/<stem>.png`; returns both paths.
pub fn save(dir: &Path, stem: &str, s: &Shot) -> Result<(PathBuf, PathBuf), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let exr = dir.join(format!("{stem}.exr"));
    let png = dir.join(format!("{stem}.png"));
    write_exr(&exr, s)?;
    write_png(&png, s)?;
    Ok((exr, png))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_both_files() {
        let dir = tempdir_lite::tempdir().unwrap();
        let shot = Shot {
            width: 4,
            height: 2,
            data: (0..8)
                .map(|i| [i as f32, i as f32 * 0.5, 0.1, 1.0])
                .collect(),
            kind: Kind::HdrScRgb,
            paper_white: 200.0,
        };
        let (e, p) = save(dir.path(), "t", &shot).unwrap();
        assert!(std::fs::metadata(e).unwrap().len() > 0);
        assert!(std::fs::metadata(&p).unwrap().len() > 0);
        let img = exr::prelude::read_first_rgba_layer_from_file(
            dir.path().join("t.exr"),
            |r, _| vec![[0f32; 3]; r.width() * r.height()],
            |px: &mut Vec<[f32; 3]>, pos, (r, g, b, _a): (f32, f32, f32, f32)| {
                px[pos.y() * 4 + pos.x()] = [r, g, b]
            },
        )
        .unwrap();
        let px = &img.layer_data.channel_data.pixels;
        assert!((px[5][0] - 5.0).abs() < 1e-3);
        let rgb = png_rgb8(&Shot {
            kind: Kind::SdrLinear,
            ..shot
        });
        assert_eq!(&rgb[0..3], &[0, 0, 90]); // 0.1^(1/2.2)·255 ≈ 89.9
    }
}
