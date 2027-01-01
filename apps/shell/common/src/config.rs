//! `~/.config/entropy/shell.toml`: what the step menu, the dock and Settings
//! share. Settings writes it; the menu reads it each time it opens and the
//! dock reloads it when it changes. Missing keys take the defaults below, so
//! an empty or partial file is fine.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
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
    pub power: PowerConfig,
    pub night: NightLight,
    pub controller: crate::controller::ControllerConfig,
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
    /// Torn-off steps left open, reopened at login.
    pub panels: Vec<MenuPanel>,
    /// Ask "are you sure?" before logging out, rebooting or powering off
    /// (from the menu, and Super+Shift+Q). Off by default.
    pub confirm_session: bool,
    /// Pointing at a step opens it (the old way). Off by default: a step
    /// opens on click, so the pointer can cross other steps on its way.
    pub open_on_hover: bool,
}

/// A step torn off the menu: which one, and where (output coordinates).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MenuPanel {
    /// `main`, `favorites`, `applications`, `settings`, `session` or
    /// `group:<name>` (an Applications group).
    pub step: String,
    pub x: i32,
    pub y: i32,
}

impl ShellConfig {
    /// Records a torn-off step's place (adding it if new).
    pub fn set_panel(&mut self, step: &str, x: i32, y: i32) {
        let p = MenuPanel { step: step.to_string(), x, y };
        match self.menu.panels.iter_mut().find(|p| p.step == step) {
            Some(old) => *old = p,
            None => self.menu.panels.push(p),
        }
    }

    pub fn remove_panel(&mut self, step: &str) {
        self.menu.panels.retain(|p| p.step != step);
    }
}

impl Default for MenuConfig {
    fn default() -> Self {
        Self {
            items: [
                "favorites",
                "applications",
                "terminal",
                "browser",
                "files",
                "settings",
                "session",
            ]
            .map(String::from)
            .to_vec(),
            settings: SETTINGS_PAGES.iter().map(|p| p.0.to_string()).collect(),
            status: true,
            right_click: true,
            panels: Vec::new(),
            confirm_session: false,
            open_on_hover: false,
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

/// Idle and sleep (Settings › Power); entropy-idle turns these into swayidle
/// timeouts. Minutes; 0 means never.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PowerConfig {
    pub screen_off: u32,
    /// Lock this many minutes after going idle.
    pub lock: u32,
    pub lock_before_sleep: bool,
    pub sleep_battery: u32,
    pub sleep_plugged: u32,
}

impl Default for PowerConfig {
    fn default() -> Self {
        Self {
            screen_off: 10,
            lock: 10,
            lock_before_sleep: true,
            sleep_battery: 30,
            sleep_plugged: 0,
        }
    }
}

impl PowerConfig {
    /// swayidle's arguments, for `entropy-settings --idle-args`. Each is
    /// shell-quoted, so the service can `eval` them.
    pub fn swayidle_args(&self) -> String {
        let mut out = Vec::new();
        if self.lock > 0 {
            out.push(format!("timeout {} 'swaylock -f'", self.lock * 60));
        }
        if self.screen_off > 0 {
            out.push(format!(
                "timeout {} 'wlopm --off \"*\"' resume 'wlopm --on \"*\"'",
                self.screen_off * 60
            ));
        }
        // Sleep only on battery, or only when plugged in, as chosen.
        let on_ac = "grep -qx 1 /sys/class/power_supply/*/online 2>/dev/null";
        match (self.sleep_battery, self.sleep_plugged) {
            (0, 0) => {}
            (b, p) if b == p => out.push(format!("timeout {} 'systemctl suspend'", b * 60)),
            (b, p) => {
                if b > 0 {
                    out.push(format!("timeout {} '{on_ac} || systemctl suspend'", b * 60));
                }
                if p > 0 {
                    out.push(format!("timeout {} '{on_ac} && systemctl suspend'", p * 60));
                }
            }
        }
        if self.lock_before_sleep {
            out.push("before-sleep 'swaylock -f'".into());
        }
        out.join(" ")
    }
}

/// Warmer colours in the evening (Settings › Displays), through wlsunset.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NightLight {
    pub enabled: bool,
    /// "HH:MM"
    pub from: String,
    pub until: String,
    /// Kelvin at night.
    pub warmth: u32,
}

impl Default for NightLight {
    fn default() -> Self {
        Self {
            enabled: false,
            from: "20:00".into(),
            until: "07:00".into(),
            warmth: 4000,
        }
    }
}

impl NightLight {
    /// wlsunset's arguments, or None when night light is off.
    pub fn wlsunset_args(&self) -> Option<Vec<String>> {
        let ok = |t: &str| {
            t.len() == 5
                && t.as_bytes()[2] == b':'
                && t.chars().filter(|c| c.is_ascii_digit()).count() == 4
        };
        if !self.enabled || !ok(&self.from) || !ok(&self.until) {
            return None;
        }
        Some(vec![
            "-s".into(),
            self.from.clone(),
            "-S".into(),
            self.until.clone(),
            "-t".into(),
            self.warmth.clamp(1900, 6000).to_string(),
            "-T".into(),
            "6500".into(),
        ])
    }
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
    /// How smoothly it plays: full rate (Spiral and Descent at 20 fps,
    /// Signal at 30) or half, for half the processor time.
    pub motion_rate: MotionRate,
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            wallpaper: String::new(),
            fit: Fit::default(),
            motion: true,
            motion_rate: MotionRate::default(),
        }
    }
}

/// Window frames under Pinnacle: a titlebar or a border alone.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Titlebar {
    #[default]
    Bar,
    Off,
}

impl Titlebar {
    pub const ALL: [Titlebar; 2] = [Titlebar::Bar, Titlebar::Off];

    pub fn label(self) -> &'static str {
        match self {
            Titlebar::Bar => "Bar (title, maximise, close)",
            Titlebar::Off => "Off (border only)",
        }
    }
}

/// The titlebar's colours, as presets in the current theme.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TitlebarColours {
    #[default]
    Dark,
    Red,
    Deep,
    Black,
}

impl TitlebarColours {
    pub const ALL: [TitlebarColours; 4] = [
        TitlebarColours::Dark,
        TitlebarColours::Red,
        TitlebarColours::Deep,
        TitlebarColours::Black,
    ];

    pub fn label(self) -> &'static str {
        match self {
            TitlebarColours::Dark => "Dark, accent edge",
            TitlebarColours::Red => "Accent bar",
            TitlebarColours::Deep => "Deep accent bar",
            TitlebarColours::Black => "Black",
        }
    }

    /// `titlebar_*` lines for the compositor file, in palette `p`.
    pub fn lines(self, p: &crate::palette::Palette) -> String {
        // focused bar, text, edge; unfocused bar, text, edge; close, close hover, hover
        let c = match self {
            TitlebarColours::Dark => [p.surface, p.text, p.accent, p.base, p.muted, p.dim, p.accent, p.bright, p.raised],
            TitlebarColours::Red => [p.accent, p.text, p.accent, p.mid, p.text2, p.mid, p.mid, p.bright, p.mid],
            TitlebarColours::Deep => [p.deep, p.text, p.accent, p.base, p.muted, p.dim, p.accent, p.bright, p.mid],
            TitlebarColours::Black => [p.void, p.text, p.accent, p.void, p.muted, p.raised, p.accent, p.bright, p.raised],
        };
        let keys = [
            "focused_bar",
            "focused_text",
            "focused_edge",
            "unfocused_bar",
            "unfocused_text",
            "unfocused_edge",
            "close",
            "close_hover",
            "hover",
        ];
        keys.iter()
            .zip(c)
            .map(|(k, c)| format!("titlebar_{k}={}\n", c.hex()))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum MotionRate {
    #[default]
    Full,
    Half,
}

impl MotionRate {
    pub const ALL: [MotionRate; 2] = [MotionRate::Full, MotionRate::Half];

    /// A live wallpaper's frame rate at this setting, from its full rate.
    pub fn fps(self, full: u32) -> u32 {
        match self {
            MotionRate::Full => full,
            MotionRate::Half => (full / 2).max(1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MotionRate::Full => "Full (20 fps)",
            MotionRate::Half => "Half (10 fps)",
        }
    }
}

impl DesktopConfig {
    /// The wallpaper's path with `~/` expanded, if one is set.
    pub fn wallpaper_path(&self) -> Option<PathBuf> {
        expand(&self.wallpaper)
    }
}

/// A file setting: `~/` is the home directory; empty is none.
fn expand(w: &str) -> Option<PathBuf> {
    let w = w.trim();
    if w.is_empty() {
        return None;
    }
    Some(match w.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(w),
    })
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
    let mut dirs = vec![
        h.join("Pictures/Wallpapers"),
        h.join("Pictures"),
        h.join(".local/share/backgrounds"),
    ];
    let data =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for d in data.split(':').filter(|d| !d.is_empty()) {
        dirs.push(PathBuf::from(d).join("backgrounds"));
        dirs.push(PathBuf::from(d).join("wallpapers"));
    }
    dirs
}

/// The built-in wallpapers' names, by file stem.
const BUILTIN_WALLPAPERS: &[(&str, &str)] = &[
    ("ascii-spiral", "Spiral"),
    ("ascii-vortex", "Vortex"),
    ("descent", "Descent"),
    ("signal", "Signal"),
    ("entropy-field", "Entropy field"),
    ("glow-grid", "Glow grid"),
    ("lattice", "Lattice"),
];

/// Whether a wallpaper moves: an SVG with `data-entropy-motion` on its root
/// (looked for near the start of the file).
pub fn wallpaper_is_live(path: &std::path::Path) -> bool {
    use std::io::Read;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        return false;
    }
    let mut head = Vec::new();
    let Ok(f) = std::fs::File::open(path) else {
        return false;
    };
    let _ = f.take(4096).read_to_end(&mut head);
    String::from_utf8_lossy(&head).contains("data-entropy-motion=")
}

/// How Settings shows a wallpaper: the built-ins by name, others by file
/// name; " · live" when it moves.
pub fn wallpaper_display_name(path: &std::path::Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let in_builtins = path
        .parent()
        .is_some_and(|d| d.ends_with("backgrounds/entropy"));
    let name = BUILTIN_WALLPAPERS
        .iter()
        .find(|(s, _)| in_builtins && *s == stem)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    if wallpaper_is_live(path) {
        format!("{name} · live")
    } else {
        name
    }
}

/// Images in [`wallpaper_dirs`] (and one level of subfolders), without duplicates.
pub fn find_wallpapers() -> Vec<PathBuf> {
    fn is_image(p: &std::path::Path) -> bool {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| WALLPAPER_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
    }
    fn scan(dir: &std::path::Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth > 0
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                {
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

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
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
    ("display", "Displays", true),
    ("sound", "Sound", true),
    ("network", "Network", true),
    ("bluetooth", "Bluetooth", true),
    ("keyboard", "Keyboard & mouse", true),
    ("controller", "Controller", true),
    ("power", "Power", true),
    ("memory", "Memory", true),
    ("updates", "Backups & updates", true),
    ("users", "Users", true),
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
        matches!(
            self,
            Self::TopLeft | Self::TopRight | Self::BottomLeft | Self::BottomRight
        )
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
    /// Each workspace's starting layout (a key from `workspace::LAYOUTS`;
    /// missing or empty: the first). Super+. changes it, and Pinnacle
    /// remembers that across logins.
    pub layouts: Vec<String>,
    /// Each workspace's own wallpaper (a file, `~/` allowed; missing or
    /// empty: the desktop's).
    pub wallpapers: Vec<String>,
}

impl Default for Workspaces {
    fn default() -> Self {
        Self {
            names: (1..=9).map(|n| n.to_string()).collect(),
            layouts: Vec::new(),
            wallpapers: Vec::new(),
        }
    }
}

impl Workspaces {
    /// Workspace `i`'s (0-based) layout key.
    pub fn layout(&self, i: usize) -> &'static str {
        self.layouts
            .get(i)
            .and_then(|k| crate::workspace::layout(k))
            .unwrap_or(&crate::workspace::LAYOUTS[0])
            .key
    }

    /// Workspace `i`'s (0-based) own wallpaper, if it has one.
    pub fn wallpaper_path(&self, i: usize) -> Option<PathBuf> {
        expand(self.wallpapers.get(i)?)
    }

    /// Sets workspace `i`'s layout or wallpaper, filling the ones before it
    /// with the defaults.
    pub fn set_layout(&mut self, i: usize, key: &str) {
        while self.layouts.len() <= i {
            self.layouts.push(crate::workspace::LAYOUTS[0].key.into());
        }
        self.layouts[i] = key.into();
    }

    pub fn set_wallpaper(&mut self, i: usize, path: &str) {
        while self.wallpapers.len() <= i {
            self.wallpapers.push(String::new());
        }
        self.wallpapers[i] = path.into();
        while self.wallpapers.last().is_some_and(|w| w.is_empty()) {
            self.wallpapers.pop();
        }
    }

    /// Removes workspace `i`, with its layout and wallpaper.
    pub fn remove(&mut self, i: usize) {
        for list in [&mut self.names, &mut self.layouts, &mut self.wallpapers] {
            if i < list.len() {
                list.remove(i);
            }
        }
    }

    /// Swaps workspaces `i` and `j`, with their layouts and wallpapers.
    pub fn swap(&mut self, i: usize, j: usize) {
        let n = i.max(j);
        if n >= self.names.len() {
            return;
        }
        if self.layouts.len() > i.min(j) {
            let l = (self.layout(i).to_string(), self.layout(j).to_string());
            self.set_layout(i, &l.1);
            self.set_layout(j, &l.0);
        }
        if self.wallpapers.len() > i.min(j) {
            let w = |k: usize| self.wallpapers.get(k).cloned().unwrap_or_default();
            let (wi, wj) = (w(i), w(j));
            self.set_wallpaper(i, &wj);
            self.set_wallpaper(j, &wi);
        }
        self.names.swap(i, j);
    }

    /// The `workspaces` side file Pinnacle reads at login: one line per
    /// workspace, `NAME <TAB> LAYOUT`.
    pub fn side_file(&self) -> String {
        self.names
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{}\t{}\n", n.replace(['\t', '\n'], " "), self.layout(i)))
            .collect()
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
    /// Window frames under Pinnacle.
    pub titlebar: Titlebar,
    pub titlebar_colours: TitlebarColours,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "entropy".into(),
            bright: false,
            apply_to: Vec::new(),
            mark: OFFICIAL_MARK.into(),
            titlebar: Titlebar::Bar,
            titlebar_colours: TitlebarColours::Dark,
        }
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
    let sys =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(home().join(".local/share"))
        .chain(sys.split(':').filter(|d| !d.is_empty()).map(PathBuf::from))
        .map(|d| d.join("entropy/marks").join(format!("{id}.svg")))
        .find(|p| p.is_file())
}

/// Apps known to read the desktop palette (style guide, section 5).
pub const THEMEABLE_APPS: &[&str] = &[
    "chat_killer",
    "text_killer",
    "app_killer",
    "play_killer",
    "video_killer",
    "entropy-settings",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Apps {
    /// Command for the Terminal step; Settings runs in it too.
    pub terminal: String,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            // entropy.terminal in the NixOS config (Kitty on the Pi).
            terminal: std::env::var("ENTROPY_TERMINAL")
                .ok()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| "ghostty".into()),
        }
    }
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/".into())).join(".config")
        })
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
        write_atomic(
            &dir.join("workspaces"),
            &self.workspaces.side_file(),
        )?;
        write_atomic(
            &dir.join("themed-apps"),
            &(self.appearance.apply_to.join("\n") + "\n"),
        )?;
        write_atomic(&dir.join("compositor"), &self.compositor_file())?;
        Ok(())
    }

    /// The `compositor` side file the Pinnacle config reads (it has no TOML
    /// parser): `key=value` lines.
    pub fn compositor_file(&self) -> String {
        let a = &self.appearance;
        let palette = crate::palette::theme(&a.theme)
            .unwrap_or(&crate::palette::THEMES[0])
            .palette(a.bright);
        format!(
            "confirm_session={}\ntitlebar={}\n{}",
            self.menu.confirm_session as u8,
            match a.titlebar {
                Titlebar::Bar => "bar",
                Titlebar::Off => "off",
            },
            a.titlebar_colours.lines(&palette)
        )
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
        self.dock
            .blocks
            .iter()
            .chain(&self.dock.side)
            .any(|b| b == id)
    }

    pub fn toggle_menu_item(&mut self, id: &str) {
        if self.menu.items.iter().any(|b| b == id) {
            self.menu.items.retain(|b| b != id);
        } else {
            // Above Session, which stays last.
            let at = self
                .menu
                .items
                .iter()
                .position(|b| b == "session")
                .unwrap_or(self.menu.items.len());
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
    fn compositor_file_has_frame_colours() {
        let mut cfg = ShellConfig::default();
        let text = cfg.compositor_file();
        assert!(text.contains("confirm_session=0\ntitlebar=bar\n"));
        assert!(text.contains("titlebar_focused_edge=#d41f2f\n"));
        assert_eq!(text.lines().filter(|l| l.starts_with("titlebar_")).count(), 9);
        cfg.appearance.titlebar = Titlebar::Off;
        cfg.appearance.theme = "cobalt".into();
        let text = cfg.compositor_file();
        assert!(text.contains("titlebar=off\n"));
        assert!(!text.contains("#d41f2f"));
    }

    #[test]
    fn empty_file_gives_defaults() {
        let c: ShellConfig = toml::from_str("").unwrap();
        assert_eq!(c, ShellConfig::default());
    }

    #[test]
    fn workspace_layouts_and_wallpapers() {
        let mut w = Workspaces::default();
        assert_eq!(w.layout(4), "master-left");
        w.set_layout(2, "floating");
        w.layouts.push("no-such-layout".into());
        assert_eq!(w.layouts.len(), 4);
        assert_eq!((w.layout(0), w.layout(2), w.layout(3)), ("master-left", "floating", "master-left"));
        w.set_wallpaper(1, "/w/a.png");
        assert_eq!(w.wallpaper_path(1), Some(PathBuf::from("/w/a.png")));
        assert_eq!(w.wallpaper_path(0), None);
        w.set_wallpaper(1, "");
        assert!(w.wallpapers.is_empty());
        let side = w.side_file();
        assert_eq!(side.lines().nth(2), Some("3\tfloating"));
        assert_eq!(side.lines().count(), 9);
        // Moving and removing carry the layout and wallpaper along.
        w.set_wallpaper(2, "/w/b.png");
        w.swap(2, 0);
        assert_eq!((w.names[0].as_str(), w.layout(0), w.layout(2)), ("3", "floating", "master-left"));
        assert_eq!(w.wallpaper_path(0), Some(PathBuf::from("/w/b.png")));
        assert_eq!(w.wallpaper_path(2), None);
        w.remove(0);
        assert_eq!((w.names[0].as_str(), w.layout(0), w.wallpaper_path(0)), ("2", "master-left", None));
        assert_eq!(w.names.len(), 8);
    }

    #[test]
    fn panels_upsert_and_survive_a_round_trip() {
        let mut c = ShellConfig::default();
        c.set_panel("main", 8, 8);
        c.set_panel("group:System", 300, 40);
        c.set_panel("main", 500, 200);
        assert_eq!(c.menu.panels.len(), 2);
        let back: ShellConfig = toml::from_str(&toml::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert_eq!((back.menu.panels[0].x, back.menu.panels[0].y), (500, 200));
        c.remove_panel("main");
        assert_eq!(c.menu.panels.len(), 1);
        assert_eq!(c.menu.panels[0].step, "group:System");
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
