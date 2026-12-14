//! A tiny software renderer: filled rectangles, 1-px borders and text, into
//! an ARGB8888 shm buffer. Square corners everywhere, so nothing fancier is
//! needed.

use std::collections::HashMap;

use crate::palette::Color;

/// Premultiplied-free 8-bit color, packed for wl_shm ARGB8888 (little endian).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl From<Color> for Rgb {
    fn from(c: Color) -> Self {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Rgb(q(c.r), q(c.g), q(c.b))
    }
}

pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub width: i32,
    pub height: i32,
}

impl Canvas<'_> {
    fn put(&mut self, x: i32, y: i32, c: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha == 0 {
            return;
        }
        let i = ((y * self.width + x) * 4) as usize;
        let px = &mut self.buf[i..i + 4];
        if alpha == 255 {
            px.copy_from_slice(&[c.2, c.1, c.0, 255]);
        } else {
            let a = alpha as u32;
            let mix = |dst: u8, src: u8| ((src as u32 * a + dst as u32 * (255 - a)) / 255) as u8;
            px[0] = mix(px[0], c.2);
            px[1] = mix(px[1], c.1);
            px[2] = mix(px[2], c.0);
            px[3] = 255;
        }
    }

    pub fn clear(&mut self, c: Rgb) {
        for px in self.buf.chunks_exact_mut(4) {
            px.copy_from_slice(&[c.2, c.1, c.0, 255]);
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.width), (y + h).min(self.height));
        for yy in y0..y1 {
            for xx in x0..x1 {
                self.put(xx, yy, c, 255);
            }
        }
    }

    /// Filled box with a `t`-pixel border drawn inside its bounds.
    pub fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, fill: Rgb, border: Rgb) {
        self.fill(x, y, w, h, border);
        self.fill(x + t, y + t, w - 2 * t, h - 2 * t, fill);
    }
}

/// Rasterised glyphs, keyed by character and pixel size.
pub struct Text {
    font: fontdue::Font,
    cache: HashMap<(char, u32), (fontdue::Metrics, Vec<u8>)>,
}

impl Text {
    pub fn new(bytes: &[u8]) -> anyhow::Result<Self> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map_err(|e| anyhow::anyhow!("font: {e}"))?;
        Ok(Self { font, cache: HashMap::new() })
    }

    fn glyph(&mut self, c: char, px: u32) -> &(fontdue::Metrics, Vec<u8>) {
        self.cache
            .entry((c, px))
            .or_insert_with(|| self.font.rasterize(c, px as f32))
    }

    pub fn width(&mut self, s: &str, px: u32) -> i32 {
        s.chars().map(|c| self.glyph(c, px).0.advance_width.round() as i32).sum()
    }

    /// Draws `s` centred in the given box. Terminus is a pixel font, so the
    /// origin is snapped to whole pixels to keep strokes crisp.
    pub fn draw_centered(&mut self, cv: &mut Canvas, s: &str, bx: i32, by: i32, bw: i32, bh: i32, px: u32, c: Rgb) {
        let lm = self.font.horizontal_line_metrics(px as f32);
        let (ascent, descent) = lm.map_or((px as f32 * 0.8, -(px as f32) * 0.2), |m| (m.ascent, m.descent));
        let text_h = (ascent - descent).round() as i32;
        let mut x = bx + (bw - self.width(s, px)) / 2;
        let baseline = by + (bh - text_h) / 2 + ascent.round() as i32;
        for ch in s.chars() {
            let (m, bitmap) = self.glyph(ch, px).clone();
            let gx = x + m.xmin;
            let gy = baseline - m.height as i32 - m.ymin;
            for row in 0..m.height {
                for col in 0..m.width {
                    let a = bitmap[row * m.width + col];
                    cv.put(gx + col as i32, gy + row as i32, c, a);
                }
            }
            x += m.advance_width.round() as i32;
        }
    }
}
