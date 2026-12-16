//! Settings › Power: the battery (UPower), the power mode
//! (power-profiles-daemon), screen and sleep timers (the user's entropy-idle
//! service; ^S applies) and the lid and power button (logind, for the whole
//! computer: admin password).

use super::{Act, Confirm, Key, have, out, system_setting};
use crate::pages::{Field, IdleField, Row};
use entropy_shell::config::PowerConfig;

#[derive(Clone, Debug, Default)]
pub struct Battery {
    pub percent: u32,
    pub state: String,
    pub time: String,
    pub health: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub battery: Option<Battery>,
    /// None when power-profiles-daemon isn't running.
    pub profile: Option<String>,
    pub lid: String,
    pub power_key: String,
}

pub fn probe() -> State {
    let mut st = State::default();
    if have("upower") {
        let dev = out("upower", &["-e"])
            .unwrap_or_default()
            .lines()
            .find(|l| l.contains("battery_"))
            .map(String::from);
        if let Some(info) = dev.and_then(|d| out("upower", &["-i", &d])) {
            st.battery = parse_battery(&info);
        }
    }
    if have("powerprofilesctl") {
        st.profile = out("powerprofilesctl", &["get"])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    let logind = std::fs::read_to_string("/etc/systemd/logind.conf").unwrap_or_default();
    let conf = |k: &str| {
        logind
            .lines()
            .find_map(|l| l.trim().strip_prefix(&format!("{k}=")).map(String::from))
    };
    st.lid = conf("HandleLidSwitch")
        .or_else(|| system_setting("lid"))
        .unwrap_or_else(|| "suspend".into());
    st.power_key = conf("HandlePowerKey")
        .or_else(|| system_setting("powerKey"))
        .unwrap_or_else(|| "poweroff".into());
    st
}

pub fn parse_battery(info: &str) -> Option<Battery> {
    let mut b = Battery::default();
    let mut present = false;
    let (mut full, mut design) = (0.0f64, 0.0f64);
    for l in info.lines().map(str::trim) {
        let Some((k, v)) = l.split_once(':') else {
            continue;
        };
        let v = v.trim();
        match k {
            "percentage" => {
                present = true;
                b.percent = v
                    .trim_end_matches('%')
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(0.0)
                    .round() as u32;
            }
            "state" => b.state = v.into(),
            "time to empty" => b.time = format!("about {v} left"),
            "time to full" => b.time = format!("full in about {v}"),
            "energy-full" => {
                full = v
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.replace(',', ".").parse().ok())
                    .unwrap_or(0.0)
            }
            "energy-full-design" => {
                design = v
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.replace(',', ".").parse().ok())
                    .unwrap_or(0.0)
            }
            "present" if v == "no" => return None,
            _ => {}
        }
    }
    if design > 0.0 && full > 0.0 {
        b.health = Some(((full / design) * 100.0).round().min(100.0) as u32);
    }
    present.then_some(b)
}

pub const PROFILES: &[(&str, &str)] = &[
    ("power-saver", "Power saver"),
    ("balanced", "Balanced"),
    ("performance", "Performance"),
];
pub const LID: &[(&str, &str)] = &[
    ("suspend", "Sleep"),
    ("hibernate", "Hibernate"),
    ("lock", "Lock the screen"),
    ("poweroff", "Turn off"),
    ("ignore", "Do nothing"),
];
pub const POWER_KEY: &[(&str, &str)] = &[
    ("poweroff", "Turn off"),
    ("suspend", "Sleep"),
    ("hibernate", "Hibernate"),
    ("ignore", "Do nothing"),
];
/// Minutes offered for the timers; 0 is never.
pub const MINUTES: &[u32] = &[0, 1, 2, 5, 10, 15, 20, 30, 45, 60, 120];

pub fn label<'a>(list: &'a [(&str, &'a str)], id: &str) -> String {
    list.iter()
        .find(|(k, _)| *k == id)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| id.into())
}

pub fn minutes(m: u32) -> String {
    match m {
        0 => "Never".into(),
        60 => "After 1 hour".into(),
        m if m % 60 == 0 => format!("After {} hours", m / 60),
        1 => "After 1 minute".into(),
        m => format!("After {m} minutes"),
    }
}

fn bar(pct: u32, w: usize) -> String {
    let n = (pct as usize * w).div_ceil(100).min(w);
    "█".repeat(n) + &"░".repeat(w - n)
}

pub fn rows(st: &Option<State>, cfg: &PowerConfig) -> Vec<Row> {
    let mut rows = vec![Row::Blank];
    if let Some(st) = st {
        if let Some(b) = &st.battery {
            rows.push(Row::Head("BATTERY".into(), String::new()));
            rows.push(Row::Blank);
            let state = match b.state.as_str() {
                "charging" => "charging",
                "fully-charged" => "full",
                "discharging" => "on battery",
                _ => "not charging",
            };
            rows.push(Row::Info(
                format!("{}%", b.percent),
                format!("{}  {state}", bar(b.percent, 24)),
            ));
            if !b.time.is_empty() {
                rows.push(Row::Note(b.time.clone()));
            }
            if let Some(h) = b.health {
                rows.push(Row::Note(format!("Health {h}% of its first capacity")));
            }
            rows.push(Row::Blank);
        }
        rows.push(Row::Head(
            "MODE".into(),
            "←→ change · takes effect at once".into(),
        ));
        rows.push(Row::Blank);
        match &st.profile {
            Some(p) => {
                rows.push(Row::Choice {
                    label: "Power mode".into(),
                    value: label(PROFILES, p),
                    field: Field::Sys("profile".into()),
                });
                rows.push(Row::Note(
                    "Power saver: slower, longer battery. Performance: faster, warmer.".into(),
                ));
            }
            None => rows.push(Row::Note(
                "Power modes need power-profiles-daemon, which isn't running.".into(),
            )),
        }
        rows.push(Row::Blank);
    }
    rows.push(Row::Head("SCREEN".into(), "←→ change · ^S apply".into()));
    rows.push(Row::Blank);
    rows.push(Row::Choice {
        label: "Screen off".into(),
        value: minutes(cfg.screen_off),
        field: Field::Idle(IdleField::ScreenOff),
    });
    rows.push(Row::Choice {
        label: "Lock".into(),
        value: minutes(cfg.lock),
        field: Field::Idle(IdleField::Lock),
    });
    rows.push(Row::Check {
        label: "Lock before sleep".into(),
        on: cfg.lock_before_sleep,
        field: Field::Idle(IdleField::LockBeforeSleep),
    });
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "SLEEP".into(),
        "after this long without use · ^S apply".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Choice {
        label: "On battery".into(),
        value: minutes(cfg.sleep_battery),
        field: Field::Idle(IdleField::SleepBattery),
    });
    rows.push(Row::Choice {
        label: "Plugged in".into(),
        value: minutes(cfg.sleep_plugged),
        field: Field::Idle(IdleField::SleepPlugged),
    });
    if let Some(st) = st {
        rows.push(Row::Blank);
        rows.push(Row::Head(
            "BUTTONS".into(),
            "Enter change · for everyone: needs the admin password".into(),
        ));
        rows.push(Row::Blank);
        if st.battery.is_some() {
            rows.push(Row::Choice {
                label: "Lid closed".into(),
                value: label(LID, &st.lid),
                field: Field::Sys("lid".into()),
            });
        }
        rows.push(Row::Choice {
            label: "Power button".into(),
            value: label(POWER_KEY, &st.power_key),
            field: Field::Sys("powerkey".into()),
        });
    }
    rows
}

/// The `--idle-args` text for one setting step.
pub fn cycle(cfg: &mut PowerConfig, f: IdleField, dir: i32) {
    let step = |cur: u32| {
        let i = MINUTES.iter().position(|m| *m == cur).unwrap_or(0) as i32;
        MINUTES[(i + dir).clamp(0, MINUTES.len() as i32 - 1) as usize]
    };
    match f {
        IdleField::ScreenOff => cfg.screen_off = step(cfg.screen_off),
        IdleField::Lock => cfg.lock = step(cfg.lock),
        IdleField::SleepBattery => cfg.sleep_battery = step(cfg.sleep_battery),
        IdleField::SleepPlugged => cfg.sleep_plugged = step(cfg.sleep_plugged),
        IdleField::LockBeforeSleep => cfg.lock_before_sleep = !cfg.lock_before_sleep,
    }
}

fn choose(title: &str, key: &str, list: &[(&str, &str)], current: &str) -> Act {
    let buttons = list
        .iter()
        .map(|(id, l)| {
            let act = if *id == current {
                Act::None
            } else {
                Act::admin(
                    &format!("Changing the {}", title.to_lowercase()),
                    &["set", key, &format!("\"{id}\"")],
                    None,
                )
            };
            (*l, act)
        })
        .chain(std::iter::once(("Cancel", Act::None)))
        .collect();
    let mut c = Confirm::new(
        &format!(" {title} "),
        &[
            "  For everyone on this computer. Asks for the admin password,",
            "  then rebuilds the system (a minute or two).",
        ],
        buttons,
    );
    c.sel = list.iter().position(|(id, _)| *id == current).unwrap_or(0);
    Act::Confirm(c)
}

pub fn key(st: &Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    match (field, k) {
        ("profile", Key::Left | Key::Right) => {
            let cur = st.profile.clone().unwrap_or_default();
            let i = PROFILES.iter().position(|(p, _)| *p == cur).unwrap_or(1) as i32;
            let n = (i + if k == Key::Left { -1 } else { 1 }).clamp(0, PROFILES.len() as i32 - 1)
                as usize;
            Act::run(&["powerprofilesctl", "set", PROFILES[n].0])
        }
        ("lid", Key::Enter) => choose("Lid closed", "lid", LID, &st.lid),
        ("powerkey", Key::Enter) => choose("Power button", "powerKey", POWER_KEY, &st.power_key),
        _ => Act::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery() {
        let info = "  native-path: BAT0\n  battery\n    present: yes\n    state: discharging\n    energy-full: 45,5 Wh\n    energy-full-design: 50 Wh\n    time to empty: 3.2 hours\n    percentage: 82%\n";
        let b = parse_battery(info).unwrap();
        assert_eq!(b.percent, 82);
        assert_eq!(b.health, Some(91));
        assert!(b.time.contains("3.2 hours"));
        assert!(parse_battery("  present: no\n  percentage: 0%\n").is_none());
    }

    #[test]
    fn idle_args() {
        let mut c = PowerConfig::default();
        let a = c.swayidle_args();
        assert!(a.contains("timeout 600 'swaylock -f'"));
        assert!(a.contains("timeout 1800 'grep -qx 1"));
        assert!(a.contains("before-sleep"));
        c.sleep_battery = 0;
        c.screen_off = 0;
        c.lock = 0;
        c.lock_before_sleep = false;
        assert_eq!(c.swayidle_args(), "");
        cycle(&mut c, IdleField::Lock, 1);
        assert_eq!(c.lock, 1);
    }
}
