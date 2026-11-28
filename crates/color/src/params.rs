//! The exact constant-buffer layout the shaders read (`cbuffer Params` in
//! `shaders/common.hlsl`). 16-byte rows; keep both files in sync.

pub const INPUT_SCRGB: u32 = 0;
pub const INPUT_UNORM: u32 = 1;

pub const OUTPUT_SCRGB: u32 = 0;
pub const OUTPUT_UNORM_G22: u32 = 1;
pub const OUTPUT_LINEAR: u32 = 2;

pub const TONE_HDR: u32 = 0;
pub const TONE_SDR_ENHANCE: u32 = 1;
pub const TONE_PASSTHROUGH: u32 = 2;

pub const FLAG_GAMMA_FIX: u32 = 1;
pub const FLAG_DITHER: u32 = 2;
pub const FLAG_TEXT: u32 = 4;
pub const FLAG_BROADCAST: u32 = 8;
pub const FLAG_HEATMAP: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuParams {
    // row 0
    /// Windows SDR white level / 80 (scRGB value of SDR white in the capture).
    pub sdr_white_scale: f32,
    pub paper_white: f32,
    pub peak: f32,
    pub threshold: f32,
    // row 1
    pub strength: f32,
    pub saturation: f32,
    pub black_level: f32,
    pub gamma: f32,
    // row 2
    pub wide_gamut: f32,
    pub sdr_strength: f32,
    /// A/B split position in [0, 1]; negative disables.
    pub split_pos: f32,
    pub _pad0: f32,
    // row 3
    pub input_mode: u32,
    pub output_mode: u32,
    pub tone_mode: u32,
    pub flags: u32,
    // row 4
    pub width: u32,
    pub height: u32,
    pub frame_seed: u32,
    /// cols | rows << 16
    pub text_dims: u32,
    // rows 5..8
    pub text: [u32; 16],
}

const _: () = assert!(std::mem::size_of::<GpuParams>() == 144);

impl Default for GpuParams {
    fn default() -> Self {
        Self {
            sdr_white_scale: 200.0 / 80.0,
            paper_white: 200.0,
            peak: 1000.0,
            threshold: 0.7,
            strength: 0.75,
            saturation: 1.0,
            black_level: 0.0,
            gamma: 1.0,
            wide_gamut: 0.0,
            sdr_strength: 0.5,
            split_pos: -1.0,
            _pad0: 0.0,
            input_mode: INPUT_SCRGB,
            output_mode: OUTPUT_SCRGB,
            tone_mode: TONE_HDR,
            flags: FLAG_GAMMA_FIX | FLAG_DITHER,
            width: 0,
            height: 0,
            frame_seed: 0,
            text_dims: 0,
            text: [0; 16],
        }
    }
}

impl GpuParams {
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }
    pub fn set(&mut self, flag: u32, on: bool) {
        if on {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }
    pub fn itm(&self) -> crate::itm::ItmParams {
        crate::itm::ItmParams {
            paper_white: self.paper_white,
            peak: self.peak,
            threshold: self.threshold,
            strength: self.strength,
        }
    }
    pub fn set_text(&mut self, lines: &[&str]) {
        let (packed, cols, rows) = crate::font::pack(lines);
        self.text = packed;
        self.text_dims = cols | (rows << 16);
        self.set(FLAG_TEXT, !lines.is_empty());
    }
    /// Serialise to the constant-buffer byte layout.
    pub fn to_bytes(&self) -> [u8; 144] {
        let mut out = [0u8; 144];
        let words: [u32; 36] = {
            let mut w = [0u32; 36];
            let f = [
                self.sdr_white_scale,
                self.paper_white,
                self.peak,
                self.threshold,
                self.strength,
                self.saturation,
                self.black_level,
                self.gamma,
                self.wide_gamut,
                self.sdr_strength,
                self.split_pos,
                self._pad0,
            ];
            for (i, v) in f.iter().enumerate() {
                w[i] = v.to_bits();
            }
            let u = [
                self.input_mode,
                self.output_mode,
                self.tone_mode,
                self.flags,
                self.width,
                self.height,
                self.frame_seed,
                self.text_dims,
            ];
            w[12..20].copy_from_slice(&u);
            w[20..36].copy_from_slice(&self.text);
            w
        };
        for (i, w) in words.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        out
    }
}
