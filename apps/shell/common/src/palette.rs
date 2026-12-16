//! The desktop palette at run time, and the six standard themes.
//!
//! Each theme comes calm (the default: chat_killer's colours, dark maroon
//! bars, near-neutral greys) and Bright (louder values, plus the Bright
//! details of style guide F2). `[meta] bright` in palette.toml says which.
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
    /// A Bright theme: apps add the Bright details (badge titles, heavy
    /// focus border, bright keys).
    pub is_bright: bool,
}

pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    /// The default look.
    pub calm: Palette,
    /// The same theme with Settings › Appearance › Bright on.
    pub bright: Palette,
}

impl Theme {
    pub fn palette(&self, bright: bool) -> Palette {
        if bright { self.bright } else { self.calm }
    }

    /// The name as apps list it: "Cobalt" or "Cobalt Bright".
    pub fn label(&self, bright: bool) -> String {
        if bright {
            format!("{} Bright", self.name)
        } else {
            self.name.to_string()
        }
    }
}

const STATUS: (Rgb, Rgb, Rgb, Rgb) = (h(0x78c878), h(0xf0aa3c), h(0xff4e4e), h(0x8a9bb3));
const CALM_STATUS: (Rgb, Rgb, Rgb, Rgb) = (h(0x7fa36b), h(0xd9a441), h(0xd27891), h(0x8a9bb3));

/// A calm theme: the neutrals every calm theme shares, and its accent,
/// bright, bar and border colours (chat_killer's classic themes). Bars and
/// unfocused selections share one tint; borders use the mid tone.
const fn calm(accent: u32, bright: u32, bar: u32, mid: u32) -> Palette {
    Palette {
        void: h(0x000000),
        base: h(0x0b0a0a),
        surface: h(0x110e0f),
        raised: h(0x1c1819),
        line: h(mid),
        text: h(0xd8d0d0),
        text2: h(0xaa9fa1),
        muted: h(0x857b7d),
        bright: h(bright),
        accent: h(accent),
        mid: h(mid),
        dim: h(bar),
        deep: h(bar),
        ok: CALM_STATUS.0,
        warn: CALM_STATUS.1,
        error: CALM_STATUS.2,
        info: CALM_STATUS.3,
        is_bright: false,
    }
}

/// A Bright theme.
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
        is_bright: true,
    }
}

/// The six standard themes, in the order every app lists them.
pub const THEMES: &[Theme] = &[
    Theme {
        id: "entropy",
        name: "Entropy",
        blurb: "red & black (default)",
        calm: calm(0xd41f2f, 0xff3d4f, 0x3b0a10, 0x8a1420),
        bright: pal(
            [0x000000, 0x080404, 0x0e0002, 0x241214, 0x5a141e],
            [0xece2e2, 0xc0acac, 0x877070],
            [0xff4e4e, 0xe11622, 0xa8101b, 0x7d0c12, 0x5a0a12],
        ),
    },
    Theme {
        id: "cobalt",
        name: "Cobalt",
        blurb: "blue & black",
        calm: calm(0x2f6fd4, 0x6fa3ff, 0x0a1a3b, 0x1f468a),
        bright: pal(
            [0x000000, 0x04060a, 0x00040e, 0x121824, 0x142a5a],
            [0xe2e6ec, 0xacb4c0, 0x707887],
            [0x5aa0ff, 0x2f6fe0, 0x1f4fa8, 0x163a7d, 0x0c2456],
        ),
    },
    Theme {
        id: "emerald",
        name: "Emerald",
        blurb: "green & black",
        calm: calm(0x3f9e4a, 0x7fd88a, 0x0e2a12, 0x24642c),
        bright: pal(
            [0x000000, 0x040804, 0x000e04, 0x122416, 0x145a28],
            [0xe2ece4, 0xacc0b0, 0x708774],
            [0x4ee08a, 0x16b85a, 0x10883f, 0x0c6430, 0x0a4a28],
        ),
    },
    Theme {
        id: "amber",
        name: "Amber",
        blurb: "orange & black",
        calm: calm(0xe0a43a, 0xf2c063, 0x3b2608, 0x8a5a14),
        bright: pal(
            [0x000000, 0x080604, 0x0e0800, 0x241c12, 0x5a3a14],
            [0xece6e2, 0xc0b4ac, 0x877a70],
            [0xffb04e, 0xe8891a, 0xa8600f, 0x7d460b, 0x5a3208],
        ),
    },
    Theme {
        id: "amethyst",
        name: "Amethyst",
        blurb: "purple & black",
        calm: calm(0x9a4fd4, 0xc48aff, 0x260a3b, 0x5a248a),
        bright: pal(
            [0x000000, 0x060408, 0x08000e, 0x1e1224, 0x3e145a],
            [0xe8e2ec, 0xb8acc0, 0x7e7087],
            [0xc07cff, 0x9a3ee6, 0x6e24a8, 0x521a7d, 0x36105a],
        ),
    },
    Theme {
        id: "mono",
        name: "Mono",
        blurb: "greys only",
        calm: calm(0xb5abac, 0xece6e6, 0x1e1b1c, 0x3d3638),
        bright: pal(
            [0x000000, 0x050505, 0x0a0a0a, 0x1c1c1c, 0x444444],
            [0xe6e6e6, 0xb0b0b0, 0x767676],
            [0xffffff, 0xc8c8c8, 0x909090, 0x686868, 0x3a3a3a],
        ),
    },
];

pub fn theme(id: &str) -> Option<&'static Theme> {
    // "crimson" was the default theme's name before it became Entropy.
    let id = if id.eq_ignore_ascii_case("crimson") {
        "entropy"
    } else {
        id
    };
    THEMES.iter().find(|t| t.id.eq_ignore_ascii_case(id))
}

impl Default for Palette {
    fn default() -> Self {
        THEMES[0].calm
    }
}

pub fn user_path() -> PathBuf {
    crate::config::config_dir().join("palette.toml")
}

impl Palette {
    pub fn load() -> Self {
        for p in [
            user_path(),
            PathBuf::from("/etc/entropy/theme/palette.toml"),
        ] {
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
        let bright = t
            .get("meta")
            .and_then(|m| m.get("bright"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        // Missing keys fall back to Entropy, calm or Bright to match.
        let mut p = THEMES[0].palette(bright);
        let get = |sec: &str, key: &str, slot: &mut Rgb| {
            if let Some(c) = t
                .get(sec)
                .and_then(|s| s.get(key))
                .and_then(|v| v.as_str())
                .and_then(Rgb::parse)
            {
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
             [meta]\nname = \"{name}\"\nvariant = \"dark\"\nbright = {}\n\n\
             [bg]\nvoid = \"{}\"\nbase = \"{}\"\nsurface = \"{}\"\nraised = \"{}\"\nline = \"{}\"\n\n\
             [fg]\nprimary = \"{}\"\nsecondary = \"{}\"\nmuted = \"{}\"\n\n\
             # The accent family. Called red for every theme, so readers need one key set.\n\
             [red]\nbright = \"{}\"\nprimary = \"{}\"\nmid = \"{}\"\ndim = \"{}\"\ndeep = \"{}\"\n\n\
             [status]\nok = \"{}\"\nwarn = \"{}\"\nerror = \"{}\"\ninfo = \"{}\"\n",
            self.is_bright,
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
            for bright in [false, true] {
                let p = t.palette(bright);
                let back = Palette::from_table(&p.to_toml(&t.label(bright)).parse().unwrap());
                assert_eq!(back, p, "{} bright={bright}", t.id);
            }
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
        assert_eq!(p, THEMES[0].calm, "theme/palette.toml is calm Entropy");
    }

    #[test]
    fn icon_colours_match_the_bright_themes() {
        // Icons are art: each theme's copy uses its Bright colours.
        let src = include_str!("../../../../theme/icons/generate.py");
        for t in THEMES {
            let b = t.bright;
            let name = if t.id == "entropy" {
                "Entropy".to_string()
            } else {
                format!("Entropy-{}", t.name)
            };
            let want = format!(
                "'{name}': ('{}', '{}', '{}', '{}')",
                b.base.hex(),
                b.accent.hex(),
                b.bright.hex(),
                b.text.hex()
            );
            let red = format!("'{name}': (BASE, RED, BRIGHT, LIGHT)");
            assert!(
                src.contains(&want) || (t.id == "entropy" && src.contains(&red)),
                "{want}"
            );
        }
        let e = THEMES[0].bright;
        for (k, v) in [
            ("BASE", e.base),
            ("RED", e.accent),
            ("BRIGHT", e.bright),
            ("LIGHT", e.text),
        ] {
            assert!(src.contains(&format!("{k} = '{}'", v.hex())), "{k}");
        }
    }

    #[test]
    fn bright_is_flagged_and_louder() {
        for t in THEMES {
            assert!(!t.calm.is_bright && t.bright.is_bright, "{}", t.id);
            assert_ne!(t.calm.dim, t.bright.dim, "{}: bars differ", t.id);
        }
        // A file without [meta] bright is calm.
        assert!(!Palette::from_table(&"[red]\nprimary = \"#123456\"".parse().unwrap()).is_bright);
    }
}
