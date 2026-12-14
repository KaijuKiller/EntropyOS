//! The desktop palette at run time, and the six standard themes.
//!
//! Lookup order (style guide, section 5): `$XDG_CONFIG_HOME/entropy/palette.toml`,
//! then `/etc/entropy/theme/palette.toml`, then built-in Entropy. Keys are
//! the ones in theme/palette.toml; the accent family is the `[red]` table
//! whatever its hue, so every reader keeps working.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().strip_prefix('#')?;
        if s.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

const fn h(v: u32) -> Rgb {
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub void: Rgb,
    pub base: Rgb,
    pub surface: Rgb,
    pub raised: Rgb,
    pub line: Rgb,
    pub text: Rgb,
    pub text2: Rgb,
    pub muted: Rgb,
    pub bright: Rgb,
    pub accent: Rgb,
    pub mid: Rgb,
    pub dim: Rgb,
    pub deep: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
    pub error: Rgb,
    pub info: Rgb,
}

pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    pub palette: Palette,
}

const STATUS: (Rgb, Rgb, Rgb, Rgb) = (h(0x78c878), h(0xf0aa3c), h(0xff4e4e), h(0x8a9bb3));

#[allow(clippy::too_many_arguments)]
const fn pal(bg: [u32; 5], fg: [u32; 3], acc: [u32; 5]) -> Palette {
    Palette {
        void: h(bg[0]),
        base: h(bg[1]),
        surface: h(bg[2]),
        raised: h(bg[3]),
        line: h(bg[4]),
        text: h(fg[0]),
        text2: h(fg[1]),
        muted: h(fg[2]),
        bright: h(acc[0]),
        accent: h(acc[1]),
        mid: h(acc[2]),
        dim: h(acc[3]),
        deep: h(acc[4]),
        ok: STATUS.0,
        warn: STATUS.1,
        error: STATUS.2,
        info: STATUS.3,
    }
}

/// The six standard themes, in the order every app lists them.
pub const THEMES: &[Theme] = &[
    Theme {
        id: "entropy",
        name: "Entropy",
        blurb: "red & black (default)",
        palette: pal(
            [0x000000, 0x080404, 0x0e0002, 0x241214, 0x5a141e],
            [0xece2e2, 0xc0acac, 0x877070],
            [0xff4e4e, 0xe11622, 0xa8101b, 0x7d0c12, 0x3a0006],
        ),
    },
    Theme {
        id: "cobalt",
        name: "Cobalt",
        blurb: "blue & black",
        palette: pal(
            [0x000000, 0x04060a, 0x00040e, 0x121824, 0x142a5a],
            [0xe2e6ec, 0xacb4c0, 0x707887],
            [0x5aa0ff, 0x2f6fe0, 0x1f4fa8, 0x163a7d, 0x06163a],
        ),
    },
    Theme {
        id: "emerald",
        name: "Emerald",
        blurb: "green & black",
        palette: pal(
            [0x000000, 0x040804, 0x000e04, 0x122416, 0x145a28],
            [0xe2ece4, 0xacc0b0, 0x708774],
            [0x4ee08a, 0x16b85a, 0x10883f, 0x0c6430, 0x00301a],
        ),
    },
    Theme {
        id: "amber",
        name: "Amber",
        blurb: "orange & black",
        palette: pal(
            [0x000000, 0x080604, 0x0e0800, 0x241c12, 0x5a3a14],
            [0xece6e2, 0xc0b4ac, 0x877a70],
            [0xffb04e, 0xe8891a, 0xa8600f, 0x7d460b, 0x3a1f00],
        ),
    },
    Theme {
        id: "amethyst",
        name: "Amethyst",
        blurb: "purple & black",
        palette: pal(
            [0x000000, 0x060408, 0x08000e, 0x1e1224, 0x3e145a],
            [0xe8e2ec, 0xb8acc0, 0x7e7087],
            [0xc07cff, 0x9a3ee6, 0x6e24a8, 0x521a7d, 0x22063a],
        ),
    },
    Theme {
        id: "mono",
        name: "Mono",
        blurb: "greys only",
        palette: pal(
            [0x000000, 0x050505, 0x0a0a0a, 0x1c1c1c, 0x444444],
            [0xe6e6e6, 0xb0b0b0, 0x767676],
            [0xffffff, 0xc8c8c8, 0x909090, 0x686868, 0x262626],
        ),
    },
];

pub fn theme(id: &str) -> Option<&'static Theme> {
    // "crimson" was the default theme's name before it became Entropy.
    let id = if id.eq_ignore_ascii_case("crimson") { "entropy" } else { id };
    THEMES.iter().find(|t| t.id.eq_ignore_ascii_case(id))
}

impl Default for Palette {
    fn default() -> Self {
        THEMES[0].palette
    }
}

pub fn user_path() -> PathBuf {
    crate::config::config_dir().join("palette.toml")
}

impl Palette {
    pub fn load() -> Self {
        for p in [user_path(), PathBuf::from("/etc/entropy/theme/palette.toml")] {
            if let Ok(text) = std::fs::read_to_string(&p) {
                match text.parse::<toml::Table>() {
                    Ok(t) => return Self::from_table(&t),
                    Err(e) => eprintln!("entropy-shell: {}: {e}", p.display()),
                }
            }
        }
        Self::default()
    }

    fn from_table(t: &toml::Table) -> Self {
        let mut p = Self::default();
        let get = |sec: &str, key: &str, slot: &mut Rgb| {
            if let Some(c) = t.get(sec).and_then(|s| s.get(key)).and_then(|v| v.as_str()).and_then(Rgb::parse) {
                *slot = c;
            }
        };
        get("bg", "void", &mut p.void);
        get("bg", "base", &mut p.base);
        get("bg", "surface", &mut p.surface);
        get("bg", "raised", &mut p.raised);
        get("bg", "line", &mut p.line);
        get("fg", "primary", &mut p.text);
        get("fg", "secondary", &mut p.text2);
        get("fg", "muted", &mut p.muted);
        get("red", "bright", &mut p.bright);
        get("red", "primary", &mut p.accent);
        get("red", "mid", &mut p.mid);
        get("red", "dim", &mut p.dim);
        get("red", "deep", &mut p.deep);
        get("status", "ok", &mut p.ok);
        get("status", "warn", &mut p.warn);
        get("status", "error", &mut p.error);
        get("status", "info", &mut p.info);
        p
    }

    /// The palette as a palette.toml, in the same layout as theme/palette.toml.
    pub fn to_toml(&self, name: &str) -> String {
        format!(
            "# Written by Entropy Settings (Appearance). Apps on the \"System\" theme read it.\n\n\
             [meta]\nname = \"{name}\"\nvariant = \"dark\"\n\n\
             [bg]\nvoid = \"{}\"\nbase = \"{}\"\nsurface = \"{}\"\nraised = \"{}\"\nline = \"{}\"\n\n\
             [fg]\nprimary = \"{}\"\nsecondary = \"{}\"\nmuted = \"{}\"\n\n\
             # The accent family. Called red for every theme, so readers need one key set.\n\
             [red]\nbright = \"{}\"\nprimary = \"{}\"\nmid = \"{}\"\ndim = \"{}\"\ndeep = \"{}\"\n\n\
             [status]\nok = \"{}\"\nwarn = \"{}\"\nerror = \"{}\"\ninfo = \"{}\"\n",
            self.void.hex(),
            self.base.hex(),
            self.surface.hex(),
            self.raised.hex(),
            self.line.hex(),
            self.text.hex(),
            self.text2.hex(),
            self.muted.hex(),
            self.bright.hex(),
            self.accent.hex(),
            self.mid.hex(),
            self.dim.hex(),
            self.deep.hex(),
            self.ok.hex(),
            self.warn.hex(),
            self.error.hex(),
            self.info.hex(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for t in THEMES {
            let text = t.palette.to_toml(t.name);
            let back = Palette::from_table(&text.parse().unwrap());
            assert_eq!(back, t.palette, "{}", t.id);
        }
    }

    #[test]
    fn crimson_is_the_old_name_for_entropy() {
        assert_eq!(theme("crimson").map(|t| t.id), Some("entropy"));
        assert_eq!(theme("Entropy").map(|t| t.id), Some("entropy"));
        assert_eq!(THEMES[0].id, "entropy");
    }

    #[test]
    fn entropy_matches_the_house_palette() {
        let text = include_str!("../../../../theme/palette.toml");
        let p = Palette::from_table(&text.parse().unwrap());
        let c = THEMES[0].palette;
        assert_eq!((p.base, p.surface, p.raised, p.line), (c.base, c.surface, c.raised, c.line));
        assert_eq!((p.accent, p.bright, p.deep, p.text), (c.accent, c.bright, c.deep, c.text));
    }
}
