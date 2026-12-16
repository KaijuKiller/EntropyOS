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
    pub desktop: DesktopConfig,
    pub keyboard: KeyboardConfig,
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
            desktop: DesktopConfig::default(),
            keyboard: KeyboardConfig::default(),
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

/// The on-screen keyboard on the desktop (entropy-keyboard --desktop). The
/// login screen always shows its button, whatever this says.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct KeyboardConfig {
    /// Keep a button in the corner that opens the keyboard. When off (the
    /// default), hiding the keyboard removes it until it's opened again from
    /// the step menu or with Mod+Ctrl+K.
    pub button: bool,
}

/// The desktop background (entropy-desktop).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DesktopConfig {
    /// Image file (PNG, JPEG, WebP or SVG; `~/` allowed). Empty: the theme's
    /// background colour only.
    pub wallpaper: String,
    pub fit: Fit,
    /// Play a live wallpaper's motion (Spiral turns, Descent falls, Signal
    /// scans). It holds still on battery and while the screen is locked.
    pub motion: bool,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self { wallpaper: String::new(), fit: Fit::default(), motion: true }
    }
}

impl DesktopConfig {
    /// The wallpaper's path with `~/` expanded, if one is set.
    pub fn wallpaper_path(&self) -> Option<PathBuf> {
        let w = self.wallpaper.trim();
        if w.is_empty() {
            return None;
        }
        Some(match w.strip_prefix("~/") {
            Some(rest) => home().join(rest),
            None => PathBuf::from(w),
        })
    }
}

/// How the wallpaper meets the screen. Uncovered space shows the theme's
/// background colour.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// Cover the screen, cropping the overflow.
    #[default]
    Fill,
    /// Show the whole image, with bars if the shapes differ.
    Fit,
    /// Actual size, centred.
    Center,
    /// Stretched to the screen's shape.
    Stretch,
    /// Repeated at actual size from the top-left.
    Tile,
}

impl Fit {
    pub const ALL: [Fit; 5] = [Fit::Fill, Fit::Fit, Fit::Center, Fit::Stretch, Fit::Tile];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fill => "Fill (crop to cover)",
            Self::Fit => "Fit (whole image)",
            Self::Center => "Centre (actual size)",
            Self::Stretch => "Stretch",
            Self::Tile => "Tile",
        }
    }
}

/// Image types the desktop can show.
pub const WALLPAPER_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "svg"];

/// Folders searched for wallpapers, most personal first: ~/Pictures/Wallpapers,
/// ~/Pictures, ~/.local/share/backgrounds, then backgrounds/ and wallpapers/
/// under each of $XDG_DATA_DIRS.
pub fn wallpaper_dirs() -> Vec<PathBuf> {
    let h = home();
    let mut dirs = vec![h.join("Pictures/Wallpapers"), h.join("Pictures"), h.join(".local/share/backgrounds")];
    let data = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for d in data.split(':').filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(d).join("backgrounds"));
        dirs.push(PathBuf::from(d).join("wallpapers"));
    }
    dirs
}

/// Images in [`wallpaper_dirs`] (and one level of subfolders), without duplicates.
pub fn find_wallpapers() -> Vec<PathBuf> {
    fn is_image(p: &std::path::Path) -> bool {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| WALLPAPER_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
    }
    fn scan(dir: &std::path::Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth > 0 && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                    scan(&p, depth - 1, out);
                }
            } else if is_image(&p) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for d in wallpaper_dirs() {
        scan(&d, 1, &mut out);
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())));
    out
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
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
    ("keyboard", "Keyboard & mouse", true),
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
    /// The theme's Bright version: louder colours and the Bright details
    /// (style guide F2). Off by default.
    pub bright: bool,
    /// Apps that follow the desktop theme (written to `themed-apps`).
    pub apply_to: Vec<String>,
    /// The mark on the dock's corner block and the step menu, one of
    /// [`MARKS`]. Boot, login and About always show the official mark.
    pub mark: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self { theme: "entropy".into(), bright: false, apply_to: Vec::new(), mark: OFFICIAL_MARK.into() }
    }
}

/// The official Entropy_OS mark.
pub const OFFICIAL_MARK: &str = "origin";

/// The marks to choose from (id, name), as in theme/brand/marks; the
/// official one first.
pub const MARKS: &[(&str, &str)] = &[
    ("origin", "Origin"),
    ("keystone", "Keystone"),
    ("descent", "Descent"),
    ("decay", "Decay"),
    ("vortex", "Vortex"),
    ("prompt", "Prompt"),
    ("split", "Split"),
    ("facet", "Facet"),
    ("pixel", "Pixel"),
    ("hourglass", "Hourglass"),
    ("brackets", "Brackets"),
    ("fold", "Fold"),
    ("orbit", "Orbit"),
    ("ring", "Ring"),
];

/// A mark's SVG: entropy/marks/<id>.svg under ~/.local/share or $XDG_DATA_DIRS.
pub fn mark_path(id: &str) -> Option<PathBuf> {
    if !MARKS.iter().any(|(m, _)| *m == id) {
        return None;
    }
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(home().join(".local/share"))
        .chain(sys.split(':').filter(|d| !d.is_empty()).map(PathBuf::from))
        .map(|d| d.join("entropy/marks").join(format!("{id}.svg")))
        .find(|p| p.is_file())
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
                Ok(text) => match toml::from_str::<Self>(&text) {
                    Ok(mut c) => {
                        // The default theme was called Crimson before it became Entropy.
                        if c.appearance.theme.eq_ignore_ascii_case("crimson") {
                            c.appearance.theme = "entropy".into();
                        }
                        return c;
                    }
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
