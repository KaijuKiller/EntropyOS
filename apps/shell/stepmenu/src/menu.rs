//! What the menus contain, independent of drawing: the main menu, its
//! submenus and the right-click actions, built from shell.toml and the
//! installed apps.

use std::collections::BTreeMap;

use entropy_shell::{
    config::{self, ShellConfig},
    desktop::{self, App},
};

#[derive(Clone, Debug)]
pub enum Icon {
    None,
    Glyph(char),
    App(String),
}

#[derive(Clone, Debug)]
pub enum Sub {
    Favorites,
    Applications,
    Group(String),
    Settings,
    Session,
    /// "Reboot?" with No / Yes.
    Confirm(&'static str, Box<Act>),
}

impl Sub {
    /// The name a torn-off step goes by (`--panel`, shell.toml); None for
    /// steps that can't be torn off (confirmations).
    pub fn spec(&self) -> Option<String> {
        Some(match self {
            Sub::Favorites => "favorites".into(),
            Sub::Applications => "applications".into(),
            Sub::Group(g) => format!("group:{g}"),
            Sub::Settings => "settings".into(),
            Sub::Session => "session".into(),
            Sub::Confirm(..) => return None,
        })
    }
}

/// A step by its spec: None for the main menu, Some for a submenu.
pub fn parse_spec(spec: &str) -> Option<Option<Sub>> {
    Some(match spec {
        "main" => None,
        "favorites" => Some(Sub::Favorites),
        "applications" => Some(Sub::Applications),
        "settings" => Some(Sub::Settings),
        "session" => Some(Sub::Session),
        _ => Some(Sub::Group(spec.strip_prefix("group:")?.to_string())),
    })
}

/// The title on a step's strip.
pub fn spec_title(spec: &str) -> String {
    match spec {
        "main" => "Entropy".into(),
        "favorites" => "Favorites".into(),
        "applications" => "Applications".into(),
        "settings" => "Settings".into(),
        "session" => "Session".into(),
        _ => spec.strip_prefix("group:").unwrap_or(spec).to_string(),
    }
}

#[derive(Clone, Debug)]
pub enum Act {
    Sub(Sub),
    Run(String),
    App(App),
    Settings(String),
    Lock,
    LogOut,
    Suspend,
    Reboot,
    PowerOff,
    /// "No" in a confirmation: close that step.
    Back,
    ToggleFavorite(String),
    ToggleDock(String),
    ToggleMainMenu(String),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub icon: Icon,
    pub label: String,
    pub act: Act,
    pub muted: bool,
}

impl Item {
    fn new(icon: Icon, label: impl Into<String>, act: Act) -> Self {
        Self {
            icon,
            label: label.into(),
            act,
            muted: false,
        }
    }

    fn muted(mut self) -> Self {
        self.muted = true;
        self
    }

    pub fn opens_step(&self) -> bool {
        matches!(self.act, Act::Sub(_))
    }

    /// The app this row launches, for the right-click menu.
    pub fn app(&self) -> Option<&App> {
        match &self.act {
            Act::App(a) => Some(a),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Row {
    Item(Item),
    Sep,
    Head(String),
    /// Status text; `first` is drawn brighter and with more space above.
    Status {
        text: String,
        first: bool,
        last: bool,
    },
}

pub struct Catalog {
    pub cfg: ShellConfig,
    pub apps: BTreeMap<String, App>,
}

fn app_item(a: &App) -> Item {
    let icon = a.icon.clone().map(Icon::App).unwrap_or(Icon::Glyph('•'));
    Item::new(icon, a.name.clone(), Act::App(a.clone()))
}

fn step_icon(id: &str) -> char {
    match id {
        "favorites" => '♦',
        "applications" => '■',
        "terminal" => '>',
        "browser" => '●',
        "files" => '⌂',
        "settings" => '≡',
        "screenshot" => '#',
        "keyboard" => '…',
        "session" => '○',
        _ => '•',
    }
}

pub fn settings_icon(id: &str) -> char {
    match id {
        "appearance" => '●',
        "dock" => '■',
        "menu" => '≡',
        "workspaces" => '#',
        "default-apps" => '→',
        "keyboard" => '¶',
        "users" => '@',
        "display" => '►',
        "sound" => '♪',
        "network" => '↑',
        "bluetooth" => '•',
        "power" => '○',
        "memory" => '≈',
        "updates" => '↓',
        "about" => '+',
        _ => '•',
    }
}

/// Which separator group a main-menu step belongs to, so a line goes
/// between groups as in the mockup.
fn group(id: &str) -> u8 {
    match id {
        "favorites" | "applications" => 0,
        "settings" | "session" => 2,
        _ => 1,
    }
}

impl Catalog {
    pub fn load() -> Self {
        Self {
            cfg: ShellConfig::load(),
            apps: desktop::all_apps(),
        }
    }

    fn resolve(&self, id: &str) -> Option<App> {
        self.apps.get(id).cloned().or_else(|| desktop::find(id))
    }

    pub fn main(&self, status: bool) -> Vec<Row> {
        let mut rows = Vec::new();
        if status && self.cfg.menu.status {
            use entropy_shell::status;
            // Each is a command (date, nmcli, wpctl): run them side by side,
            // so the menu waits for the slowest, not all of them in turn.
            let ((time, date), network, volume) = std::thread::scope(|s| {
                let net = s.spawn(status::network);
                let vol = s.spawn(status::volume);
                let clock = status::clock();
                (clock, net.join().ok().flatten(), vol.join().ok().flatten())
            });
            let mut lines = vec![format!("{time} · {date}")];
            let second: Vec<String> = [network, status::battery()].into_iter().flatten().collect();
            if !second.is_empty() {
                lines.push(second.join(" · "));
            }
            if let Some(v) = volume {
                lines.push(v);
            }
            let n = lines.len();
            for (i, text) in lines.into_iter().enumerate() {
                rows.push(Row::Status {
                    text,
                    first: i == 0,
                    last: i + 1 == n,
                });
            }
            rows.push(Row::Sep);
        }
        let mut last_group = None;
        for id in &self.cfg.menu.items {
            let item = if let Some((_, label)) = config::BUILTIN_STEPS.iter().find(|(b, _)| b == id)
            {
                let act = match id.as_str() {
                    "favorites" => Act::Sub(Sub::Favorites),
                    "applications" => Act::Sub(Sub::Applications),
                    "settings" => Act::Sub(Sub::Settings),
                    "session" => Act::Sub(Sub::Session),
                    other => match desktop::builtin_command(other) {
                        Some(cmd) => Act::Run(cmd),
                        None => continue,
                    },
                };
                Item::new(Icon::Glyph(step_icon(id)), *label, act)
            } else if let Some(a) = self.resolve(id) {
                app_item(&a)
            } else {
                continue;
            };
            let g = group(id);
            if last_group.is_some_and(|l| l != g) {
                rows.push(Row::Sep);
            }
            last_group = Some(g);
            rows.push(Row::Item(item));
        }
        rows
    }

    /// The rows of a step named by its spec (see [`parse_spec`]).
    pub fn step(&self, spec: &str) -> Option<Vec<Row>> {
        Some(match parse_spec(spec)? {
            None => self.main(true),
            Some(sub) => self.sub(&sub),
        })
    }

    pub fn sub(&self, sub: &Sub) -> Vec<Row> {
        match sub {
            Sub::Favorites => {
                let mut rows: Vec<Row> = self
                    .cfg
                    .favorites
                    .apps
                    .iter()
                    .filter_map(|id| self.resolve(id))
                    .map(|a| Row::Item(app_item(&a)))
                    .collect();
                if rows.is_empty() {
                    rows.push(Row::Head("Right-click an app to add it".into()));
                }
                rows.push(Row::Sep);
                rows.push(Row::Item(
                    Item::new(
                        Icon::Glyph('+'),
                        "Edit favorites…",
                        Act::Settings("menu".into()),
                    )
                    .muted(),
                ));
                rows
            }
            Sub::Applications => {
                let mut groups: Vec<&str> = Vec::new();
                for a in self.apps.values() {
                    let g = a.group();
                    if !groups.contains(&g) {
                        groups.push(g);
                    }
                }
                let order = |g: &str| {
                    desktop::GROUPS
                        .iter()
                        .position(|(t, _)| *t == g)
                        .unwrap_or(desktop::GROUPS.len())
                };
                groups.sort_by_key(|g| order(g));
                groups
                    .into_iter()
                    .map(|g| {
                        Row::Item(Item::new(
                            Icon::None,
                            g,
                            Act::Sub(Sub::Group(g.to_string())),
                        ))
                    })
                    .collect()
            }
            Sub::Group(g) => {
                let mut apps: Vec<&App> = self.apps.values().filter(|a| a.group() == g).collect();
                apps.sort_by_key(|a| a.name.to_lowercase());
                apps.into_iter().map(|a| Row::Item(app_item(a))).collect()
            }
            Sub::Settings => {
                let mut rows = vec![Row::Head("Settings".into())];
                let mut last_built = None;
                for id in &self.cfg.menu.settings {
                    let Some((_, label, built)) = config::SETTINGS_PAGES.iter().find(|p| p.0 == id)
                    else {
                        continue;
                    };
                    if last_built.is_some_and(|b| b != *built) {
                        rows.push(Row::Sep);
                    }
                    last_built = Some(*built);
                    rows.push(Row::Item(Item::new(
                        Icon::Glyph(settings_icon(id)),
                        *label,
                        Act::Settings(id.clone()),
                    )));
                }
                rows.push(Row::Sep);
                rows.push(Row::Item(
                    Item::new(
                        Icon::Glyph('+'),
                        "Customize this menu…",
                        Act::Settings("menu".into()),
                    )
                    .muted(),
                ));
                rows
            }
            Sub::Session => {
                // "Are you sure?" only when asked for (Settings › Step menu).
                let ask = self.cfg.menu.confirm_session;
                let act = |what: &'static str, act: Act| {
                    if ask {
                        Act::Sub(Sub::Confirm(what, Box::new(act)))
                    } else {
                        act
                    }
                };
                vec![
                    Row::Item(Item::new(Icon::None, "Lock", Act::Lock)),
                    Row::Item(Item::new(Icon::None, "Log out", act("Log out", Act::LogOut))),
                    Row::Item(Item::new(Icon::None, "Suspend", Act::Suspend)),
                    Row::Sep,
                    Row::Item(Item::new(Icon::None, "Reboot", act("Reboot", Act::Reboot))),
                    Row::Item(Item::new(Icon::None, "Power off", act("Power off", Act::PowerOff))),
                ]
            }
            Sub::Confirm(what, act) => vec![
                Row::Head(format!("{what}?")),
                Row::Item(Item::new(Icon::None, "No", Act::Back)),
                Row::Item(Item::new(
                    Icon::None,
                    format!("Yes, {}", what.to_lowercase()),
                    (**act).clone(),
                )),
            ],
        }
    }

    /// The right-click menu for an app.
    pub fn context(&self, app: &App) -> Vec<Row> {
        let id = &app.id;
        let fav = self.cfg.favorites.apps.contains(id);
        let dock = self.cfg.in_dock(id);
        let main = self.cfg.menu.items.contains(id);
        vec![
            Row::Head(app.name.clone()),
            Row::Item(Item::new(Icon::Glyph('►'), "Open", Act::App(app.clone()))),
            Row::Sep,
            Row::Item(Item::new(
                Icon::Glyph('♦'),
                if fav {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                },
                Act::ToggleFavorite(id.clone()),
            )),
            Row::Item(Item::new(
                Icon::Glyph('■'),
                if dock {
                    "Remove from the Dock"
                } else {
                    "Add a block to the Dock"
                },
                Act::ToggleDock(id.clone()),
            )),
            Row::Item(Item::new(
                Icon::Glyph('+'),
                if main {
                    "Remove from the main menu"
                } else {
                    "Add to the main menu"
                },
                Act::ToggleMainMenu(id.clone()),
            )),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_round_trip() {
        for sub in [
            Sub::Favorites,
            Sub::Applications,
            Sub::Group("System".into()),
            Sub::Settings,
            Sub::Session,
        ] {
            let spec = sub.spec().unwrap();
            let back = parse_spec(&spec).unwrap().unwrap();
            assert_eq!(back.spec().as_deref(), Some(spec.as_str()));
        }
        assert!(matches!(parse_spec("main"), Some(None)));
        assert!(parse_spec("bogus").is_none());
        assert_eq!(spec_title("group:System"), "System");
        assert_eq!(spec_title("main"), "Entropy");
    }
}
