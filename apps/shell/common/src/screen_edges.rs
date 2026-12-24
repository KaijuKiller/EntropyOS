//! Screen edges: how much of each screen the picture fills, for screens that
//! cut off its edges (TV overscan). Pinnacle (with Entropy's patch) draws an
//! output's whole picture that much smaller, centred, and re-reads the file
//! when it changes.
//!
//! `~/.config/entropy/screen-edges`, one screen per line, per mille:
//!
//! ```text
//! HDMI-A-1 960 970
//! ```

use std::path::PathBuf;

/// The smallest the picture may get, per mille (Pinnacle's limit too).
pub const MIN: u32 = 800;
/// One step of the arrows, per mille.
pub const STEP: u32 = 5;

pub fn path() -> PathBuf {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    dir.join("entropy").join("screen-edges")
}

/// Every screen's size, in the file's order.
pub fn parse(text: &str) -> Vec<(String, u32, u32)> {
    let mut out: Vec<(String, u32, u32)> = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        // The last two words are the size; the name (which can have spaces,
        // like "Pinnacle Window") is the rest.
        let mut f = line.trim().rsplitn(3, char::is_whitespace);
        if let (Some(h), Some(w), Some(name)) = (f.next(), f.next(), f.next())
            && let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>())
        {
            let name = name.trim();
            out.retain(|e| e.0 != name);
            out.push((name.to_string(), w.clamp(MIN, 1000), h.clamp(MIN, 1000)));
        }
    }
    out
}

pub fn read_all() -> Vec<(String, u32, u32)> {
    std::fs::read_to_string(path())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// This screen's (width, height) per mille; (1000, 1000) if it fills the screen.
pub fn get(output: &str) -> (u32, u32) {
    read_all()
        .into_iter()
        .find(|e| e.0 == output)
        .map_or((1000, 1000), |e| (e.1, e.2))
}

/// The file's text with this screen set (full size drops its line).
pub fn with(text: &str, output: &str, w: u32, h: u32) -> String {
    let mut all = parse(text);
    all.retain(|e| e.0 != output);
    let (w, h) = (w.clamp(MIN, 1000), h.clamp(MIN, 1000));
    if (w, h) != (1000, 1000) {
        all.push((output.to_string(), w, h));
    }
    let mut s = String::from(
        "# Screen edges (Settings ▸ Display): how much of each screen the picture\n\
         # fills, per mille: output width height\n",
    );
    for (n, w, h) in all {
        s.push_str(&format!("{n} {w} {h}\n"));
    }
    s
}

/// Sets one screen, keeping the others. Written whole, then renamed, so
/// Pinnacle never reads half a file.
pub fn set(output: &str, w: u32, h: u32) -> std::io::Result<()> {
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    let tmp = p.with_extension("new");
    std::fs::write(&tmp, with(&text, output, w, h))?;
    std::fs::rename(tmp, p)
}

/// 975 → "97.5%".
pub fn pct(v: u32) -> String {
    if v.is_multiple_of(10) {
        format!("{}%", v / 10)
    } else {
        format!("{}.{}%", v / 10, v % 10)
    }
}

/// "full screen" or "96% × 97%".
pub fn describe(w: u32, h: u32) -> String {
    if (w, h) == (1000, 1000) {
        "full screen".into()
    } else {
        format!("{} × {}", pct(w), pct(h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_spaces() {
        let t = with("", "Pinnacle Window", 900, 950);
        assert_eq!(parse(&t), vec![("Pinnacle Window".to_string(), 900, 950)]);
    }

    #[test]
    fn reads_and_writes() {
        let t = "# c\nHDMI-A-1 960 970\nDP-1 700 1200\n";
        assert_eq!(
            parse(t),
            vec![("HDMI-A-1".into(), 960, 970), ("DP-1".into(), MIN, 1000)]
        );
        let t2 = with(t, "HDMI-A-1", 1000, 1000);
        assert_eq!(parse(&t2), vec![("DP-1".into(), MIN, 1000)]);
        let t3 = with(&t2, "eDP-1", 955, 990);
        assert_eq!(parse(&t3).last().unwrap(), &("eDP-1".into(), 955, 990));
        assert_eq!(describe(960, 975), "96% × 97.5%");
        assert_eq!(describe(1000, 1000), "full screen");
    }
}
