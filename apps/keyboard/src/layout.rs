//! The key grid. Every row is 15 units wide, matching the design mockup.
//!
//! Key codes are Linux evdev codes (linux/input-event-codes.h). Labels for
//! ordinary keys come from the active xkb keymap at runtime, so a German or
//! French layout shows its own characters without changes here.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mod {
    Shift,
    Ctrl,
    Alt,
    /// Internal: swaps the number row to Esc/F1–F12 and the arrows to
    /// Home/PgDn/PgUp/End. Never sent to the compositor.
    Fn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// A plain key. `fn_code` replaces it while Fn is active.
    Key { code: u32, fn_code: Option<u32> },
    /// A sticky modifier: tap once for the next key, twice to lock, again to release.
    Mod(Mod),
    /// Collapse the keyboard to its tab.
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Letters, digits, punctuation, space.
    Char,
    /// Tab, Bksp, Caps, arrows… drawn one shade darker.
    Mod,
    /// Enter: solid red.
    Enter,
}

#[derive(Debug, Clone, Copy)]
pub struct KeyDef {
    pub action: Action,
    /// Width in units; each row sums to 15.
    pub width: f32,
    /// Fixed label, or `None` to ask xkb for the character.
    pub label: Option<&'static str>,
    pub style: Style,
}

// evdev codes
pub const KEY_ESC: u32 = 1;
pub const KEY_BACKSPACE: u32 = 14;
pub const KEY_TAB: u32 = 15;
pub const KEY_ENTER: u32 = 28;
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_LEFTSHIFT: u32 = 42;
pub const KEY_LEFTALT: u32 = 56;
pub const KEY_SPACE: u32 = 57;
pub const KEY_CAPSLOCK: u32 = 58;
pub const KEY_F1: u32 = 59;
pub const KEY_F11: u32 = 87;
pub const KEY_F12: u32 = 88;
pub const KEY_HOME: u32 = 102;
pub const KEY_UP: u32 = 103;
pub const KEY_PAGEUP: u32 = 104;
pub const KEY_LEFT: u32 = 105;
pub const KEY_RIGHT: u32 = 106;
pub const KEY_END: u32 = 107;
pub const KEY_DOWN: u32 = 108;
pub const KEY_PAGEDOWN: u32 = 109;
pub const KEY_DELETE: u32 = 111;

const fn ch(code: u32) -> KeyDef {
    KeyDef {
        action: Action::Key { code, fn_code: None },
        width: 1.0,
        label: None,
        style: Style::Char,
    }
}

const fn special(code: u32, width: f32, label: &'static str) -> KeyDef {
    KeyDef {
        action: Action::Key { code, fn_code: None },
        width,
        label: Some(label),
        style: Style::Mod,
    }
}

const fn with_fn(mut k: KeyDef, fn_code: u32) -> KeyDef {
    if let Action::Key { code, .. } = k.action {
        k.action = Action::Key { code, fn_code: Some(fn_code) };
    }
    k
}

const fn modifier(m: Mod, width: f32, label: &'static str) -> KeyDef {
    KeyDef { action: Action::Mod(m), width, label: Some(label), style: Style::Mod }
}

/// Function-key code for number-row position `i` (0 = the ` key).
const fn fn_row(i: u32) -> u32 {
    match i {
        0 => KEY_ESC,
        1..=10 => KEY_F1 + i - 1,
        11 => KEY_F11,
        _ => KEY_F12,
    }
}

pub fn rows() -> Vec<Vec<KeyDef>> {
    let mut r1: Vec<KeyDef> = [41, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]
        .iter()
        .enumerate()
        .map(|(i, &c)| with_fn(ch(c), fn_row(i as u32)))
        .collect();
    r1.push(with_fn(special(KEY_BACKSPACE, 2.0, "Bksp"), KEY_DELETE));

    let mut r2 = vec![special(KEY_TAB, 1.5, "Tab")];
    r2.extend((16..=27).map(ch)); // q … ]
    r2.push(KeyDef { width: 1.5, ..ch(43) }); // backslash

    let mut r3 = vec![special(KEY_CAPSLOCK, 1.75, "Caps")];
    r3.extend((30..=40).map(ch)); // a … '
    r3.push(KeyDef {
        action: Action::Key { code: KEY_ENTER, fn_code: None },
        width: 2.25,
        label: Some("Enter"),
        style: Style::Enter,
    });

    let mut r4 = vec![modifier(Mod::Shift, 2.25, "Shift")];
    r4.extend((44..=53).map(ch)); // z … /
    r4.push(modifier(Mod::Shift, 2.75, "Shift"));

    let r5 = vec![
        modifier(Mod::Fn, 1.25, "Fn"),
        modifier(Mod::Ctrl, 1.25, "Ctrl"),
        modifier(Mod::Alt, 1.25, "Alt"),
        KeyDef {
            action: Action::Key { code: KEY_SPACE, fn_code: None },
            width: 5.75,
            label: Some("Space"),
            style: Style::Char,
        },
        with_fn(special(KEY_LEFT, 1.0, "←"), KEY_HOME),
        with_fn(special(KEY_DOWN, 1.0, "↓"), KEY_PAGEDOWN),
        with_fn(special(KEY_UP, 1.0, "↑"), KEY_PAGEUP),
        with_fn(special(KEY_RIGHT, 1.0, "→"), KEY_END),
        KeyDef { action: Action::Hide, width: 1.5, label: Some("Hide"), style: Style::Mod },
    ];

    vec![r1, r2, r3, r4, r5]
}

/// Fixed label for a key while Fn is active, if it has one.
pub fn fn_label(code: u32) -> Option<&'static str> {
    Some(match code {
        KEY_ESC => "Esc",
        KEY_F11 => "F11",
        KEY_F12 => "F12",
        c if (KEY_F1..KEY_F1 + 10).contains(&c) => {
            ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"][(c - KEY_F1) as usize]
        }
        KEY_DELETE => "Del",
        KEY_HOME => "Home",
        KEY_PAGEDOWN => "PgDn",
        KEY_PAGEUP => "PgUp",
        KEY_END => "End",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_fifteen_units() {
        for (i, row) in rows().iter().enumerate() {
            let w: f32 = row.iter().map(|k| k.width).sum();
            assert!((w - 15.0).abs() < 1e-4, "row {i} is {w} units");
        }
    }

    #[test]
    fn fn_layer_has_labels() {
        for row in rows() {
            for k in row {
                if let Action::Key { fn_code: Some(c), .. } = k.action {
                    assert!(fn_label(c).is_some(), "no Fn label for {c}");
                }
            }
        }
    }
}
