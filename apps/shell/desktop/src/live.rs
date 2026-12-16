//! Live wallpapers: the built-in Spiral, Descent and Signal, set moving.
//!
//! A wallpaper asks for its motion with `data-entropy-motion` on its root
//! `<svg>`. The image is rendered once per output; each frame is then made by
//! resampling it (Spiral turns, Descent zooms and turns) or by drawing a few
//! shapes over it (Signal's scanline and pulse), so no SVG is redrawn per
//! frame. Times and sizes follow the mock-ups on the design canvas, in the
//! wallpapers' own 1280×800 units.

use entropy_shell::{Rgb, config::Fit};

use crate::wallpaper::Wallpaper;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Turns once every two minutes, so the arms fall into the core; the
    /// core breathes.
    Spiral,
    /// Zooms into the tunnel, one ring every five seconds, seamlessly.
    Descent,
    /// A scanline sweeps down; rings pulse out of the centre dot.
    Signal,
}

impl Motion {
    /// The motion an SVG file declares, if any.
    pub fn declared(svg: &[u8]) -> Option<Self> {
        // Only the root element's opening tag is looked at.
        let head = &svg[..svg.len().min(4096)];
        let head = String::from_utf8_lossy(head);
        let tag = &head[head.find("<svg")?..];
        let tag = &tag[..tag.find('>')?];
        let at = tag.find("data-entropy-motion=\"")? + "data-entropy-motion=\"".len();
        match tag[at..].split('"').next()? {
            "spiral" => Some(Self::Spiral),
            "descent" => Some(Self::Descent),
            "signal" => Some(Self::Signal),
            _ => None,
        }
    }

    /// Frames per second: enough for the motion to look smooth, no more.
    /// Spiral and Descent move slowly (a few pixels a frame at the edges of
    /// a 1080p screen) but resample the whole screen each frame, about
    /// 11 ms of one core at 1080p; Signal only paints over a copy.
    pub fn fps(self) -> u32 {
        match self {
            Self::Spiral | Self::Descent => 20,
            Self::Signal => 30,
        }
    }
}

/// One output's live wallpaper.
pub struct Live {
    motion: Motion,
    w: u32,
    h: u32,
    /// The rendered wallpaper as XRGB words: the screen itself for Signal, a
    /// square covering the screen's diagonal for the others.
    src: Vec<u32>,
    side: u32,
    /// Wallpaper units to pixels, and where the wallpaper's centre lands.
    scale: f64,
    centre: (f64, f64),
    /// Spiral's vignette: how much of `shade_rgb` covers each pixel (0-255).
    shade: Vec<u8>,
    bg: Rgb,
}

const SHADE: Rgb = Rgb(8, 4, 4);

impl Live {
    pub fn new(wp: &Wallpaper, motion: Motion, w: u32, h: u32, bg: Rgb) -> Self {
        let (iw, ih) = wp.natural_size();
        let scale = (w as f64 / iw as f64).max(h as f64 / ih as f64);
        let centre = (w as f64 / 2.0, h as f64 / 2.0);
        let (side, bytes) = match motion {
            Motion::Signal => (0, wp.compose(w, h, Fit::Fill, bg)),
            _ => {
                let d = ((w as f64).hypot(h as f64).ceil() as u32 + 2) | 1;
                (d, wp.compose_on(d, d, w, h, Fit::Fill, bg))
            }
        };
        let src = bytes
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
            .collect();
        let shade = if motion == Motion::Spiral {
            vignette(w, h)
        } else {
            Vec::new()
        };
        Self {
            motion,
            w,
            h,
            src,
            side,
            scale,
            centre,
            shade,
            bg,
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    pub fn motion_fps(&self) -> u32 {
        self.motion.fps()
    }

    /// Draws the frame `t` seconds in, into `out` (`w`×`h` XRGB bytes).
    pub fn draw(&self, t: f64, out: &mut [u8]) {
        match self.motion {
            Motion::Spiral => {
                let turn = (t % 120.0) / 120.0 * std::f64::consts::TAU;
                self.affine(turn, 1.0, out);
                self.apply_vignette(out);
                // The core: a soft glow 40 units across that swells to 1.25×
                // and back every 4 s.
                let b = ease_in_out(tri(t / 4.0));
                self.glow(40.0 * (1.0 + 0.25 * b), 0.55 * (0.55 + 0.45 * b), out);
            }
            Motion::Descent => {
                let f = (t % 5.0) / 5.0;
                self.affine((-4.0 * f).to_radians(), 1.0 + 0.13636 * f, out);
            }
            Motion::Signal => {
                for (o, s) in out.chunks_exact_mut(4).zip(&self.src) {
                    o.copy_from_slice(&s.to_le_bytes());
                }
                self.signal(t, out);
            }
        }
    }

    /// The source turned by `angle` (clockwise on screen) and scaled by `k`
    /// about the centre, bilinear.
    fn affine(&self, angle: f64, k: f64, out: &mut [u8]) {
        const ONE: f64 = 65536.0;
        let (sin, cos) = angle.sin_cos();
        // Screen to source is the inverse: turn back, then shrink.
        let (ax, ay) = (cos / k, -sin / k); // one pixel right
        let (bx, by) = (sin / k, cos / k); // one pixel down
        let half = self.side as f64 / 2.0;
        let (cx, cy) = self.centre;
        let side = self.side as i64;
        let bg = u32::from_le_bytes([self.bg.2, self.bg.1, self.bg.0, 0xff]);
        let (step_x, step_y) = ((ax * ONE) as i64, (ay * ONE) as i64);
        for y in 0..self.h {
            let (px, py) = (0.5 - cx, y as f64 + 0.5 - cy);
            // Source position of this row's first pixel centre, less half a
            // texel so that bilinear weights fall out of the fraction.
            let mut qx = ((half + px * ax + py * bx - 0.5) * ONE) as i64;
            let mut qy = ((half + px * ay + py * by - 0.5) * ONE) as i64;
            let row = &mut out[(y * self.w * 4) as usize..((y + 1) * self.w * 4) as usize];
            for o in row.chunks_exact_mut(4) {
                let (xi, yi) = (qx >> 16, qy >> 16);
                let v = if (xi as u64) < (side - 1) as u64 && (yi as u64) < (side - 1) as u64 {
                    let i = (yi * side + xi) as usize;
                    let s = self.side as usize;
                    let (fx, fy) = (((qx >> 8) & 0xff) as u32, ((qy >> 8) & 0xff) as u32);
                    let top = lerp(self.src[i], self.src[i + 1], fx);
                    let bot = lerp(self.src[i + s], self.src[i + s + 1], fx);
                    lerp(top, bot, fy)
                } else {
                    bg
                };
                o.copy_from_slice(&v.to_le_bytes());
                qx += step_x;
                qy += step_y;
            }
        }
    }

    fn apply_vignette(&self, out: &mut [u8]) {
        for (o, &a) in out.chunks_exact_mut(4).zip(&self.shade) {
            if a > 0 {
                blend(o, SHADE, a as u32);
            }
        }
    }

    /// A round glow at the centre, `r` units in radius, fading out from
    /// `alpha` at its middle (the core of Spiral).
    fn glow(&self, r: f64, alpha: f64, out: &mut [u8]) {
        let r = r * self.scale;
        let (cx, cy) = self.centre;
        let colour = Rgb(255, 78, 78);
        self.each_in(cx - r, cy - r, cx + r, cy + r, out, |x, y, o| {
            let d = ((x - cx).hypot(y - cy) / r).min(1.0);
            let a = alpha * (1.0 - d);
            if a > 0.0 {
                blend(o, colour, (a * 255.0) as u32);
            }
        });
    }

    fn signal(&self, t: f64, out: &mut [u8]) {
        let s = self.scale;
        let (cx, cy) = self.centre;
        // The wallpaper's top edge on screen (it may be cropped).
        let top = cy - 400.0 * s;
        // Scanline: a band 160 units tall sliding from above the top to the
        // bottom every 7 s, brightest at its lower edge.
        let band = 160.0 * s;
        let y0 = top - band + (t % 7.0) / 7.0 * (800.0 + 160.0) * s;
        self.each_in(0.0, y0, self.w as f64, y0 + band, out, |_, y, o| {
            let f = (y - y0) / band;
            let (c, a) = if f < 0.8 {
                (Rgb(225, 22, 34), 0.07 * f / 0.8)
            } else if f < 0.98 {
                let g = (f - 0.8) / 0.18;
                (Rgb(240, 50, 56), 0.07 + 0.15 * g)
            } else {
                (Rgb(255, 78, 78), 0.22 * (1.0 - (f - 0.98) / 0.02))
            };
            blend(o, c, (a * 255.0) as u32);
        });
        // The centre dot, 20 units above the middle (the mark's centre).
        let (dx, dy) = (cx, cy - 20.0 * s);
        // Two square rings, 2.4 s apart by half: 18 units growing to 7×,
        // fading from 0.9.
        for lag in [0.0, 1.2] {
            let p = ((t - lag).rem_euclid(2.4)) / 2.4;
            if t < lag {
                continue;
            }
            let k = 1.0 + 6.0 * ease_out(p);
            let (half, edge) = (9.0 * s * k, 2.0 * s * k);
            let a = 0.9 * (1.0 - ease_out(p));
            self.each_in(
                dx - half,
                dy - half,
                dx + half,
                dy + half,
                out,
                |x, y, o| {
                    let inner = (x - dx).abs().max((y - dy).abs()) <= half - edge;
                    if !inner {
                        blend(o, Rgb(255, 78, 78), (a * 255.0) as u32);
                    }
                },
            );
        }
        // The dot itself dims to 0.45 and back.
        let a = 1.0 - 0.55 * ease_in_out(tri(t / 2.4));
        let r = 9.0 * s;
        let lit = mix(self.bg, Rgb(225, 22, 34), a);
        self.each_in(dx - r, dy - r, dx + r, dy + r, out, |x, y, o| {
            let d = (x - dx).hypot(y - dy);
            if d <= r + 0.5 {
                // A half-pixel soft edge.
                let cover = ((r + 0.5 - d).min(1.0) * 255.0) as u32;
                blend(o, lit, cover);
            }
        });
    }

    /// Calls `f(x, y, pixel)` for each pixel centre in the given box, clipped
    /// to the screen.
    fn each_in(
        &self,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        out: &mut [u8],
        mut f: impl FnMut(f64, f64, &mut [u8]),
    ) {
        let clamp = |v: f64, hi: u32| v.floor().clamp(0.0, hi as f64) as u32;
        let (xa, xb) = (clamp(x0, self.w), clamp(x1 + 1.0, self.w));
        let (ya, yb) = (clamp(y0, self.h), clamp(y1 + 1.0, self.h));
        for y in ya..yb {
            for x in xa..xb {
                let i = ((y * self.w + x) * 4) as usize;
                f(x as f64 + 0.5, y as f64 + 0.5, &mut out[i..i + 4]);
            }
        }
    }
}

/// The Spiral mock-up's vignette: clear inside 55% of an ellipse 62%×70% of
/// the screen, darkening to 85% at its edge and beyond.
fn vignette(w: u32, h: u32) -> Vec<u8> {
    let (rx, ry) = (0.62 * w as f64, 0.70 * h as f64);
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f64 + 0.5 - cx) / rx).hypot((y as f64 + 0.5 - cy) / ry);
            let a = ((d - 0.55) / 0.45).clamp(0.0, 1.0) * 0.85;
            out.push((a * 255.0) as u8);
        }
    }
    out
}

/// Mixes two XRGB words, `f`/256 of the way from `a` to `b`.
#[inline]
fn lerp(a: u32, b: u32, f: u32) -> u32 {
    let g = 256 - f;
    let rb = ((a & 0x00ff00ff) * g + (b & 0x00ff00ff) * f) >> 8 & 0x00ff00ff;
    let ag = (((a >> 8) & 0x00ff00ff) * g + ((b >> 8) & 0x00ff00ff) * f) & 0xff00ff00;
    rb | ag
}

/// Paints `c` over one BGRX pixel with coverage `a` (0-255).
#[inline]
fn blend(px: &mut [u8], c: Rgb, a: u32) {
    let a = a.min(255);
    let mix = |src: u8, dst: u8| ((src as u32 * a + dst as u32 * (255 - a)) / 255) as u8;
    px[0] = mix(c.2, px[0]);
    px[1] = mix(c.1, px[1]);
    px[2] = mix(c.0, px[2]);
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let m = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// 0 → 1 → 0 over each whole unit of `x`.
fn tri(x: f64) -> f64 {
    let f = x.rem_euclid(1.0);
    1.0 - (2.0 * f - 1.0).abs()
}

fn ease_in_out(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Whether the machine is running on battery: there is a battery and no
/// mains supply is online.
pub fn on_battery() -> bool {
    let Ok(dir) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let (mut battery, mut mains) = (false, false);
    for e in dir.flatten() {
        let read = |f: &str| std::fs::read_to_string(e.path().join(f)).unwrap_or_default();
        match read("type").trim() {
            "Battery" => battery = true,
            "Mains" | "USB" if read("online").trim() == "1" => mains = true,
            _ => {}
        }
    }
    battery && !mains
}

/// Whether the screen is locked: a swaylock of ours is running.
pub fn locked() -> bool {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(u32::MAX);
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return false;
    };
    dir.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            && e.metadata().is_ok_and(|m| m.uid() == uid)
            && std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "swaylock")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_declared_motion() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" data-entropy-motion="descent" width="1"><rect/></svg>"#;
        assert_eq!(Motion::declared(svg), Some(Motion::Descent));
        assert_eq!(
            Motion::declared(br#"<svg width="1"><g data-entropy-motion="spiral"/></svg>"#),
            None
        );
        assert_eq!(
            Motion::declared(br#"<svg data-entropy-motion="wobble">"#),
            None
        );
    }

    #[test]
    fn lerp_mixes_each_channel() {
        assert_eq!(lerp(0x00000000, 0x00ffffff, 128) & 0xffffff, 0x007f7f7f);
        assert_eq!(lerp(0x00102030, 0x00102030, 77) & 0xffffff, 0x00102030);
    }

    #[test]
    fn tri_goes_up_and_back() {
        assert!(tri(0.0).abs() < 1e-9);
        assert!((tri(0.5) - 1.0).abs() < 1e-9);
        assert!(tri(1.0).abs() < 1e-9);
    }
}

/// Renders sample frames of the built-in live wallpapers and times them:
///
///     ENTROPY_LIVE_OUT=/tmp/live cargo test --release -p entropy-desktop -- --ignored frames
#[cfg(test)]
mod frames {
    use super::*;

    #[test]
    #[ignore]
    fn frames() {
        let out = std::path::PathBuf::from(
            std::env::var("ENTROPY_LIVE_OUT").expect("set ENTROPY_LIVE_OUT"),
        );
        std::fs::create_dir_all(&out).unwrap();
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../theme/wallpapers");
        let (w, h) = (1920, 1080);
        for name in ["ascii-spiral", "descent", "signal"] {
            let wp = Wallpaper::load(std::path::Path::new(&format!("{dir}/{name}.svg"))).unwrap();
            let live = Live::new(&wp, wp.motion.unwrap(), w, h, Rgb(0, 0, 0));
            let mut buf = vec![0u8; (w * h * 4) as usize];
            for t in [0.0, 1.2, 2.5, 30.0] {
                live.draw(t, &mut buf);
                let img = image::RgbImage::from_fn(w, h, |x, y| {
                    let i = ((y * w + x) * 4) as usize;
                    image::Rgb([buf[i + 2], buf[i + 1], buf[i]])
                });
                img.save(out.join(format!("{name}-{t}.png"))).unwrap();
            }
            let start = std::time::Instant::now();
            for n in 0..30 {
                live.draw(n as f64 / 30.0, &mut buf);
            }
            eprintln!(
                "{name}: {:.1} ms a frame",
                start.elapsed().as_secs_f64() * 1000.0 / 30.0
            );
        }
    }
}

/// Dumps a looping frame sequence of one live wallpaper for the style guide's
/// GIFs (docs/media/make.py runs this):
///
///     ENTROPY_LIVE_SEQ="descent.svg OUT_DIR W H FPS SECONDS SPEED" \
///         cargo test --release -p entropy-desktop -- --ignored sequence
///
/// SPEED plays the motion faster than life (Spiral takes two minutes a
/// turn, too long for a GIF).
#[cfg(test)]
mod sequence {
    use super::*;

    #[test]
    #[ignore]
    fn sequence() {
        let spec = std::env::var("ENTROPY_LIVE_SEQ").expect("set ENTROPY_LIVE_SEQ");
        let a: Vec<&str> = spec.split_whitespace().collect();
        let [svg, out, w, h, fps, secs, speed] = a[..] else {
            panic!("ENTROPY_LIVE_SEQ needs 7 fields")
        };
        let (w, h, fps): (u32, u32, f64) =
            (w.parse().unwrap(), h.parse().unwrap(), fps.parse().unwrap());
        let (secs, speed): (f64, f64) = (secs.parse().unwrap(), speed.parse().unwrap());
        let out = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        let wp = Wallpaper::load(std::path::Path::new(svg)).unwrap();
        let live = Live::new(
            &wp,
            wp.motion.expect("not a live wallpaper"),
            w,
            h,
            Rgb(0, 0, 0),
        );
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let n = (secs * fps).round() as usize;
        for i in 0..n {
            live.draw(i as f64 / fps * speed, &mut buf);
            let img = image::RgbImage::from_fn(w, h, |x, y| {
                let i = ((y * w + x) * 4) as usize;
                image::Rgb([buf[i + 2], buf[i + 1], buf[i]])
            });
            img.save(out.join(format!("{i:04}.png"))).unwrap();
        }
    }
}
