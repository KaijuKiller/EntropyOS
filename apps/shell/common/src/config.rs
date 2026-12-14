//! `~/.config/entropy/shell.toml`: what the step menu, the dock and Settings
//! share. Settings writes it; the menu reads it each time it opens and the
//! dock reloads it when it changes. Missing keys take the defaults below, so
//! an empty or partial file is fine.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShellConfig {
    pub menu: MenuConfig,
    pub favorites: Favorites,
    pub dock: DockConfig,
    pub workspaces: Workspaces,
    pub appearance: Appearance,
    pub apps: Apps,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            menu: MenuConfig::default(),
            favorites: Favorites::default(),
            dock: DockConfig::default(),
            workspaces: Workspaces::default(),
            appearance: Appearance::default(),
            apps: Apps::default(),
        }
    }
}

/// The main step menu, top to bottom. Each entry is one of the built-in
/// steps (see [`BUILTIN_STEPS`]) or a desktop-entry id such as
/// `org.ladybird.Ladybird.desktop`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MenuConfig {
    pub items: Vec<String>,
    /// Categories shown in the Settings step, in order (ids from [`SETTINGS_PAGES`]).
    pub settings: Vec<String>,
    /// Show time, battery, network and volume above the steps.
    pub status: bool,
    /// Right-clicking the empty desktop opens the menu (entropy-desktop).
    pub right_click: bool,
}

impl Default for MenuConfig {
    fn default() -> Self {
        Self {
            items: ["favorites", "applications", "terminal", "browser", "files", "settings", "session"]
                .map(String::from)
                .to_vec(),
            settings: SETTINGS_PAGES.iter().map(|p| p.0.to_string()).collect(),
            status: true,
            right_click: true,
        }
    }
}

/// Built-in main-menu steps: (id, label).
pub const BUILTIN_STEPS: &[(&str, &str)] = &[
    ("favorites", "Favorites"),
    ("applications", "Applications"),
    ("terminal", "Terminal"),
    ("browser", "Browser"),
    ("files", "Files"),
    ("settings", "Settings"),
    ("screenshot", "Screenshot"),
    ("keyboard", "Keyboard"),
    ("session", "Session"),
];

/// Settings categories: (id, label, built yet). Unbuilt ones still appear in
/// Settings, with a note, so the layout is final.
pub const SETTINGS_PAGES: &[(&str, &str, bool)] = &[
    ("appearance", "Appearance", true),
    ("dock", "Dock", true),
    ("menu", "Step menu", true),
    ("workspaces", "Workspaces", true),
    ("default-apps", "Default apps", true),
    ("display", "Displays", false),
    ("sound", "Sound", false),
    ("network", "Network", false),
    ("bluetooth", "Bluetooth", false),
    ("keyboard", "Keyboard & mouse", false),
    ("power", "Power", false),
    ("updates", "Backups & updates", false),
    ("users", "Users", false),
    ("about", "About", true),
];

pub fn settings_label(id: &str) -> Option<&'static str> {
    SETTINGS_PAGES.iter().find(|p| p.0 == id).map(|p| p.1)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Favorites {
    /// Desktop-entry ids.
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
}

impl Placement {
    pub const ALL: [Placement; 8] = [
        Placement::BottomLeft,
        Placement::BottomRight,
        Placement::TopLeft,
        Placement::TopRight,
        Placement::Bottom,
        Placement::Top,
        Placement::Left,
        Placement::Right,
    ];

    pub fn is_corner(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight | Self::BottomLeft | Self::BottomRight)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Top-left corner (L)",
            Self::TopRight => "Top-right corner (L)",
            Self::BottomLeft => "Bottom-left corner (L)",
            Self::BottomRight => "Bottom-right corner (L)",
            Self::Top => "Top edge",
            Self::Bottom => "Bottom edge",
            Self::Left => "Left edge",
            Self::Right => "Right edge",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum DockLayer {
    /// Windows cover the dock (the default).
    Under,
    /// The dock stays on top of windows.
    Above,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DockConfig {
    pub enabled: bool,
    pub placement: Placement,
    pub layer: DockLayer,
    /// Block size in logical pixels.
    pub block: u32,
    /// Gap from the screen edges.
    pub margin: u32,
    /// The short arm of the L (along the side edge). On an edge placement
    /// these come right after the step-menu block.
    pub side: Vec<String>,
    /// The long arm, after the corner's step-menu block.
    pub blocks: Vec<String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            placement: Placement::BottomLeft,
            layer: DockLayer::Under,
            block: 56,
            margin: 6,
            side: ["workspaces", "clock"].map(String::from).to_vec(),
            blocks: ["terminal", "browser", "files"].map(String::from).to_vec(),
        }
    }
}

/// Dock block kinds other than apps.
pub const DOCK_BUILTINS: &[(&str, &str)] = &[
    ("workspaces", "Workspaces"),
    ("clock", "Clock"),
    ("terminal", "Terminal (default)"),
    ("browser", "Browser (default)"),
    ("files", "Files (default)"),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Workspaces {
    /// Names, one per workspace. Pinnacle reads them at login.
    pub names: Vec<String>,
}

impl Default for Workspaces {
    fn default() -> Self {
        Self { names: (1..=9).map(|n| n.to_string()).collect() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    /// One of the theme ids in [`crate::palette::THEMES`].
    pub theme: String,
    /// Apps that follow the desktop theme (written to `themed-apps`).
    pub apply_to: Vec<String>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { theme: "crimson".into(), apply_to: Vec::new() }
    }
}

/// Apps known to read the desktop palette (style guide, section 5).
pub const THEMEABLE_APPS: &[&str] =
    &["chat_killer", "text_killer", "app_killer", "play_killer", "video_killer", "entropy-settings"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Apps {
    /// Command for the Terminal step; Settings runs in it too.
    pub terminal: String,
}

impl Default for Apps {
    fn default() -> Self {
        Self { terminal: "alacritty".into() }
    }
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join(".config"))
        .join("entropy")
}

pub fn path() -> PathBuf {
    config_dir().join("shell.toml")
}

impl ShellConfig {
    /// The user's file, else `/etc/entropy/shell.toml`, else the defaults.
    /// A file that fails to parse is reported and skipped.
    pub fn load() -> Self {
        for p in [path(), PathBuf::from("/etc/entropy/shell.toml")] {
            match std::fs::read_to_string(&p) {
                Ok(text) => match toml::from_str(&text) {
                    Ok(c) => return c,
                    Err(e) => eprintln!("entropy-shell: {}: {e}", p.display()),
                },
                Err(_) => continue,
            }
        }
        Self::default()
    }

    /// Writes the user's file atomically, plus the plain-text side files
    /// other programs read (`workspaces`, `themed-apps`).
    pub fn save(&self) -> anyhow::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        let text = format!(
            "# Entropy_OS shell settings. Written by Settings; safe to edit by hand.\n\n{}",
            toml::to_string_pretty(self)?
        );
        write_atomic(&dir.join("shell.toml"), &text)?;
        write_atomic(&dir.join("workspaces"), &(self.workspaces.names.join("\n") + "\n"))?;
        write_atomic(&dir.join("themed-apps"), &(self.appearance.apply_to.join("\n") + "\n"))?;
        Ok(())
    }

    pub fn toggle_favorite(&mut self, id: &str) {
        toggle(&mut self.favorites.apps, id);
    }

    pub fn toggle_dock_block(&mut self, id: &str) {
        if self.dock.side.iter().any(|b| b == id) {
            self.dock.side.retain(|b| b != id);
        } else {
            toggle(&mut self.dock.blocks, id);
        }
    }

    pub fn in_dock(&self, id: &str) -> bool {
        self.dock.blocks.iter().chain(&self.dock.side).any(|b| b == id)
    }

    pub fn toggle_menu_item(&mut self, id: &str) {
        if self.menu.items.iter().any(|b| b == id) {
            self.menu.items.retain(|b| b != id);
        } else {
            // Above Session, which stays last.
            let at = self.menu.items.iter().position(|b| b == "session").unwrap_or(self.menu.items.len());
            self.menu.items.insert(at, id.to_string());
        }
    }
}

fn toggle(list: &mut Vec<String>, id: &str) {
    if list.iter().any(|b| b == id) {
        list.retain(|b| b != id);
    } else {
        list.push(id.to_string());
    }
}

pub fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_gives_defaults() {
        let c: ShellConfig = toml::from_str("").unwrap();
        assert_eq!(c, ShellConfig::default());
    }

    #[test]
    fn round_trip() {
        let mut c = ShellConfig::default();
        c.dock.placement = Placement::TopRight;
        c.toggle_favorite("firefox.desktop");
        c.toggle_menu_item("firefox.desktop");
        let text = toml::to_string_pretty(&c).unwrap();
        let back: ShellConfig = toml::from_str(&text).unwrap();
        assert_eq!(c, back);
        assert_eq!(back.menu.items.last().unwrap(), "session");
    }

    #[test]
    fn partial_file() {
        let c: ShellConfig = toml::from_str("[dock]\nplacement = \"bottom\"\n").unwrap();
        assert_eq!(c.dock.placement, Placement::Bottom);
        assert_eq!(c.dock.block, 56);
    }
}
