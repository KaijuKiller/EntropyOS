//! Loading a wallpaper and laying it out on an output.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use entropy_shell::{Rgb, config::Fit};
use image::{RgbaImage, imageops};
use resvg::{tiny_skia, usvg};

/// Larger images are scaled down on load, to keep memory in check.
const MAX_SIDE: u32 = 8192;

/// A decoded wallpaper. SVGs stay vectors and are drawn at each output's size.
pub enum Source {
    Raster(RgbaImage),
    Svg(Box<usvg::Tree>),
}

pub struct Wallpaper {
    pub path: PathBuf,
    pub modified: Option<std::time::SystemTime>,
    /// The animation a live wallpaper asks for (`data-entropy-motion` on
    /// its root `<svg>`).
    pub motion: Option<crate::live::Motion>,
    source: Source,
}

impl Wallpaper {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let is_svg = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let mut motion = None;
        let source = if is_svg {
            let data =
                std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            motion = crate::live::Motion::declared(&data);
            let tree = usvg::Tree::from_data(
                &data,
                &usvg::Options::default(),
                &usvg::Resolvers::default(),
            )
            .with_context(|| format!("{} is not a readable SVG", path.display()))?;
            Source::Svg(Box::new(tree))
        } else {
            let img = image::ImageReader::open(path)
                .with_context(|| format!("opening {}", path.display()))?
                .with_guessed_format()?
                .decode()
                .with_context(|| format!("decoding {}", path.display()))?;
            let img = if img.width().max(img.height()) > MAX_SIDE {
                img.thumbnail(MAX_SIDE, MAX_SIDE)
            } else {
                img
            };
            Source::Raster(img.into_rgba8())
        };
        Ok(Self {
            path: path.to_path_buf(),
            modified,
            motion,
            source,
        })
    }

    pub fn natural_size(&self) -> (u32, u32) {
        match &self.source {
            Source::Raster(img) => img.dimensions(),
            Source::Svg(tree) => {
                let s = tree.size();
                (
                    s.width().ceil().max(1.0) as u32,
                    s.height().ceil().max(1.0) as u32,
                )
            }
        }
    }

    /// An SVG drawn `sw`×`sh` and centred on a `w`×`h` canvas, overflow and
    /// all. None for raster images.
    fn on_canvas(&self, sw: u32, sh: u32, w: u32, h: u32) -> Option<RgbaImage> {
        let Source::Svg(tree) = &self.source else {
            return None;
        };
        if (sw, sh) == (w, h) {
            return None;
        }
        let mut pixmap = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        let s = tree.size();
        let t = tiny_skia::Transform::from_scale(sw as f32 / s.width(), sh as f32 / s.height())
            .post_translate((w as f32 - sw as f32) / 2.0, (h as f32 - sh as f32) / 2.0);
        resvg::render(tree, t, &mut pixmap.as_mut());
        Some(demultiplied(&pixmap))
    }

    /// The image at exactly `w`×`h`.
    fn sized(&self, w: u32, h: u32) -> RgbaImage {
        let (w, h) = (w.max(1), h.max(1));
        match &self.source {
            Source::Raster(img) if img.dimensions() == (w, h) => img.clone(),
            Source::Raster(img) => imageops::resize(img, w, h, imageops::FilterType::Triangle),
            Source::Svg(tree) => {
                let Some(mut pixmap) = tiny_skia::Pixmap::new(w, h) else {
                    return RgbaImage::new(w, h);
                };
                let s = tree.size();
                let t =
                    tiny_skia::Transform::from_scale(w as f32 / s.width(), h as f32 / s.height());
                resvg::render(tree, t, &mut pixmap.as_mut());
                demultiplied(&pixmap)
            }
        }
    }

    /// The output's pixels (`w`×`h`, little-endian XRGB, as wl_shm wants):
    /// the image laid out by `fit` over `bg`.
    pub fn compose(&self, w: u32, h: u32, fit: Fit, bg: Rgb) -> Vec<u8> {
        self.compose_on(w, h, w, h, fit, bg)
    }

    /// Like [`compose`](Self::compose) for a `w`×`h` screen, but on a larger
    /// `cw`×`ch` canvas centred on it. An SVG draws into the margin too
    /// (whatever lies outside its frame), so a live wallpaper can turn
    /// without bare corners coming round.
    pub fn compose_on(&self, cw: u32, ch: u32, w: u32, h: u32, fit: Fit, bg: Rgb) -> Vec<u8> {
        let (iw, ih) = self.natural_size();
        let (w, h, dx, dy) = (
            cw,
            ch,
            (cw as f64 - w as f64) / 2.0,
            (ch as f64 - h as f64) / 2.0,
        );
        let (sw0, sh0) = (w as f64 - 2.0 * dx, h as f64 - 2.0 * dy);
        let mut out = vec![0u8; (w * h * 4) as usize];
        for px in out.chunks_exact_mut(4) {
            px.copy_from_slice(&[bg.2, bg.1, bg.0, 0xff]);
        }
        let scale_to = |s: f64| {
            (
                ((iw as f64) * s).round().max(1.0) as u32,
                ((ih as f64) * s).round().max(1.0) as u32,
            )
        };
        let (img, tile) = match fit {
            Fit::Fill => {
                let (sw, sh) = scale_to((sw0 / iw as f64).max(sh0 / ih as f64));
                (
                    self.on_canvas(sw, sh, w, h)
                        .unwrap_or_else(|| self.sized(sw, sh)),
                    false,
                )
            }
            Fit::Fit => {
                let (sw, sh) = scale_to((sw0 / iw as f64).min(sh0 / ih as f64));
                (self.sized(sw, sh), false)
            }
            Fit::Center => (self.sized(iw, ih), false),
            Fit::Stretch => (self.sized(sw0 as u32, sh0 as u32), false),
            Fit::Tile => (self.sized(iw, ih), true),
        };
        let (iw, ih) = img.dimensions();
        // Where the image's top-left lands (centred unless tiling).
        let (ox, oy) = if tile {
            (0, 0)
        } else {
            ((w as i64 - iw as i64) / 2, (h as i64 - ih as i64) / 2)
        };
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = if tile {
                    ((x % iw) as i64, (y % ih) as i64)
                } else {
                    (x as i64 - ox, y as i64 - oy)
                };
                if sx < 0 || sy < 0 || sx >= iw as i64 || sy >= ih as i64 {
                    continue;
                }
                let [r, g, b, a] = img.get_pixel(sx as u32, sy as u32).0;
                let i = ((y * w + x) * 4) as usize;
                let mix = |src: u8, dst: u8| {
                    ((src as u32 * a as u32 + dst as u32 * (255 - a as u32)) / 255) as u8
                };
                out[i] = mix(b, out[i]);
                out[i + 1] = mix(g, out[i + 1]);
                out[i + 2] = mix(r, out[i + 2]);
            }
        }
        out
    }
}

/// tiny-skia is premultiplied; undo it for blending in `compose_on`.
fn demultiplied(pixmap: &tiny_skia::Pixmap) -> RgbaImage {
    let mut out = RgbaImage::new(pixmap.width(), pixmap.height());
    for (px, c) in out.pixels_mut().zip(pixmap.pixels()) {
        let c = c.demultiply();
        *px = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker() -> Wallpaper {
        // 2×1: red, then half-transparent blue.
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 255, 128]));
        Wallpaper {
            path: PathBuf::new(),
            modified: None,
            motion: None,
            source: Source::Raster(img),
        }
    }

    fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn center_leaves_background_around() {
        let bg = Rgb(10, 20, 30);
        let out = checker().compose(4, 3, Fit::Center, bg);
        assert_eq!(px(&out, 4, 0, 0), [30, 20, 10, 255]); // background, as BGRX
        assert_eq!(px(&out, 4, 1, 1), [0, 0, 255, 255]); // red
        let blue = px(&out, 4, 2, 1);
        assert!(
            blue[0] > 120 && blue[2] < 20,
            "half blue over the background: {blue:?}"
        );
    }

    #[test]
    fn tile_repeats() {
        let out = checker().compose(4, 2, Fit::Tile, Rgb(0, 0, 0));
        assert_eq!(px(&out, 4, 0, 1), px(&out, 4, 2, 0));
    }

    #[test]
    fn fill_covers_and_fit_letterboxes() {
        let bg = Rgb(1, 2, 3);
        let fill = checker().compose(4, 4, Fit::Fill, bg);
        assert_ne!(px(&fill, 4, 0, 0), [3, 2, 1, 255]);
        let fit = checker().compose(4, 4, Fit::Fit, bg);
        assert_eq!(px(&fit, 4, 0, 0), [3, 2, 1, 255]);
    }
}
