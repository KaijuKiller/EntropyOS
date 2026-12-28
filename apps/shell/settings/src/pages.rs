//! The pages: each is a list of rows built from the settings being edited,
//! and the edits each row allows.

use entropy_shell::{
    ShellConfig,
    config::{self, DockLayer, Fit, Placement},
    desktop::App,
    palette::THEMES,
};

/// What a selectable row changes.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    DockEnabled,
    DockPlacement,
    DockLayer,
    DockBlock,
    DockMargin,
    /// A block in the side arm (`true`) or the long arm.
    DockItem(bool, usize),
    MenuStatus,
    MenuRightClick,
    ConfirmSession,
    MenuOpen,
    KeyboardButton,
    /// The wallpaper image: Enter picks, ←→ steps through the found ones, Del clears.
    Wallpaper,
    WallpaperFit,
    WallpaperMotion,
    MotionRate,
    Titlebar,
    TitlebarColours,
    Bright,
    Mark,
    MenuItem(usize),
    SettingsCat(&'static str),
    Favorite(usize),
    ApplyTo(&'static str),
    WsCount,
    WsName(usize),
    /// Workspace `i`'s default layout (Pinnacle): ←→ steps.
    WsLayout(usize),
    /// Workspace `i`'s own wallpaper: Enter picks, ←→ steps, Del back to the desktop's.
    WsWallpaper(usize),
    Browser(String),
    Terminal(String),
    Idle(IdleField),
    Night(NightField),
    /// A row on a system page (`sys`); the page reads the key.
    Sys(String),
    /// Settings › Controller: which layout is shown (←→).
    PadLayout,
    /// A shortcut (index into controller::Action::ALL): Enter records, Del off.
    PadAction(usize),
    PadEnabled,
    PadFullscreen,
    PadRumble,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IdleField {
    ScreenOff,
    Lock,
    LockBeforeSleep,
    SleepBattery,
    SleepPlugged,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NightField {
    Enabled,
    From,
    Until,
    Warmth,
}

/// Colours for [`Row::Art`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Text,
    Dim,
    Muted,
    Line,
    Accent,
    /// The raised background, for frames that should barely show.
    Faint,
}

/// How the mark tiles are laid out when the terminal can draw them.
#[derive(Clone, Copy, Debug)]
pub struct MarkGrid {
    pub per_row: usize,
    /// Tile width in cells, frame included.
    pub tile: u16,
    /// The drawing's size in cells.
    pub cols: u16,
    pub rows: u16,
}

#[derive(Clone, Debug)]
pub enum Row {
    Blank,
    /// Heading and its key hint.
    Head(String, String),
    /// Muted explanatory text.
    Note(String),
    /// Small label above a group of items.
    Group(String),
    /// "Label  ‹ value ›"
    Choice {
        label: String,
        value: String,
        field: Field,
    },
    Check {
        label: String,
        on: bool,
        field: Field,
    },
    /// A list entry: glyph, name, kind, note.
    Item {
        glyph: String,
        name: String,
        kind: String,
        note: String,
        field: Field,
    },
    /// A theme: swatch color, name, blurb, current.
    Theme {
        idx: usize,
        current: bool,
    },
    /// A key/value line (About).
    Info(String, String),
    /// "Label  ████████░░░░  60%", ←→ change it.
    Meter {
        label: String,
        pct: u32,
        muted: bool,
        field: Field,
    },
    /// Coloured text drawn as is (the display arrangement).
    Art(Vec<(String, Tone)>),
    /// Like Art, with mark drawings placed over it: (mark, column) each,
    /// `cols`×`rows` cells from this line down.
    Pics {
        spans: Vec<(String, Tone)>,
        places: Vec<(usize, u16)>,
        cols: u16,
        rows: u16,
    },
}

impl Row {
    pub fn field(&self) -> Option<&Field> {
        match self {
            Row::Choice { field, .. }
            | Row::Check { field, .. }
            | Row::Item { field, .. }
            | Row::Meter { field, .. } => Some(field),
            Row::Theme { .. } => None,
            _ => None,
        }
    }

    pub fn selectable(&self) -> bool {
        self.field().is_some() || matches!(self, Row::Theme { .. })
    }
}

pub struct Ctx<'a> {
    pub cfg: &'a ShellConfig,
    pub apps: &'a std::collections::BTreeMap<String, App>,
    pub browser: Option<&'a str>,
    /// Set when the terminal can draw the marks (kitty, Ghostty).
    pub marks: Option<MarkGrid>,
}

fn app_name(ctx: &Ctx, id: &str) -> String {
    ctx.apps
        .get(id)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| id.trim_end_matches(".desktop").to_string())
}

fn builtin_label(list: &[(&str, &str)], id: &str) -> Option<String> {
    list.iter()
        .find(|(b, _)| *b == id)
        .map(|(_, l)| l.to_string())
}

fn dock_item(ctx: &Ctx, side: bool, i: usize, id: &str) -> Row {
    let (glyph, name, kind, note) = match id {
        "workspaces" => (
            "#",
            "Workspaces".to_string(),
            "switcher",
            "click a square to switch".to_string(),
        ),
        "clock" => ("◷", "Clock".to_string(), "clock", String::new()),
        "terminal" => (
            ">",
            "Terminal".to_string(),
            "app",
            ctx.cfg.apps.terminal.clone(),
        ),
        "browser" => (
            "●",
            "Browser".to_string(),
            "app",
            "the default browser".to_string(),
        ),
        "files" => (
            "⌂",
            "Files".to_string(),
            "app",
            "the default file manager".to_string(),
        ),
        other => ("•", app_name(ctx, other), "app", other.to_string()),
    };
    Row::Item {
        glyph: glyph.into(),
        name,
        kind: kind.into(),
        note,
        field: Field::DockItem(side, i),
    }
}

pub fn dock(ctx: &Ctx) -> Vec<Row> {
    let d = &ctx.cfg.dock;
    let mut rows = vec![
        Row::Blank,
        Row::Head("PLACEMENT".into(), String::new()),
        Row::Blank,
        Row::Check {
            label: "Show the dock".into(),
            on: d.enabled,
            field: Field::DockEnabled,
        },
        Row::Choice {
            label: "Position".into(),
            value: d.placement.label().into(),
            field: Field::DockPlacement,
        },
        Row::Choice {
            label: "Layer".into(),
            value: match d.layer {
                DockLayer::Under => "Under windows".into(),
                DockLayer::Above => "Above windows".into(),
            },
            field: Field::DockLayer,
        },
        Row::Note(match d.layer {
            DockLayer::Under => "windows cover the dock; it shows wherever the desktop does".into(),
            DockLayer::Above => "the dock stays on top of windows".into(),
        }),
        Row::Choice {
            label: "Block size".into(),
            value: format!("{} px", d.block),
            field: Field::DockBlock,
        },
        Row::Choice {
            label: "Margin".into(),
            value: format!("{} px", d.margin),
            field: Field::DockMargin,
        },
        Row::Blank,
        Row::Head("BLOCKS".into(), "a add · Del remove · Shift+↑↓ move".into()),
        Row::Blank,
    ];
    let corner = d.placement.is_corner();
    rows.push(Row::Group(
        if corner {
            "side arm"
        } else {
            "after the menu block"
        }
        .into(),
    ));
    for (i, id) in d.side.iter().enumerate() {
        rows.push(dock_item(ctx, true, i, id));
    }
    rows.push(Row::Group(if corner { "corner" } else { "first" }.into()));
    rows.push(Row::Note("◆ Step menu       menu        fixed".into()));
    rows.push(Row::Group(if corner { "long arm" } else { "then" }.into()));
    for (i, id) in d.blocks.iter().enumerate() {
        rows.push(dock_item(ctx, false, i, id));
    }
    rows
}

pub fn menu(ctx: &Ctx) -> Vec<Row> {
    let m = &ctx.cfg.menu;
    let mut rows = vec![
        Row::Blank,
        Row::Head(
            "MAIN MENU".into(),
            "a add step · Del remove · Shift+↑↓ move".into(),
        ),
        Row::Blank,
        Row::Choice {
            label: "Open steps".into(),
            value: if m.open_on_hover { "on hover" } else { "on click" }.into(),
            field: Field::MenuOpen,
        },
        Row::Check {
            label: "Status lines (time · network · battery · volume)".into(),
            on: m.status,
            field: Field::MenuStatus,
        },
        Row::Check {
            label: "Right-click on the empty desktop opens the menu".into(),
            on: m.right_click,
            field: Field::MenuRightClick,
        },
        Row::Check {
            label: "Ask before logging out, rebooting or powering off".into(),
            on: m.confirm_session,
            field: Field::ConfirmSession,
        },
    ];
    for (i, id) in m.items.iter().enumerate() {
        let (glyph, name, kind) = match builtin_label(config::BUILTIN_STEPS, id) {
            Some(l) => {
                let sub = matches!(
                    id.as_str(),
                    "favorites" | "applications" | "settings" | "session"
                );
                ("◆", l, if sub { "submenu" } else { "built-in" })
            }
            None => ("•", app_name(ctx, id), "app"),
        };
        rows.push(Row::Item {
            glyph: glyph.into(),
            name,
            kind: kind.into(),
            note: String::new(),
            field: Field::MenuItem(i),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "SETTINGS STEP".into(),
        "categories listed in the Settings submenu".into(),
    ));
    for (id, label, built) in config::SETTINGS_PAGES {
        rows.push(Row::Check {
            label: format!("{label}{}", if *built { "" } else { "  (not built yet)" }),
            on: m.settings.iter().any(|s| s == id),
            field: Field::SettingsCat(id),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "FAVORITES".into(),
        "a add · Del remove · or right-click an app in the menu".into(),
    ));
    if ctx.cfg.favorites.apps.is_empty() {
        rows.push(Row::Note("none yet".into()));
    }
    for (i, id) in ctx.cfg.favorites.apps.iter().enumerate() {
        rows.push(Row::Item {
            glyph: "♦".into(),
            name: app_name(ctx, id),
            kind: "app".into(),
            note: id.clone(),
            field: Field::Favorite(i),
        });
    }
    rows
}

pub fn appearance(ctx: &Ctx) -> Vec<Row> {
    let a = &ctx.cfg.appearance;
    let mut rows = vec![
        Row::Blank,
        Row::Head("THEME".into(), "Enter choose · ^S apply".into()),
        Row::Blank,
    ];
    for (i, t) in THEMES.iter().enumerate() {
        rows.push(Row::Theme {
            idx: i,
            current: t.id == a.theme,
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Check {
        label: "Bright".into(),
        on: a.bright,
        field: Field::Bright,
    });
    rows.push(Row::Note(
        "Louder colours: red bars, badge titles, heavy focus borders.".into(),
    ));
    rows.push(Row::Note(
        "Icons, cursors and the boot splash are bright either way.".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "APPLY TO".into(),
        "apps set to their System theme follow these colors".into(),
    ));
    for app in config::THEMEABLE_APPS {
        rows.push(Row::Check {
            label: app.to_string(),
            on: a.apply_to.iter().any(|x| x == app),
            field: Field::ApplyTo(app),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "WALLPAPER".into(),
        "Enter choose · ←→ next image · Del none".into(),
    ));
    let d = &ctx.cfg.desktop;
    rows.push(Row::Choice {
        label: "Image".into(),
        value: wallpaper_label(&d.wallpaper),
        field: Field::Wallpaper,
    });
    rows.push(Row::Choice {
        label: "Fit".into(),
        value: d.fit.label().into(),
        field: Field::WallpaperFit,
    });
    rows.push(Row::Note(
        "PNG, JPEG, WebP or SVG. Keep your own in ~/Pictures/Wallpapers,".into(),
    ));
    rows.push(Row::Note(
        "or type a path in the list. Uncovered space shows the theme colour.".into(),
    ));
    rows.push(Row::Check {
        label: "Motion for live wallpapers".into(),
        on: d.motion,
        field: Field::WallpaperMotion,
    });
    rows.push(Row::Note(
        "Spiral turns, Descent falls, Signal scans. Holds still on battery".into(),
    ));
    rows.push(Row::Note("and while the screen is locked.".into()));
    rows.push(Row::Choice {
        label: "Frame rate".into(),
        value: d.motion_rate.label().into(),
        field: Field::MotionRate,
    });
    rows.push(Row::Note(
        "Half uses about half the processor time; Signal goes from 30 to 15.".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Head("WINDOW TITLEBAR".into(), "←→ change".into()));
    let a = &ctx.cfg.appearance;
    rows.push(Row::Choice {
        label: "Titlebar".into(),
        value: a.titlebar.label().into(),
        field: Field::Titlebar,
    });
    rows.push(Row::Choice {
        label: "Colours".into(),
        value: a.titlebar_colours.label().into(),
        field: Field::TitlebarColours,
    });
    rows.push(Row::Note(
        "Follow the theme. With the titlebar off: Super+Q closes, Super+M".into(),
    ));
    rows.push(Row::Note("maximises, Super+drag moves. Pinnacle session only.".into()));
    rows.push(Row::Blank);
    rows.push(Row::Head("MARK".into(), "←→ next mark".into()));
    if let Some(g) = ctx.marks {
        mark_tiles(&mut rows, g, &ctx.cfg.appearance.mark);
        rows.push(Row::Blank);
    }
    rows.push(Row::Choice {
        label: "Mark".into(),
        value: mark_label(&ctx.cfg.appearance.mark),
        field: Field::Mark,
    });
    rows.push(Row::Note(
        "Shown on the dock's corner block and atop the step menu. Boot, the".into(),
    ));
    rows.push(Row::Note(
        "login screen and About always show the official mark, Origin.".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Note(
        "The desktop, dock, step menu, window frames and Settings change at".into(),
    ));
    rows.push(Row::Note(
        "once. GTK and Qt apps and the login screen stay Entropy for now.".into(),
    ));
    rows
}

pub fn keyboard(ctx: &Ctx) -> Vec<Row> {
    vec![
        Row::Blank,
        Row::Head(
            "ON-SCREEN KEYBOARD".into(),
            "Space toggle · ^S apply".into(),
        ),
        Row::Blank,
        Row::Check {
            label: "Keep a keyboard button in the corner".into(),
            on: ctx.cfg.keyboard.button,
            field: Field::KeyboardButton,
        },
        Row::Note("Off: hiding the keyboard removes it. Open it again from the step".into()),
        Row::Note("menu (Keyboard) or with Mod+Ctrl+K. The login screen always has".into()),
        Row::Note("the button.".into()),
    ]
}

/// Settings › Controller. `layout` is the one shown; `recording` the
/// shortcut waiting for a new combination.
pub fn controller(
    ctx: &Ctx,
    pads: &[entropy_shell::controller::Pad],
    layout: entropy_shell::controller::Layout,
    recording: Option<usize>,
) -> Vec<Row> {
    use entropy_shell::controller::Action;
    let c = &ctx.cfg.controller;
    let mut rows = vec![
        Row::Blank,
        Row::Head("CONTROLLER".into(), String::new()),
        Row::Blank,
        Row::Check {
            label: "Guide shortcuts".into(),
            on: c.enabled,
            field: Field::PadEnabled,
        },
        Row::Blank,
    ];
    if !c.enabled {
        rows.push(Row::Note("Off: Entropy_OS leaves controllers alone, so each works as it".into()));
        rows.push(Row::Note("does on its own (a Steam Controller's trackpad moves the mouse).".into()));
        return rows;
    }
    if pads.is_empty() {
        rows.push(Row::Info(
            "Connected".into(),
            "none (connect one by USB or Bluetooth)".into(),
        ));
    }
    for p in pads {
        let mut how = vec![];
        if !p.connection.is_empty() {
            how.push(p.connection.clone());
        }
        if let Some(b) = p.battery {
            how.push(format!("battery {b}%"));
        }
        rows.push(Row::Info(
            "Connected".into(),
            format!("{}   {}", p.name, how.join(" · ")),
        ));
    }
    rows.push(Row::Choice {
        label: "Layout".into(),
        value: layout.title().into(),
        field: Field::PadLayout,
    });
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "GUIDE SHORTCUTS".into(),
        format!("hold {}, press the button", layout.guide()),
    ));
    rows.push(Row::Blank);
    for (i, a) in Action::ALL.into_iter().enumerate() {
        let combo = if recording == Some(i) {
            format!("press {} + a button…  (Esc: cancel)", layout.guide())
        } else {
            match c.button(layout, a) {
                Some(b) => format!("{} + {}", layout.guide(), layout.label(&b)),
                None => "off".into(),
            }
        };
        rows.push(Row::Item {
            glyph: String::new(),
            name: a.title().into(),
            kind: combo,
            note: String::new(),
            field: Field::PadAction(i),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Check {
        label: "Shortcuts work in full-screen games".into(),
        on: c.in_fullscreen,
        field: Field::PadFullscreen,
    });
    rows.push(Row::Check {
        label: "Rumble when a shortcut runs".into(),
        on: c.rumble,
        field: Field::PadRumble,
    });
    rows.push(Row::Blank);
    rows.push(Row::Note("Enter: press a new combination · Del: off · r: reset this layout".into()));
    rows.push(Row::Note("While play_killer is open it has the controllers to itself.".into()));
    if layout == entropy_shell::controller::Layout::Steam {
        rows.push(Row::Note("Without Steam running, a Steam Controller's trackpad mouse is off".into()));
        rows.push(Row::Note("while these shortcuts are listening.".into()));
    }
    rows
}

pub fn workspaces(ctx: &Ctx) -> Vec<Row> {
    let names = &ctx.cfg.workspaces.names;
    let mut rows = vec![
        Row::Blank,
        Row::Head(
            "WORKSPACES".into(),
            "Enter rename · a add · Del remove · Shift+↑↓ move".into(),
        ),
        Row::Blank,
        Row::Choice {
            label: "Count".into(),
            value: names.len().to_string(),
            field: Field::WsCount,
        },
        Row::Note("Switch with Super+1…9, or click a square in the dock's workspace block.".into()),
        Row::Blank,
    ];
    for (i, n) in names.iter().enumerate() {
        let key = if i < 9 {
            format!("Super+{}", i + 1)
        } else {
            String::new()
        };
        rows.push(Row::Item {
            glyph: (i + 1).to_string(),
            name: n.clone(),
            kind: String::new(),
            note: key,
            field: Field::WsName(i),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Note(
        "Names and count apply at the next login, in Pinnacle and niri.".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "LAYOUT AND WALLPAPER".into(),
        "←→ change · Enter pick · Del desktop's".into(),
    ));
    rows.push(Row::Blank);
    let ws = &ctx.cfg.workspaces;
    for i in 0..names.len() {
        rows.push(Row::Choice {
            label: format!("{} layout", i + 1),
            value: entropy_shell::workspace::layout(ws.layout(i))
                .map_or("", |l| l.name)
                .to_string(),
            field: Field::WsLayout(i),
        });
        rows.push(Row::Choice {
            label: format!("{} wallpaper", i + 1),
            value: ws
                .wallpapers
                .get(i)
                .filter(|w| !w.trim().is_empty())
                .map_or("Same as desktop".into(), |w| wallpaper_label(w)),
            field: Field::WsWallpaper(i),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Note(
        "Each workspace starts in its layout; Super+. and Super+, change it,".into(),
    ));
    rows.push(Row::Note(
        "and the change is remembered. Changing one here resets that memory.".into(),
    ));
    rows.push(Row::Note("Layouts are Pinnacle's; niri tiles in columns.".into()));
    rows
}

pub fn browsers<'a>(ctx: &Ctx<'a>) -> Vec<&'a App> {
    ctx.apps
        .values()
        .filter(|a| a.categories.iter().any(|c| c == "WebBrowser"))
        .collect()
}

/// Terminal commands we know how to run Settings in, if installed.
pub const TERMINALS: &[&str] = &["ghostty", "alacritty", "foot", "kitty", "wezterm"];

pub fn installed_terminals(ctx: &Ctx) -> Vec<String> {
    let mut out: Vec<String> = TERMINALS
        .iter()
        .filter(|t| {
            ctx.apps.values().any(|a| {
                a.exec
                    .split_whitespace()
                    .next()
                    .and_then(|e| e.rsplit('/').next())
                    == Some(**t)
            })
        })
        .map(|t| t.to_string())
        .collect();
    if !out.contains(&ctx.cfg.apps.terminal) {
        out.insert(0, ctx.cfg.apps.terminal.clone());
    }
    out
}

pub fn default_apps(ctx: &Ctx) -> Vec<Row> {
    let mut rows = vec![
        Row::Blank,
        Row::Head("WEB BROWSER".into(), "Enter choose · ^S apply".into()),
        Row::Blank,
    ];
    let list = browsers(ctx);
    if list.is_empty() {
        rows.push(Row::Note("No web browser is installed.".into()));
    }
    for a in list {
        rows.push(Row::Check {
            label: a.name.clone(),
            on: ctx.browser == Some(a.id.as_str()),
            field: Field::Browser(a.id.clone()),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "TERMINAL".into(),
        "the Terminal step, dock block and Settings use it".into(),
    ));
    rows.push(Row::Blank);
    for t in installed_terminals(ctx) {
        rows.push(Row::Check {
            label: t.clone(),
            on: ctx.cfg.apps.terminal == t,
            field: Field::Terminal(t),
        });
    }
    rows
}

pub fn about() -> Vec<Row> {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| {
        os.lines()
            .find_map(|l| l.strip_prefix(&format!("{k}=")))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_default()
    };
    let read = |p: &str| {
        std::fs::read_to_string(p)
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let generation = std::fs::read_link("/nix/var/nix/profiles/system")
        .ok()
        .and_then(|p| p.to_string_lossy().split('-').nth(1).map(String::from))
        .unwrap_or_default();
    let mem = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|m| {
            m.lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|k| k.parse::<u64>().ok())
        })
        .map(|k| format!("{:.1} GiB", k as f64 / 1024.0 / 1024.0))
        .unwrap_or_default();
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|c| {
            c.lines().find_map(|l| {
                l.strip_prefix("model name")
                    .map(|v| v.trim_start_matches([' ', '\t', ':']).to_string())
            })
        })
        .unwrap_or_default();
    vec![
        Row::Blank,
        Row::Head("THIS COMPUTER".into(), String::new()),
        Row::Blank,
        Row::Info(
            "System".into(),
            format!(
                "Entropy_OS on {}",
                if get("PRETTY_NAME").is_empty() {
                    "Linux".into()
                } else {
                    get("PRETTY_NAME")
                }
            ),
        ),
        Row::Info("Generation".into(), generation),
        Row::Info("Kernel".into(), read("/proc/sys/kernel/osrelease")),
        Row::Info("Computer".into(), read("/proc/sys/kernel/hostname")),
        Row::Info("Processor".into(), cpu),
        Row::Info("Memory".into(), mem),
        Row::Info(
            "Session".into(),
            std::env::var("ENTROPY_SESSION").unwrap_or_else(|_| "—".into()),
        ),
    ]
}

pub fn unbuilt(label: &str) -> Vec<Row> {
    vec![
        Row::Blank,
        Row::Head(label.to_uppercase(), String::new()),
        Row::Blank,
        Row::Note("Not built yet. It is on the list in docs/software-checklist.md.".into()),
    ]
}

/// A mark's name, with "official" after Origin.
pub fn mark_label(id: &str) -> String {
    let name = config::MARKS
        .iter()
        .find(|(m, _)| *m == id)
        .map_or(id, |(_, n)| n);
    if id == config::OFFICIAL_MARK {
        format!("{name} · official")
    } else {
        name.to_string()
    }
}

/// How a wallpaper path is shown: the file name, or "None".
pub fn wallpaper_label(path: &str) -> String {
    let p = path.trim();
    if p.is_empty() {
        return "None (theme colour)".into();
    }
    config::wallpaper_display_name(std::path::Path::new(&expand_tilde(p)))
}

/// `path` with the home folder written as `~`.
pub fn tilde(path: &std::path::Path) -> String {
    let s = path.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && s.starts_with(&format!("{h}/")) => format!("~{}", &s[h.len()..]),
        _ => s,
    }
}

/// `~/x` → `$HOME/x`.
pub fn expand_tilde(path: &str) -> String {
    match (path.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(h)) => format!("{h}/{rest}"),
        _ => path.to_string(),
    }
}

/// Whether a typed wallpaper path names an image file.
pub fn wallpaper_path_ok(path: &str) -> bool {
    let cfg = config::DesktopConfig {
        wallpaper: path.into(),
        ..Default::default()
    };
    cfg.wallpaper_path().is_some_and(|p| {
        p.is_file()
            && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                config::WALLPAPER_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())
            })
    })
}

/// Wallpaper choices for the picker: (path, label), "None" first, then the
/// live ones, then the rest, each in the order found.
pub fn wallpaper_candidates() -> Vec<(String, String)> {
    let mut out = vec![(String::new(), "None (theme colour only)".into())];
    let (live, still): (Vec<_>, Vec<_>) = config::find_wallpapers()
        .into_iter()
        .partition(|p| config::wallpaper_is_live(p));
    for p in live.into_iter().chain(still) {
        out.push((tilde(&p), config::wallpaper_display_name(&p)));
    }
    out
}

/// Cycles a choice field one step left or right.
pub fn cycle(cfg: &mut ShellConfig, field: &Field, dir: i32) {
    match *field {
        Field::Idle(f) => return crate::sys::power::cycle(&mut cfg.power, f, dir),
        Field::Night(f) => return crate::sys::display::cycle_night(&mut cfg.night, f, dir),
        _ => {}
    }
    fn step<T: Copy + PartialEq>(all: &[T], cur: T, dir: i32) -> T {
        let i = all.iter().position(|x| *x == cur).unwrap_or(0) as i32;
        all[(i + dir).rem_euclid(all.len() as i32) as usize]
    }
    let d = &mut cfg.dock;
    match field {
        Field::DockPlacement => d.placement = step(&Placement::ALL, d.placement, dir),
        Field::DockLayer => d.layer = step(&[DockLayer::Under, DockLayer::Above], d.layer, dir),
        Field::MenuOpen => cfg.menu.open_on_hover = !cfg.menu.open_on_hover,
        Field::DockBlock => d.block = step(&[40, 48, 56, 64, 72], d.block, dir),
        Field::DockMargin => d.margin = step(&[0, 2, 4, 6, 8, 12, 16], d.margin, dir),
        Field::WallpaperFit => cfg.desktop.fit = step(&Fit::ALL, cfg.desktop.fit, dir),
        Field::Titlebar => {
            cfg.appearance.titlebar = step(&config::Titlebar::ALL, cfg.appearance.titlebar, dir)
        }
        Field::TitlebarColours => {
            cfg.appearance.titlebar_colours =
                step(&config::TitlebarColours::ALL, cfg.appearance.titlebar_colours, dir)
        }
        Field::MotionRate => {
            cfg.desktop.motion_rate = step(&config::MotionRate::ALL, cfg.desktop.motion_rate, dir)
        }
        Field::Mark => {
            let ids: Vec<&str> = config::MARKS.iter().map(|(m, _)| *m).collect();
            let cur = ids
                .iter()
                .copied()
                .find(|m| *m == cfg.appearance.mark)
                .unwrap_or(config::OFFICIAL_MARK);
            cfg.appearance.mark = step(&ids, cur, dir).to_string();
        }
        Field::Wallpaper => {
            let all: Vec<String> = wallpaper_candidates().into_iter().map(|c| c.0).collect();
            let cur = all
                .iter()
                .position(|p| *p == cfg.desktop.wallpaper)
                .unwrap_or(0) as i32;
            cfg.desktop.wallpaper = all[(cur + dir).rem_euclid(all.len() as i32) as usize].clone();
        }
        Field::WsCount => {
            let n = cfg.workspaces.names.len();
            if dir > 0 && n < 9 {
                cfg.workspaces.names.push((n + 1).to_string());
            } else if dir < 0 && n > 1 {
                cfg.workspaces.remove(n - 1);
            }
        }
        &Field::WsLayout(i) => {
            let keys: Vec<&str> = entropy_shell::workspace::LAYOUTS.iter().map(|l| l.key).collect();
            let next = step(&keys, cfg.workspaces.layout(i), dir);
            cfg.workspaces.set_layout(i, next);
        }
        &Field::WsWallpaper(i) => {
            let all: Vec<String> = wallpaper_candidates().into_iter().map(|c| c.0).collect();
            let cur = cfg.workspaces.wallpapers.get(i).cloned().unwrap_or_default();
            let at = all.iter().position(|p| *p == cur).unwrap_or(0) as i32;
            let next = all[(at + dir).rem_euclid(all.len() as i32) as usize].clone();
            cfg.workspaces.set_wallpaper(i, &next);
        }
        _ => {}
    }
}

/// Enter / Space on a row.
pub fn toggle(cfg: &mut ShellConfig, field: &Field) {
    match field {
        Field::DockEnabled => cfg.dock.enabled = !cfg.dock.enabled,
        Field::MenuStatus => cfg.menu.status = !cfg.menu.status,
        Field::MenuRightClick => cfg.menu.right_click = !cfg.menu.right_click,
        Field::ConfirmSession => cfg.menu.confirm_session = !cfg.menu.confirm_session,
        Field::KeyboardButton => cfg.keyboard.button = !cfg.keyboard.button,
        Field::WallpaperMotion => cfg.desktop.motion = !cfg.desktop.motion,
        Field::Bright => cfg.appearance.bright = !cfg.appearance.bright,
        Field::SettingsCat(id) => {
            let s = &mut cfg.menu.settings;
            if s.iter().any(|x| x == id) {
                s.retain(|x| x != id);
            } else {
                // Keep the standard order.
                s.push(id.to_string());
                let pos = |x: &String| {
                    config::SETTINGS_PAGES
                        .iter()
                        .position(|p| p.0 == x)
                        .unwrap_or(usize::MAX)
                };
                s.sort_by_key(pos);
            }
        }
        Field::ApplyTo(app) => {
            let l = &mut cfg.appearance.apply_to;
            if l.iter().any(|x| x == app) {
                l.retain(|x| x != app);
            } else {
                l.push(app.to_string());
            }
        }
        Field::Terminal(t) => cfg.apps.terminal = t.clone(),
        Field::Idle(IdleField::LockBeforeSleep) => {
            cfg.power.lock_before_sleep = !cfg.power.lock_before_sleep
        }
        Field::Night(NightField::Enabled) => cfg.night.enabled = !cfg.night.enabled,
        Field::PadEnabled => cfg.controller.enabled = !cfg.controller.enabled,
        Field::PadFullscreen => cfg.controller.in_fullscreen = !cfg.controller.in_fullscreen,
        Field::PadRumble => cfg.controller.rumble = !cfg.controller.rumble,
        _ => {}
    }
}

/// The list a field belongs to, for add / remove / move.
pub fn list_mut<'a>(
    cfg: &'a mut ShellConfig,
    field: &Field,
) -> Option<(&'a mut Vec<String>, usize)> {
    Some(match *field {
        Field::DockItem(true, i) => (&mut cfg.dock.side, i),
        Field::DockItem(false, i) => (&mut cfg.dock.blocks, i),
        Field::MenuItem(i) => (&mut cfg.menu.items, i),
        Field::Favorite(i) => (&mut cfg.favorites.apps, i),
        Field::WsName(i) => (&mut cfg.workspaces.names, i),
        _ => return None,
    })
}

/// Candidates for "a add" on a page: (id, label).
pub fn add_candidates(ctx: &Ctx, page: &str) -> Vec<(String, String)> {
    let apps = || ctx.apps.values().map(|a| (a.id.clone(), a.name.clone()));
    let mut out: Vec<(String, String)> = match page {
        "dock" => config::DOCK_BUILTINS
            .iter()
            .filter(|(id, _)| !ctx.cfg.in_dock(id))
            .map(|(id, l)| (id.to_string(), l.to_string()))
            .chain(apps().filter(|(id, _)| !ctx.cfg.in_dock(id)))
            .collect(),
        "menu" => config::BUILTIN_STEPS
            .iter()
            .filter(|(id, _)| !ctx.cfg.menu.items.iter().any(|x| x == id))
            .map(|(id, l)| (id.to_string(), l.to_string()))
            .chain(apps().filter(|(id, _)| !ctx.cfg.menu.items.contains(id)))
            .collect(),
        "favorites" => apps()
            .filter(|(id, _)| !ctx.cfg.favorites.apps.contains(id))
            .collect(),
        _ => Vec::new(),
    };
    out.dedup();
    out
}

/// The marks as framed tiles, the current one in the accent, with blank
/// space inside each frame for its drawing (see `graphics`).
fn mark_tiles(rows: &mut Vec<Row>, g: MarkGrid, current: &str) {
    const INDENT: u16 = 3;
    let inner = (g.tile - 2) as usize;
    let all: Vec<usize> = (0..config::MARKS.len()).collect();
    for chunk in all.chunks(g.per_row) {
        let line = |edge: &dyn Fn(usize) -> String, name: bool| -> Vec<(String, Tone)> {
            let mut spans = vec![(" ".repeat(INDENT as usize), Tone::Muted)];
            for &m in chunk {
                let (id, label) = config::MARKS[m];
                let on = id == current;
                let frame = if on { Tone::Accent } else { Tone::Faint };
                if name {
                    spans.push(("│".into(), frame));
                    spans.push((
                        format!("{label:^inner$}"),
                        if on { Tone::Text } else { Tone::Muted },
                    ));
                    spans.push(("│ ".into(), frame));
                } else {
                    spans.push((edge(inner) + " ", frame));
                }
            }
            spans
        };
        rows.push(Row::Art(line(&|w| format!("┌{}┐", "─".repeat(w)), false)));
        for r in 0..g.rows {
            let places = if r == 0 {
                chunk
                    .iter()
                    .enumerate()
                    .map(|(j, &m)| {
                        (
                            m,
                            INDENT + j as u16 * (g.tile + 1) + 1 + (g.tile - 2 - g.cols) / 2,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            rows.push(Row::Pics {
                spans: line(&|w| format!("│{}│", " ".repeat(w)), false),
                places,
                cols: g.cols,
                rows: g.rows,
            });
        }
        rows.push(Row::Art(line(&|_| String::new(), true)));
        rows.push(Row::Art(line(&|w| format!("└{}┘", "─".repeat(w)), false)));
    }
}
