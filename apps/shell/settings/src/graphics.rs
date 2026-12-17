//! The marks drawn inside Settings, through the kitty graphics protocol,
//! which kitty and Ghostty speak. In any other terminal Settings shows the
//! plain `‹ name ›` row instead (see `pages::appearance`).
//!
//! Images are sent once per size, then placed over the blank tile cells that
//! `pages` leaves for them. Placements are redone only when they change, and
//! all of them are taken away while a popup covers the page.

use std::{collections::HashMap, io::Write};

use entropy_shell::{Rgb, config::MARKS, render::render_mark};

/// Whether this terminal shows kitty-protocol images. `ENTROPY_GRAPHICS=0`
/// or `=1` overrides the guess.
pub fn supported() -> bool {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    match var("ENTROPY_GRAPHICS").as_str() {
        "0" => return false,
        "1" => return true,
        _ => {}
    }
    // tmux and screen pass on the environment but not the images.
    if std::env::var_os("TMUX").is_some() || var("TERM").starts_with("screen") {
        return false;
    }
    let term = var("TERM");
    let prog = var("TERM_PROGRAM").to_lowercase();
    term.contains("kitty")
        || term.contains("ghostty")
        || prog == "kitty"
        || prog == "ghostty"
        || std::env::var_os("KITTY_WINDOW_ID").is_some()
        || std::env::var_os("GHOSTTY_RESOURCES_DIR").is_some()
}

/// A cell's size in pixels, from the terminal; 10×20 when it doesn't say.
pub fn cell_px() -> (u32, u32) {
    match crossterm::terminal::window_size() {
        Ok(w) if w.width > 0 && w.height > 0 && w.columns > 0 && w.rows > 0 => (
            (w.width / w.columns).max(1) as u32,
            (w.height / w.rows).max(1) as u32,
        ),
        _ => (10, 20),
    }
}

/// One mark drawn `cols`×`rows` cells, its top-left cell at `x`, `y`.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// Index into [`MARKS`].
    pub mark: usize,
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Default)]
pub struct Kitty {
    /// Image id → the pixel size last sent for it.
    sent: HashMap<u32, u32>,
    placed: Vec<Place>,
}

impl Kitty {
    /// Shows exactly `want` (nothing, for an empty list).
    pub fn sync(
        &mut self,
        out: &mut impl Write,
        want: &[Place],
        colour: Rgb,
    ) -> std::io::Result<()> {
        if want == self.placed.as_slice() {
            return Ok(());
        }
        // Take away every placement, keeping the image data.
        write!(out, "\x1b_Ga=d,d=a,q=2\x1b\\")?;
        let (cw, ch) = cell_px();
        for p in want {
            let id = p.mark as u32 + 1;
            let px = (p.cols as u32 * cw).min(p.rows as u32 * ch).max(8);
            if self.sent.get(&id) != Some(&px) {
                let Some(rgba) = render_mark(MARKS[p.mark].0, px, colour) else {
                    continue;
                };
                transmit(out, id, px, &unpremultiply(rgba))?;
                self.sent.insert(id, px);
            }
            // C=1: leave the cursor where it is.
            write!(
                out,
                "\x1b[{};{}H\x1b_Ga=p,i={id},p=1,c={},r={},C=1,q=2\x1b\\",
                p.y + 1,
                p.x + 1,
                p.cols,
                p.rows
            )?;
        }
        out.flush()?;
        self.placed = want.to_vec();
        Ok(())
    }

    /// The screen was cleared, and the placements with it.
    pub fn forget(&mut self) {
        self.placed.clear();
    }

    /// Frees every image (on the way out).
    pub fn clear(out: &mut impl Write) -> std::io::Result<()> {
        write!(out, "\x1b_Ga=d,d=A,q=2\x1b\\")?;
        out.flush()
    }
}

/// Sends a `size`×`size` RGBA image as id `id`, in chunks of 4096 bytes.
fn transmit(out: &mut impl Write, id: u32, size: u32, rgba: &[u8]) -> std::io::Result<()> {
    let data = base64(rgba);
    let chunks: Vec<&[u8]> = data.as_bytes().chunks(4096).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let more = u8::from(i + 1 < chunks.len());
        if i == 0 {
            write!(out, "\x1b_Ga=t,f=32,s={size},v={size},i={id},q=2,m={more};")?;
        } else {
            write!(out, "\x1b_Gm={more};")?;
        }
        out.write_all(chunk)?;
        write!(out, "\x1b\\")?;
    }
    Ok(())
}

/// tiny-skia gives premultiplied alpha; the protocol wants it straight.
fn unpremultiply(mut rgba: Vec<u8>) -> Vec<u8> {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for ch in &mut px[..3] {
                *ch = ((*ch as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    rgba
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn straight_alpha() {
        assert_eq!(unpremultiply(vec![64, 0, 32, 128]), vec![128, 0, 64, 128]);
        assert_eq!(unpremultiply(vec![0, 0, 0, 0]), vec![0, 0, 0, 0]);
    }
}
