//! Controller shortcuts (Settings › Controller): hold Guide and press another
//! button to run a desktop action. entropy-pad does the listening; this is the
//! part Settings and entropy-pad share: the layouts, the button names each
//! layout prints, the actions and their defaults, and the files entropy-pad
//! keeps in `$XDG_RUNTIME_DIR/entropy/`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A family of controllers with its own button names and defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The Steam Controller (2026) and the Steam Deck: L4/R4/L5/R5 on the back.
    Steam,
    /// DualSense, DualSense Edge and DualShock 4.
    PlayStation,
    /// Xbox and everything else SDL knows.
    Other,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::Steam, Layout::PlayStation, Layout::Other];

    pub fn id(self) -> &'static str {
        match self {
            Layout::Steam => "steam",
            Layout::PlayStation => "playstation",
            Layout::Other => "other",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Layout::Steam => "Steam Controller",
            Layout::PlayStation => "DualSense / DualShock 4",
            Layout::Other => "Xbox and others",
        }
    }

    pub fn from_id(id: &str) -> Option<Layout> {
        Layout::ALL.into_iter().find(|l| l.id() == id)
    }

    /// The button's name as printed on this kind of controller.
    pub fn label(self, button: &str) -> String {
        use Layout::*;
        let s = match (self, button) {
            (_, "up") => "Up",
            (_, "down") => "Down",
            (_, "left") => "Left",
            (_, "right") => "Right",
            (PlayStation, "south") => "✕",
            (PlayStation, "east") => "○",
            (PlayStation, "west") => "□",
            (PlayStation, "north") => "△",
            (_, "south") => "A",
            (_, "east") => "B",
            (_, "west") => "X",
            (_, "north") => "Y",
            (Other, "lb") => "LB",
            (Other, "rb") => "RB",
            (_, "lb") => "L1",
            (_, "rb") => "R1",
            (Other, "l3") => "LS",
            (Other, "r3") => "RS",
            (_, "l3") => "L3",
            (_, "r3") => "R3",
            (PlayStation, "start") => "Options",
            (PlayStation, "back") => "Create",
            (Other, "start") => "Menu",
            (Other, "back") => "View",
            (Steam, "start") => "☰",
            (Steam, "back") => "⧉",
            (PlayStation, "misc") => "Mute",
            (Steam, "misc") => "…",
            (_, "misc") => "Share",
            (PlayStation, "l4") => "Edge LB",
            (PlayStation, "r4") => "Edge RB",
            (PlayStation, "l5") => "Edge left Fn",
            (PlayStation, "r5") => "Edge right Fn",
            (Other, "l4") => "P3",
            (Other, "r4") => "P1",
            (Other, "l5") => "P4",
            (Other, "r5") => "P2",
            (_, "l4") => "L4",
            (_, "r4") => "R4",
            (_, "l5") => "L5",
            (_, "r5") => "R5",
            (Steam, "rpad") => "right trackpad click",
            (_, "rpad") => "right pad click",
            (Steam, "touchpad") => "left trackpad click",
            (_, "touchpad") => "touchpad click",
            (_, other) => other,
        };
        s.to_string()
    }

    /// Guide's name on this kind of controller.
    pub fn guide(self) -> &'static str {
        match self {
            Layout::Steam => "Steam",
            Layout::PlayStation => "PS",
            Layout::Other => "Guide",
        }
    }
}

/// Buttons a shortcut can use with Guide, by their layout-neutral names.
/// Up/Down/Left/Right are the d-pad or the left stick.
pub const BUTTONS: &[&str] = &[
    "up", "down", "left", "right", "south", "east", "west", "north", "lb", "rb", "l3", "r3",
    "start", "back", "misc", "l4", "r4", "l5", "r5", "rpad", "touchpad",
];

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    VolumeUp,
    VolumeDown,
    Mute,
    PrevWorkspace,
    NextWorkspace,
    Keyboard,
    Menu,
}

impl Action {
    pub const ALL: [Action; 7] = [
        Action::VolumeUp,
        Action::VolumeDown,
        Action::Mute,
        Action::PrevWorkspace,
        Action::NextWorkspace,
        Action::Keyboard,
        Action::Menu,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Action::VolumeUp => "volume_up",
            Action::VolumeDown => "volume_down",
            Action::Mute => "mute",
            Action::PrevWorkspace => "previous_workspace",
            Action::NextWorkspace => "next_workspace",
            Action::Keyboard => "keyboard",
            Action::Menu => "menu",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Action::VolumeUp => "Volume up",
            Action::VolumeDown => "Volume down",
            Action::Mute => "Mute",
            Action::PrevWorkspace => "Previous workspace",
            Action::NextWorkspace => "Next workspace",
            Action::Keyboard => "Keyboard",
            Action::Menu => "Step menu",
        }
    }

    /// The command it runs.
    pub fn command(self) -> &'static [&'static str] {
        match self {
            Action::VolumeUp => &["entropy-osd", "volume", "up"],
            Action::VolumeDown => &["entropy-osd", "volume", "down"],
            Action::Mute => &["entropy-osd", "volume", "mute"],
            Action::PrevWorkspace => &["entropy-workspace", "previous"],
            Action::NextWorkspace => &["entropy-workspace", "next"],
            Action::Keyboard => &["entropy-keyboard", "--toggle"],
            Action::Menu => &["entropy-menu"],
        }
    }

    /// Runs again while held (volume).
    pub fn repeats(self) -> bool {
        matches!(self, Action::VolumeUp | Action::VolumeDown)
    }

    /// The button it has unless changed, or None for off.
    pub fn default_button(self, layout: Layout) -> Option<&'static str> {
        match (self, layout) {
            (Action::VolumeUp, _) => Some("up"),
            (Action::VolumeDown, _) => Some("down"),
            (Action::Mute, _) => Some("l3"),
            (Action::PrevWorkspace, Layout::Steam) => Some("l4"),
            (Action::NextWorkspace, Layout::Steam) => Some("r4"),
            (Action::PrevWorkspace, _) => Some("lb"),
            (Action::NextWorkspace, _) => Some("rb"),
            (Action::Keyboard, _) => None,
            (Action::Menu, Layout::Steam) => Some("touchpad"),
            (Action::Menu, Layout::PlayStation) => Some("touchpad"),
            (Action::Menu, Layout::Other) => None,
        }
    }
}

/// `[controller]` in shell.toml. Each layout's table lists only changes:
/// `next_workspace = "r5"`, or `"off"`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ControllerConfig {
    pub enabled: bool,
    /// Shortcuts also work while a full-screen window has focus (games).
    pub in_fullscreen: bool,
    /// A short rumble when a shortcut runs.
    pub rumble: bool,
    pub steam: BTreeMap<String, String>,
    pub playstation: BTreeMap<String, String>,
    pub other: BTreeMap<String, String>,
}

impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            in_fullscreen: true,
            rumble: true,
            steam: BTreeMap::new(),
            playstation: BTreeMap::new(),
            other: BTreeMap::new(),
        }
    }
}

impl ControllerConfig {
    fn table(&self, layout: Layout) -> &BTreeMap<String, String> {
        match layout {
            Layout::Steam => &self.steam,
            Layout::PlayStation => &self.playstation,
            Layout::Other => &self.other,
        }
    }

    fn table_mut(&mut self, layout: Layout) -> &mut BTreeMap<String, String> {
        match layout {
            Layout::Steam => &mut self.steam,
            Layout::PlayStation => &mut self.playstation,
            Layout::Other => &mut self.other,
        }
    }

    /// The button an action uses on this layout, or None when off.
    pub fn button(&self, layout: Layout, action: Action) -> Option<String> {
        match self.table(layout).get(action.id()).map(String::as_str) {
            Some("off") => None,
            Some(b) if BUTTONS.contains(&b) => Some(b.to_string()),
            _ => action.default_button(layout).map(String::from),
        }
    }

    /// Sets an action's button (None: off). Another action on the same
    /// button is switched off, so one combination does one thing. Values
    /// equal to the default are dropped from the file.
    pub fn set(&mut self, layout: Layout, action: Action, button: Option<&str>) {
        if let Some(b) = button {
            for other in Action::ALL {
                if other != action && self.button(layout, other).as_deref() == Some(b) {
                    self.set_raw(layout, other, None);
                }
            }
        }
        self.set_raw(layout, action, button);
    }

    fn set_raw(&mut self, layout: Layout, action: Action, button: Option<&str>) {
        let t = self.table_mut(layout);
        if button == action.default_button(layout) {
            t.remove(action.id());
        } else {
            t.insert(action.id().into(), button.unwrap_or("off").into());
        }
    }

    pub fn reset(&mut self, layout: Layout) {
        self.table_mut(layout).clear();
    }

    /// The action Guide + `button` runs on this layout.
    pub fn action_for(&self, layout: Layout, button: &str) -> Option<Action> {
        Action::ALL
            .into_iter()
            .find(|&a| self.button(layout, a).as_deref() == Some(button))
    }
}

/// `$XDG_RUNTIME_DIR/entropy/`, where entropy-pad and the desktop leave state.
pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("entropy")
}

/// entropy-pad's list of connected controllers: `NAME <TAB> LAYOUT <TAB>
/// CONNECTION <TAB> BATTERY` lines (battery a percentage, or empty).
pub fn pads_file() -> PathBuf {
    runtime_dir().join("pads")
}

/// Settings creates this to ask entropy-pad for the next Guide combination
/// instead of running it; entropy-pad answers in [`recorded_file`]
/// (`LAYOUT <TAB> BUTTON`) and removes this.
pub fn record_file() -> PathBuf {
    runtime_dir().join("pad-record")
}

pub fn recorded_file() -> PathBuf {
    runtime_dir().join("pad-recorded")
}

/// A connected controller, as entropy-pad lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub name: String,
    pub layout: Layout,
    pub connection: String,
    pub battery: Option<u8>,
}

pub fn parse_pads(text: &str) -> Vec<Pad> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some(Pad {
                name: f.first()?.to_string(),
                layout: Layout::from_id(f.get(1)?)?,
                connection: f.get(2).unwrap_or(&"").to_string(),
                battery: f.get(3).and_then(|b| b.parse().ok()),
            })
        })
        .collect()
}

pub fn read_pads() -> Vec<Pad> {
    parse_pads(&std::fs::read_to_string(pads_file()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let c = ControllerConfig::default();
        assert_eq!(
            c.button(Layout::Steam, Action::NextWorkspace).as_deref(),
            Some("r4")
        );
        assert_eq!(
            c.button(Layout::PlayStation, Action::NextWorkspace)
                .as_deref(),
            Some("rb")
        );
        assert_eq!(
            c.button(Layout::Other, Action::VolumeDown).as_deref(),
            Some("down")
        );
        assert_eq!(c.button(Layout::Steam, Action::Keyboard), None);
        assert_eq!(
            c.action_for(Layout::Steam, "l4"),
            Some(Action::PrevWorkspace)
        );
        assert_eq!(c.action_for(Layout::Steam, "lb"), None);
        assert_eq!(Layout::PlayStation.label("rb"), "R1");
        assert_eq!(Layout::Other.label("rb"), "RB");
        assert_eq!(Layout::PlayStation.label("north"), "△");
        assert_eq!(c.action_for(Layout::Steam, "touchpad"), Some(Action::Menu));
        assert_eq!(Layout::Steam.label("touchpad"), "left trackpad click");
    }

    #[test]
    fn changes() {
        let mut c = ControllerConfig::default();
        // Taking a button from another action switches that one off.
        c.set(Layout::Steam, Action::Keyboard, Some("r4"));
        assert_eq!(c.button(Layout::Steam, Action::NextWorkspace), None);
        assert_eq!(c.action_for(Layout::Steam, "r4"), Some(Action::Keyboard));
        assert_eq!(
            c.steam.get("next_workspace").map(String::as_str),
            Some("off")
        );
        // Back to the default: nothing in the file.
        c.set(Layout::Steam, Action::Keyboard, None);
        c.set(Layout::Steam, Action::NextWorkspace, Some("r4"));
        assert!(c.steam.is_empty());
        // Other layouts are untouched; unknown buttons fall back.
        c.playstation.insert("mute".into(), "nonsense".into());
        assert_eq!(
            c.button(Layout::PlayStation, Action::Mute).as_deref(),
            Some("l3")
        );
        c.set(Layout::Other, Action::Mute, None);
        c.reset(Layout::Other);
        assert!(c.other.is_empty());
    }

    #[test]
    fn pads() {
        let p = parse_pads(
            "Steam Controller\tsteam\tUSB\t80\nDualSense\tplaystation\tBluetooth\t\nbad\n",
        );
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].battery, Some(80));
        assert_eq!(p[1].layout, Layout::PlayStation);
        assert_eq!(p[1].battery, None);
    }
}
