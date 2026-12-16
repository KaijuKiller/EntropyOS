//! A small software renderer for the shell's layer surfaces: rectangles,
//! 1-px borders, Terminus text and app icons, into an ARGB8888 shm buffer.
//! Square corners everywhere, so nothing fancier is needed.

use std::{collections::HashMap, path::PathBuf};

use crate::palette::Rgb;

pub struct Canvas<'a> {
    pub buf: &'a mut [u8],
    pub width: i32,
    pub height: i32,
}

impl Canvas<'_> {
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, c: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha == 0 {
            return;
        }
        let i = ((y * self.width + x) * 4) as usize;
        let px = &mut self.buf[i..i + 4];
        if alpha == 255 {
            px.copy_from_slice(&[c.2, c.1, c.0, 255]);
        } else {
            // Premultiplied "over".
            let a = alpha as u32;
            let over =
                |dst: u8, src: u8| (src as u32 * a / 255 + dst as u32 * (255 - a) / 255) as u8;
            px[0] = over(px[0], c.2);
            px[1] = over(px[1], c.1);
            px[2] = over(px[2], c.0);
            px[3] = over(px[3], 255);
        }
    }

    pub fn clear(&mut self, c: Rgb) {
        for px in self.buf.chunks_exact_mut(4) {
            px.copy_from_slice(&[c.2, c.1, c.0, 255]);
        }
    }

    pub fn clear_transparent(&mut self) {
        self.buf.fill(0);
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + w).min(self.width), (y + h).min(self.height));
        for yy in y0..y1 {
            let row = (yy * self.width) as usize * 4;
            for xx in x0..x1 {
                let i = row + xx as usize * 4;
                self.buf[i..i + 4].copy_from_slice(&[c.2, c.1, c.0, 255]);
            }
        }
    }

    /// Filled box with a `t`-pixel border drawn inside its bounds.
    #[allow(clippy::too_many_arguments)]
    pub fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, fill: Rgb, border: Rgb) {
        self.fill(x, y, w, h, border);
        self.fill(x + t, y + t, w - 2 * t, h - 2 * t, fill);
    }

    /// A `t`-pixel outline only.
    pub fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, c: Rgb) {
        self.fill(x, y, w, t, c);
        self.fill(x, y + h - t, w, t, c);
        self.fill(x, y, t, h, c);
        self.fill(x + w - t, y, t, h, c);
    }

    /// Copies a premultiplied RGBA image (tiny-skia's layout) at (x, y).
    pub fn image(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: &[u8]) {
        for row in 0..h {
            for col in 0..w {
                let i = ((row * w + col) * 4) as usize;
                let a = rgba[i + 3];
                if a == 0 {
                    continue;
                }
                let (dx, dy) = (x + col, y + row);
                if dx < 0 || dy < 0 || dx >= self.width || dy >= self.height {
                    continue;
                }
                let o = ((dy * self.width + dx) * 4) as usize;
                let inv = 255 - a as u32;
                let px = &mut self.buf[o..o + 4];
                px[0] = (rgba[i + 2] as u32 + px[0] as u32 * inv / 255) as u8;
                px[1] = (rgba[i + 1] as u32 + px[1] as u32 * inv / 255) as u8;
                px[2] = (rgba[i] as u32 + px[2] as u32 * inv / 255) as u8;
                px[3] = (a as u32 + px[3] as u32 * inv / 255) as u8;
            }
        }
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
        Ok(Self {
            font,
            cache: HashMap::new(),
        })
    }

    /// Loads Terminus: `$ENTROPY_SHELL_FONT`, the path compiled in, then the usual places.
    pub fn terminus() -> anyhow::Result<Self> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("ENTROPY_SHELL_FONT") {
            candidates.push(p.into());
        }
        if let Some(p) = option_env!("ENTROPY_SHELL_FONT") {
            candidates.push(p.into());
        }
        candidates.extend(
            [
                "/run/current-system/sw/share/fonts/truetype/TerminusTTF.ttf",
                "/usr/share/fonts/TTF/TerminusTTF.ttf",
                "/usr/share/fonts/truetype/terminus/TerminusTTF.ttf",
            ]
            .map(PathBuf::from),
        );
        for p in &candidates {
            if let Ok(b) = std::fs::read(p) {
                return Self::new(&b);
            }
        }
        anyhow::bail!("Terminus TTF not found; set ENTROPY_SHELL_FONT (tried {candidates:?})")
    }

    fn glyph(&mut self, c: char, px: u32) -> &(fontdue::Metrics, Vec<u8>) {
        self.cache
            .entry((c, px))
            .or_insert_with(|| self.font.rasterize(c, px as f32))
    }

    pub fn width(&mut self, s: &str, px: u32) -> i32 {
        s.chars()
            .map(|c| self.glyph(c, px).0.advance_width.round() as i32)
            .sum()
    }

    /// `s`, cut with "…" to fit `max` pixels.
    pub fn fit(&mut self, s: &str, px: u32, max: i32) -> String {
        if self.width(s, px) <= max {
            return s.to_string();
        }
        let mut out: String = s.to_string();
        while !out.is_empty() && self.width(&format!("{out}…"), px) > max {
            out.pop();
        }
        format!("{}…", out.trim_end())
    }

    /// Draws `s` with its left edge at `x`, vertically centred in `by..by+bh`.
    /// Terminus is a pixel font, so the origin snaps to whole pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, cv: &mut Canvas, s: &str, x: i32, by: i32, bh: i32, px: u32, c: Rgb) {
        let lm = self.font.horizontal_line_metrics(px as f32);
        let (ascent, descent) = lm.map_or((px as f32 * 0.8, -(px as f32) * 0.2), |m| {
            (m.ascent, m.descent)
        });
        let text_h = (ascent - descent).round() as i32;
        let baseline = by + (bh - text_h) / 2 + ascent.round() as i32;
        let mut x = x;
        for ch in s.chars() {
            let (m, bitmap) = self.glyph(ch, px).clone();
            let gx = x + m.xmin;
            let gy = baseline - m.height as i32 - m.ymin;
            for row in 0..m.height {
                for col in 0..m.width {
                    cv.put(
                        gx + col as i32,
                        gy + row as i32,
                        c,
                        bitmap[row * m.width + col],
                    );
                }
            }
            x += m.advance_width.round() as i32;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_centered(
        &mut self,
        cv: &mut Canvas,
        s: &str,
        bx: i32,
        by: i32,
        bw: i32,
        bh: i32,
        px: u32,
        c: Rgb,
    ) {
        let x = bx + (bw - self.width(s, px)) / 2;
        self.draw(cv, s, x, by, bh, px, c);
    }

    pub fn draw_right(
        &mut self,
        cv: &mut Canvas,
        s: &str,
        right: i32,
        by: i32,
        bh: i32,
        px: u32,
        c: Rgb,
    ) {
        let x = right - self.width(s, px);
        self.draw(cv, s, x, by, bh, px, c);
    }
}

/// App icons, rendered once per name and size.
#[derive(Default)]
pub struct Icons {
    cache: HashMap<(String, u32), Option<Vec<u8>>>,
}

const ICON_THEMES: &[&str] = &["Entropy", "Papirus-Dark", "Papirus", "Adwaita", "hicolor"];

impl Icons {
    /// Premultiplied RGBA, `size`×`size`, or `None` if no icon was found.
    pub fn get(&mut self, name: &str, size: u32) -> Option<&[u8]> {
        self.cache
            .entry((name.to_string(), size))
            .or_insert_with(|| lookup(name).and_then(|p| render_icon(&p, size)))
            .as_deref()
    }
}

fn lookup(name: &str) -> Option<PathBuf> {
    let p = PathBuf::from(name);
    if p.is_absolute() {
        return p.is_file().then_some(p);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut bases = vec![home.join(".local/share/icons"), home.join(".icons")];
    let sys =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let sys: Vec<PathBuf> = sys
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    bases.extend(sys.iter().map(|d| d.join("icons")));
    for theme in ICON_THEMES {
        for base in &bases {
            let t = base.join(theme);
            if !t.is_dir() {
                continue;
            }
            for (dir, ext) in [
                ("scalable/apps", "svg"),
                ("64x64/apps", "svg"),
                ("48x48/apps", "svg"),
                ("256x256/apps", "png"),
                ("128x128/apps", "png"),
                ("64x64/apps", "png"),
                ("48x48/apps", "png"),
            ] {
                let f = t.join(dir).join(format!("{name}.{ext}"));
                if f.is_file() {
                    return Some(f);
                }
            }
        }
    }
    for d in &sys {
        for ext in ["svg", "png"] {
            let f = d.join("pixmaps").join(format!("{name}.{ext}"));
            if f.is_file() {
                return Some(f);
            }
        }
    }
    None
}

/// A mark from [`crate::config::MARKS`], `size`×`size` premultiplied RGBA,
/// with its red (#e11622) drawn in `colour` so it follows the theme.
pub fn render_mark(id: &str, size: u32, colour: Rgb) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let path = crate::config::mark_path(id)?;
    let data = std::fs::read_to_string(path).ok()?;
    let hex = format!("#{:02x}{:02x}{:02x}", colour.0, colour.1, colour.2);
    let data = data.replace("#e11622", &hex);
    let tree = usvg::Tree::from_data(
        data.as_bytes(),
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let ts = tree.size();
    let s = size as f32 / ts.width().max(ts.height());
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(s, s),
        &mut pixmap.as_mut(),
    );
    Some(pixmap.take())
}

fn render_icon(path: &std::path::Path, size: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    if path.extension().is_some_and(|e| e == "png") {
        let img = tiny_skia::Pixmap::load_png(path).ok()?;
        let s = size as f32 / img.width().max(img.height()) as f32;
        pixmap.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bicubic,
                ..Default::default()
            },
            tiny_skia::Transform::from_scale(s, s),
            None,
        );
    } else {
        let data = std::fs::read(path).ok()?;
        let tree = usvg::Tree::from_data(
            &data,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )
        .ok()?;
        let ts = tree.size();
        let s = size as f32 / ts.width().max(ts.height());
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(s, s),
            &mut pixmap.as_mut(),
        );
    }
    Some(pixmap.take())
}
