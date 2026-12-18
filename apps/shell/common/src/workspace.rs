//! Workspaces as the shell sees them: the window layouts, and the state the
//! compositor side publishes for the dock and the desktop.
//!
//! `$XDG_RUNTIME_DIR/entropy/outputs` has one line per monitor:
//!
//! ```text
//! NAME <TAB> FOCUSED (0|1) <TAB> ACTIVE (1-based, 0: none) <TAB> LAYOUTS
//! ```
//!
//! LAYOUTS is each workspace's layout key, comma-separated, in order (empty
//! under niri, which has no layouts). The Pinnacle config writes it; under
//! niri the dock does, from niri's event stream. The Pinnacle config keeps
//! its own copy of this format (it doesn't link this crate): change both.

use std::path::PathBuf;

/// A window layout (Pinnacle): its key in files, its name, and a drawing of
/// it as rectangles in percent of the screen (x, y, w, h).
pub struct Layout {
    pub key: &'static str,
    pub name: &'static str,
    pub rects: &'static [(u8, u8, u8, u8)],
}

/// The layouts, in the order Super+. cycles them. The first is the default.
pub const LAYOUTS: [Layout; 7] = [
    Layout {
        key: "master-left",
        name: "Master left",
        rects: &[(0, 0, 50, 100), (50, 0, 50, 50), (50, 50, 50, 50)],
    },
    Layout {
        key: "master-right",
        name: "Master right",
        rects: &[(50, 0, 50, 100), (0, 0, 50, 50), (0, 50, 50, 50)],
    },
    Layout {
        key: "dwindle",
        name: "Dwindle",
        rects: &[(0, 0, 50, 100), (50, 0, 50, 50), (50, 50, 25, 50), (75, 50, 25, 50)],
    },
    Layout {
        key: "fair",
        name: "Fair",
        rects: &[(0, 0, 50, 50), (50, 0, 50, 50), (0, 50, 50, 50), (50, 50, 50, 50)],
    },
    Layout {
        key: "fair-rows",
        name: "Fair, rows",
        rects: &[(0, 0, 100, 34), (0, 33, 100, 34), (0, 66, 100, 34)],
    },
    Layout {
        key: "corner",
        name: "Corner",
        rects: &[(0, 0, 65, 65), (65, 0, 35, 65), (0, 65, 100, 35)],
    },
    Layout {
        key: "floating",
        name: "Floating",
        rects: &[(5, 10, 55, 50), (40, 40, 55, 55)],
    },
];

pub fn layout(key: &str) -> Option<&'static Layout> {
    LAYOUTS.iter().find(|l| l.key == key)
}

/// One monitor's line in the outputs file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutputState {
    pub name: String,
    pub focused: bool,
    /// The active workspace, 1-based; 0 when none is.
    pub active: usize,
    /// Each workspace's layout key, in order (empty under niri).
    pub layouts: Vec<String>,
}

impl OutputState {
    /// The active workspace's layout.
    pub fn layout(&self) -> Option<&'static Layout> {
        self.layouts
            .get(self.active.checked_sub(1)?)
            .and_then(|k| layout(k))
    }
}

pub fn parse(text: &str) -> Vec<OutputState> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let name = f.next()?.to_string();
            if name.is_empty() {
                return None;
            }
            Some(OutputState {
                name,
                focused: f.next()? == "1",
                active: f.next()?.parse().ok()?,
                layouts: f
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .filter(|k| !k.is_empty())
                    .map(String::from)
                    .collect(),
            })
        })
        .collect()
}

pub fn format(outputs: &[OutputState]) -> String {
    outputs
        .iter()
        .map(|o| {
            format!(
                "{}\t{}\t{}\t{}\n",
                o.name.replace(['\t', '\n'], " "),
                o.focused as u8,
                o.active,
                o.layouts.join(",")
            )
        })
        .collect()
}

pub fn outputs_path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(dir).join("entropy/outputs"))
}

/// The outputs file now, or empty when nothing publishes it.
pub fn read() -> Vec<OutputState> {
    outputs_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

/// Replaces the outputs file in one step (readers never see half of it).
pub fn write(outputs: &[OutputState]) -> std::io::Result<()> {
    let Some(path) = outputs_path() else {
        return Ok(());
    };
    let dir = path.parent().expect("has a parent");
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("outputs.{}", std::process::id()));
    std::fs::write(&tmp, format(outputs))?;
    std::fs::rename(&tmp, &path)
}

/// Where Pinnacle remembers each workspace's layout between logins:
/// `$XDG_STATE_HOME/entropy/layouts`, lines of `OUTPUT <TAB> N <TAB> KEY`.
pub fn remembered_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| crate::config::home().join(".local/state"))
        .join("entropy/layouts")
}

/// Forgets the remembered layouts of workspaces `numbers` (1-based) on every
/// monitor, so their defaults from Settings apply at the next login.
pub fn forget_layouts(numbers: &[usize]) -> std::io::Result<()> {
    let path = remembered_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let kept: String = text
        .lines()
        .filter(|l| {
            let n = l.split('\t').nth(1).and_then(|n| n.parse::<usize>().ok());
            !n.is_some_and(|n| numbers.contains(&n))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(path, kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_round_trip() {
        let list = vec![
            OutputState {
                name: "DP-1".into(),
                focused: true,
                active: 3,
                layouts: vec!["master-left".into(), "fair".into(), "floating".into()],
            },
            OutputState {
                name: "HDMI-A-1".into(),
                focused: false,
                active: 1,
                layouts: vec![],
            },
        ];
        let back = parse(&format(&list));
        assert_eq!(back, list);
        assert_eq!(back[0].layout().map(|l| l.name), Some("Floating"));
        assert!(back[1].layout().is_none());
        assert!(parse("garbage\n\n").is_empty());
    }

    #[test]
    fn layouts_are_distinct_and_drawable() {
        for (i, a) in LAYOUTS.iter().enumerate() {
            assert!(LAYOUTS[i + 1..].iter().all(|b| b.key != a.key));
            assert!(a.rects.iter().all(|r| r.0 + r.2 <= 100 && r.1 + r.3 <= 100));
        }
    }
}
