//! 3×5 bitmap font for the in-overlay stats readout (shared with HLSL).

/// Characters in glyph-index order. Index 0 is space.
pub const CHARS: &str = " 0123456789.:ABCDEFGHIKLMNOPRSTUVWXY%-/";

/// 15-bit masks, row-major from the top-left, MSB first (bit 14 = top-left).
pub const GLYPHS: [u32; 39] = [
    0b000_000_000_000_000, // ' '
    0b111_101_101_101_111, // 0
    0b010_110_010_010_111, // 1
    0b111_001_111_100_111, // 2
    0b111_001_111_001_111, // 3
    0b101_101_111_001_001, // 4
    0b111_100_111_001_111, // 5
    0b111_100_111_101_111, // 6
    0b111_001_001_001_001, // 7
    0b111_101_111_101_111, // 8
    0b111_101_111_001_111, // 9
    0b000_000_000_000_010, // .
    0b000_010_000_010_000, // :
    0b010_101_111_101_101, // A
    0b110_101_110_101_110, // B
    0b111_100_100_100_111, // C
    0b110_101_101_101_110, // D
    0b111_100_111_100_111, // E
    0b111_100_111_100_100, // F
    0b111_100_101_101_111, // G
    0b101_101_111_101_101, // H
    0b111_010_010_010_111, // I
    0b101_110_100_110_101, // K
    0b100_100_100_100_111, // L
    0b101_111_111_101_101, // M
    0b110_101_101_101_101, // N
    0b111_101_101_101_111, // O
    0b111_101_111_100_100, // P
    0b111_101_110_101_101, // R
    0b111_100_111_001_111, // S
    0b111_010_010_010_010, // T
    0b101_101_101_101_111, // U
    0b101_101_101_101_010, // V
    0b101_101_111_111_101, // W
    0b101_101_010_101_101, // X
    0b101_101_010_010_010, // Y
    0b101_001_010_100_101, // %
    0b000_000_111_000_000, // -
    0b001_001_010_100_100, // /
];

pub const MAX_CHARS: usize = 64;
/// Pixel scale of one font pixel.
pub const SCALE: u32 = 2;
pub const ORIGIN: u32 = 8;
/// Cell advance in font pixels.
pub const CELL_W: u32 = 4;
pub const CELL_H: u32 = 7;

pub fn glyph_index(c: char) -> u8 {
    let c = c.to_ascii_uppercase();
    CHARS.find(c).unwrap_or(0) as u8
}

/// Lay `lines` out on a fixed grid and pack 4 glyph indices per u32.
/// Returns (packed, cols, rows). Text that does not fit is truncated.
pub fn pack(lines: &[&str]) -> ([u32; 16], u32, u32) {
    let rows = lines.len().max(1);
    let cols = lines
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0)
        .max(1);
    let cols = cols.min(MAX_CHARS);
    let rows = rows.min(MAX_CHARS / cols);
    let mut bytes = [0u8; MAX_CHARS];
    for (r, line) in lines.iter().take(rows).enumerate() {
        for (c, ch) in line.chars().take(cols).enumerate() {
            bytes[r * cols + c] = glyph_index(ch);
        }
    }
    let mut packed = [0u32; 16];
    for (i, b) in bytes.iter().enumerate() {
        packed[i / 4] |= (*b as u32) << ((i % 4) * 8);
    }
    (packed, cols as u32, rows as u32)
}

/// Text layer at pixel (x, y): None = outside box, Some(false) = background,
/// Some(true) = glyph pixel.
pub fn sample(packed: &[u32; 16], cols: u32, rows: u32, x: u32, y: u32) -> Option<bool> {
    if cols == 0 || rows == 0 {
        return None;
    }
    let box_x0 = ORIGIN - SCALE * 2;
    let box_x1 = ORIGIN + cols * CELL_W * SCALE + SCALE;
    let box_y1 = ORIGIN + rows * CELL_H * SCALE;
    if x < box_x0 || y < box_x0 || x >= box_x1 || y >= box_y1 {
        return None;
    }
    if x < ORIGIN || y < ORIGIN {
        return Some(false);
    }
    let lx = (x - ORIGIN) / SCALE;
    let ly = (y - ORIGIN) / SCALE;
    let (cx, gx) = (lx / CELL_W, lx % CELL_W);
    let (cy, gy) = (ly / CELL_H, ly % CELL_H);
    if cx >= cols || cy >= rows || gx >= 3 || gy >= 5 {
        return Some(false);
    }
    let idx = (cy * cols + cx) as usize;
    let g = (packed[idx / 4] >> ((idx % 4) * 8)) & 0xff;
    let mask = GLYPHS.get(g as usize).copied().unwrap_or(0);
    Some((mask >> (14 - (gy * 3 + gx))) & 1 == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_consistent() {
        assert_eq!(CHARS.chars().count(), GLYPHS.len());
        assert_eq!(glyph_index('m'), glyph_index('M'));
        let (p, c, r) = pack(&["GPU 0.42MS", "LAT 13.1"]);
        assert_eq!((c, r), (10, 2));
        assert_eq!(p[0] & 0xff, glyph_index('G') as u32);
        // Top-left pixel of 'G' is lit.
        assert_eq!(sample(&p, c, r, ORIGIN, ORIGIN), Some(true));
        assert_eq!(sample(&p, c, r, 1000, 1000), None);
    }
}

#[cfg(test)]
mod hlsl_sync {
    /// The HLSL glyph table must equal the Rust one.
    #[test]
    fn hlsl_glyphs_match() {
        let src = include_str!("../../../shaders/main_ps.hlsl");
        let start = src.find("GLYPHS[39] = {").expect("table");
        let end = start + src[start..].find("};").unwrap();
        let vals: Vec<u32> = src[start..end]
            .split("0x")
            .skip(1)
            .map(|s| u32::from_str_radix(&s[..4], 16).unwrap())
            .collect();
        assert_eq!(vals, super::GLYPHS.to_vec());
    }
}
