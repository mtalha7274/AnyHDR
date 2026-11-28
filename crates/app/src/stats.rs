//! Frame statistics and the overlay readout text.

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub gpu_ms: f64,
    pub latency_ms: f64,
    pub fps: f64,
    pub dropped: u64,
    pub presented: u64,
    window_start: Option<std::time::Instant>,
    window_frames: u32,
}

impl Stats {
    pub fn on_present(&mut self, latency_ms: Option<f64>) {
        self.presented += 1;
        if let Some(l) = latency_ms {
            if l.is_finite() && (0.0..1000.0).contains(&l) {
                self.latency_ms = if self.latency_ms == 0.0 {
                    l
                } else {
                    self.latency_ms * 0.9 + l * 0.1
                };
            }
        }
        let now = std::time::Instant::now();
        let start = *self.window_start.get_or_insert(now);
        self.window_frames += 1;
        let dt = now.duration_since(start).as_secs_f64();
        if dt >= 0.5 {
            self.fps = self.window_frames as f64 / dt;
            self.window_start = Some(now);
            self.window_frames = 0;
        }
    }

    /// Lines for the 3×5 bitmap font (≤ 64 glyphs total, letters in `color::font::CHARS`).
    pub fn lines(&self, mode: &str, peak: f32, paper: f32) -> [String; 3] {
        [
            format!("{mode} {:.0}/{:.0}", peak, paper),
            format!("GPU {:.2}MS LAT {:.1}", self.gpu_ms, self.latency_ms),
            format!("FPS {:.0} DROP {}", self.fps, self.dropped),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits_font_grid() {
        let s = Stats {
            gpu_ms: 0.4231,
            latency_ms: 13.12,
            fps: 74.9,
            dropped: 12345,
            ..Default::default()
        };
        let l = s.lines("HDR GAME", 1000.0, 240.0);
        let cols = l.iter().map(|x| x.len()).max().unwrap();
        assert!(cols * 3 <= anyhdr_color::font::MAX_CHARS, "{l:?}");
        for line in &l {
            for c in line.chars() {
                assert!(
                    anyhdr_color::font::CHARS.contains(c.to_ascii_uppercase()),
                    "{c}"
                );
            }
        }
    }
}
