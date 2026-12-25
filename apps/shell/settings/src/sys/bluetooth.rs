//! Settings › Bluetooth. Entropy_OS leaves Bluetooth out until someone wants
//! it: the page offers to install it (admin password, then a system rebuild).
//! Once installed, devices are listed and paired through `bluetoothctl`.

use super::{Act, Confirm, Job, JobKind, Key, have, out};
use crate::pages::{Field, Row};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub mac: String,
    pub name: String,
    pub icon: String,
    pub paired: bool,
    pub connected: bool,
    pub trusted: bool,
    pub battery: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub installed: bool,
    /// bluetoothd is running (installing it doesn't start it until a restart).
    pub service: bool,
    /// The radio is switched off in software (rfkill), or by a key or switch.
    pub soft_blocked: bool,
    pub hard_blocked: bool,
    /// A Bluetooth adapter was found.
    pub adapter: bool,
    pub powered: bool,
    pub visible: bool,
    pub alias: String,
    pub devices: Vec<Device>,
}

pub fn probe() -> State {
    let mut st = State {
        installed: have("bluetoothctl"),
        ..Default::default()
    };
    if !st.installed {
        return st;
    }
    (st.soft_blocked, st.hard_blocked) = rfkill(
        &out(
            "rfkill",
            &["--raw", "--noheadings", "--output", "TYPE,SOFT,HARD"],
        )
        .unwrap_or_default(),
    );
    st.service = out("systemctl", &["is-active", "--quiet", "bluetooth.service"]).is_some();
    if !st.service {
        return st;
    }
    // bluetoothctl waits for bluetoothd forever when it isn't answering.
    let Some(show) = out("timeout", &["5", "bluetoothctl", "show"]) else {
        return st;
    };
    if show.trim().is_empty() || show.contains("No default controller") {
        return st;
    }
    st.adapter = true;
    for l in show.lines().map(str::trim) {
        match l.split_once(": ") {
            Some(("Powered", v)) => st.powered = v == "yes",
            Some(("Discoverable", v)) => st.visible = v == "yes",
            Some(("Alias", v)) => st.alias = v.into(),
            _ => {}
        }
    }
    let paired: Vec<String> =
        list(&out("bluetoothctl", &["devices", "Paired"]).unwrap_or_default())
            .into_iter()
            .map(|d| d.0)
            .collect();
    for (mac, name) in list(&out("bluetoothctl", &["devices"]).unwrap_or_default()) {
        let mut d = Device {
            paired: paired.contains(&mac),
            name,
            mac,
            ..Default::default()
        };
        if let Some(info) = out("bluetoothctl", &["info", &d.mac]) {
            read_info(&mut d, &info);
        }
        st.devices.push(d);
    }
    st.devices
        .sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
    st
}

/// "Device AA:BB:… Name" lines.
pub fn list(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("Device "))
        .filter_map(|l| {
            l.split_once(' ')
                .map(|(m, n)| (m.to_string(), n.to_string()))
        })
        .collect()
}

pub fn read_info(d: &mut Device, info: &str) {
    for l in info.lines().map(str::trim) {
        match l.split_once(": ") {
            Some(("Connected", v)) => d.connected = v == "yes",
            Some(("Trusted", v)) => d.trusted = v == "yes",
            Some(("Paired", v)) => d.paired |= v == "yes",
            Some(("Icon", v)) => d.icon = v.into(),
            // "Battery Percentage: 0x46 (70)"
            Some(("Battery Percentage", v)) => {
                d.battery = v
                    .split('(')
                    .nth(1)
                    .and_then(|x| x.trim_end_matches(')').parse().ok());
            }
            _ => {}
        }
    }
}

pub fn kind(icon: &str) -> &'static str {
    match icon {
        i if i.starts_with("audio-head") => "headphones",
        "audio-card" | "audio-speakers" => "speaker",
        "input-keyboard" => "keyboard",
        "input-mouse" => "mouse",
        "input-gaming" => "gamepad",
        "input-tablet" => "tablet",
        "phone" => "phone",
        "computer" => "computer",
        _ => "",
    }
}

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![
        Row::Blank,
        Row::Head("BLUETOOTH".into(), String::new()),
        Row::Blank,
    ];
    let Some(st) = st else {
        rows.push(Row::Note("Looking for Bluetooth…".into()));
        return rows;
    };
    if !st.installed {
        rows.push(Row::Note("Bluetooth isn't installed.".into()));
        rows.push(Row::Blank);
        rows.push(Row::Note(
            "Entropy_OS leaves it out until you want it: it adds a background".into(),
        ));
        rows.push(Row::Note(
            "service and keeps a radio on. Installing it needs the admin".into(),
        ));
        rows.push(Row::Note(
            "password and a few minutes while the system is rebuilt.".into(),
        ));
        rows.push(Row::Blank);
        rows.push(Row::Item {
            glyph: "◆".into(),
            name: "Install Bluetooth…".into(),
            kind: String::new(),
            note: "Enter".into(),
            field: Field::Sys("install".into()),
        });
        return rows;
    }
    if !st.service {
        rows.push(Row::Note(
            "Bluetooth is installed, but its service isn't running (it starts".into(),
        ));
        rows.push(Row::Note("by itself from the next restart).".into()));
        rows.push(Row::Blank);
        rows.push(Row::Item {
            glyph: "◆".into(),
            name: "Start Bluetooth now…".into(),
            kind: String::new(),
            note: "Enter".into(),
            field: Field::Sys("start".into()),
        });
        rows.push(remove_row());
        return rows;
    }
    if st.hard_blocked {
        rows.push(Row::Note(
            "Bluetooth is switched off by a key or switch on this computer".into(),
        ));
        rows.push(Row::Note(
            "(often an airplane-mode key). Switch it on there.".into(),
        ));
        rows.push(Row::Blank);
        rows.push(remove_row());
        return rows;
    }
    if !st.adapter && st.soft_blocked {
        rows.push(Row::Check {
            label: "Bluetooth on".into(),
            on: false,
            field: Field::Sys("power".into()),
        });
        rows.push(Row::Note(
            "The radio is switched off; Enter turns it on.".into(),
        ));
        return rows;
    }
    if !st.adapter {
        rows.push(Row::Note(
            "Bluetooth is installed, but this computer has no Bluetooth".into(),
        ));
        rows.push(Row::Note(
            "adapter, or it is switched off by a key or in the firmware.".into(),
        ));
        rows.push(Row::Blank);
        rows.push(remove_row());
        return rows;
    }
    rows.push(Row::Check {
        label: "Bluetooth on".into(),
        on: st.powered,
        field: Field::Sys("power".into()),
    });
    rows.push(Row::Check {
        label: format!("Visible to other devices as \"{}\"", st.alias),
        on: st.visible,
        field: Field::Sys("visible".into()),
    });
    if st.powered {
        rows.push(Row::Blank);
        rows.push(Row::Head(
            "MY DEVICES".into(),
            "Enter connects or disconnects · Del forgets".into(),
        ));
        rows.push(Row::Blank);
        let mine: Vec<&Device> = st.devices.iter().filter(|d| d.paired).collect();
        if mine.is_empty() {
            rows.push(Row::Note("None yet: pair one from the list below.".into()));
        }
        for d in mine {
            let mut note = if d.connected {
                "● connected".to_string()
            } else {
                "not connected".into()
            };
            if let Some(b) = d.battery {
                note.push_str(&format!(" · battery {b}%"));
            }
            rows.push(Row::Item {
                glyph: if d.connected {
                    "●".into()
                } else {
                    String::new()
                },
                name: d.name.clone(),
                kind: kind(&d.icon).into(),
                note,
                field: Field::Sys(format!("dev:{}", d.mac)),
            });
        }
        rows.push(Row::Blank);
        rows.push(Row::Head(
            "NEARBY".into(),
            "s searches · Enter pairs".into(),
        ));
        rows.push(Row::Blank);
        let near: Vec<&Device> = st.devices.iter().filter(|d| !d.paired).collect();
        if near.is_empty() {
            rows.push(Row::Note(
                "Nothing found yet. Press s to search for 20 seconds; put the".into(),
            ));
            rows.push(Row::Note("device in pairing mode first.".into()));
        }
        for d in near {
            rows.push(Row::Item {
                glyph: String::new(),
                name: d.name.clone(),
                kind: kind(&d.icon).into(),
                note: d.mac.clone(),
                field: Field::Sys(format!("new:{}", d.mac)),
            });
        }
        if let Some(d) = st.devices.iter().find(|d| d.paired && d.connected) {
            rows.push(Row::Blank);
            rows.push(Row::Head("THIS DEVICE".into(), d.name.clone()));
            rows.push(Row::Blank);
            rows.push(Row::Check {
                label: "Connect automatically".into(),
                on: d.trusted,
                field: Field::Sys(format!("trust:{}", d.mac)),
            });
        }
    }
    rows.push(Row::Blank);
    rows.push(remove_row());
    rows
}

fn remove_row() -> Row {
    Row::Item {
        glyph: String::new(),
        name: "Remove Bluetooth…".into(),
        kind: String::new(),
        note: "uninstall it again".into(),
        field: Field::Sys("remove".into()),
    }
}

pub fn install() -> Act {
    Act::Confirm(Confirm::new(
        " Install Bluetooth? ",
        &[
            "  Adds BlueZ, the Bluetooth service, and rebuilds the system.",
            "  You'll be asked for the admin password; it can take a few",
            "  minutes. Bluetooth starts switched on.",
        ],
        vec![
            (
                "Install",
                Act::admin("Installing Bluetooth", &["set", "bluetooth", "true"], None),
            ),
            ("Cancel", Act::None),
        ],
    ))
}

pub fn key(st: &Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    let (kind, mac) = field.split_once(':').unwrap_or((field, ""));
    let name = st
        .devices
        .iter()
        .find(|d| d.mac == mac)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| mac.into());
    match (kind, k) {
        ("install", Key::Enter) => install(),
        ("remove", Key::Enter) => Act::Confirm(Confirm::new(
            " Remove Bluetooth? ",
            &[
                "  Uninstalls BlueZ and rebuilds the system (admin password).",
                "  Paired devices are forgotten.",
            ],
            vec![
                (
                    "Remove",
                    Act::admin("Removing Bluetooth", &["set", "bluetooth", "false"], None),
                ),
                ("Cancel", Act::None),
            ],
        )),
        // Turning on also unblocks the radio (rfkill), which a user may do.
        ("power", Key::Enter) if !st.powered => Act::run(&[
            "sh",
            "-c",
            "rfkill unblock bluetooth; sleep 1; timeout 10 bluetoothctl power on",
        ]),
        ("power", Key::Enter) => Act::run(&["timeout", "10", "bluetoothctl", "power", "off"]),
        ("start", Key::Enter) => Act::admin("Starting Bluetooth", &["bluetooth-start"], None),
        ("visible", Key::Enter) => Act::run(&[
            "bluetoothctl",
            "discoverable",
            if st.visible { "off" } else { "on" },
        ]),
        (_, Key::Char('s')) if st.powered => Act::Run(vec![
            "bluetoothctl".into(),
            "--timeout".into(),
            "20".into(),
            "scan".into(),
            "on".into(),
        ]),
        ("dev", Key::Enter) => {
            let on = st.devices.iter().any(|d| d.mac == mac && d.connected);
            Act::job(
                &format!(
                    "{} {name}",
                    if on { "Disconnecting" } else { "Connecting to" }
                ),
                &[
                    "bluetoothctl",
                    if on { "disconnect" } else { "connect" },
                    mac,
                ],
            )
        }
        ("dev", Key::Del) => Act::Confirm(Confirm::new(
            " Forget this device? ",
            &[&format!("  {name} has to be paired again to use it.")],
            vec![
                ("Forget", Act::run(&["bluetoothctl", "remove", mac])),
                ("Cancel", Act::None),
            ],
        )),
        ("new", Key::Enter | Key::Char('p')) => pair(mac, &name),
        ("trust", Key::Enter) => {
            let on = st.devices.iter().any(|d| d.mac == mac && d.trusted);
            Act::run(&["bluetoothctl", if on { "untrust" } else { "trust" }, mac])
        }
        _ => Act::None,
    }
}

/// Pairs by talking to an interactive bluetoothctl: Settings answers its
/// questions (see `pair_reply`), and asks you to check a code if needed.
pub fn pair(mac: &str, name: &str) -> Act {
    let script = "agent KeyboardDisplay\ndefault-agent\n".to_string() + &format!("pair {mac}\n");
    Act::Job(Job::new(
        &format!("Pairing with {name}"),
        vec!["bluetoothctl".into()],
        Some(script),
        JobKind::Pair(mac.into()),
    ))
}

/// What to send back for a line bluetoothctl printed while pairing:
/// (text to send, a question to show the user, finished).
pub fn pair_reply(mac: &str, line: &str) -> (Option<String>, Option<String>, bool) {
    if line.contains("Pairing successful") {
        return (Some(format!("trust {mac}\nconnect {mac}\n")), None, false);
    }
    if line.contains("Connection successful") || line.contains("Failed to connect") {
        return (Some("quit\n".into()), None, true);
    }
    if line.contains("Failed to pair") || line.contains("not available") {
        return (Some("quit\n".into()), None, true);
    }
    if let Some(rest) = line.split("Confirm passkey").nth(1) {
        let code: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
        return (
            None,
            Some(format!("Does {name} show {code}?", name = "the device")),
            false,
        );
    }
    if line.contains("Authorize service") || line.contains("Request confirmation") {
        return (None, Some("Allow the device to connect?".into()), false);
    }
    if let Some(rest) = line.split("Passkey:").nth(1) {
        return (
            None,
            Some(format!(
                "Type {} on the device, then press Enter.",
                rest.trim()
            )),
            false,
        );
    }
    (None, None, false)
}

/// (soft, hard) blocked, from `rfkill --raw --noheadings --output TYPE,SOFT,HARD`:
/// blocked if any Bluetooth radio is.
pub fn rfkill(list: &str) -> (bool, bool) {
    let rows: Vec<Vec<&str>> = list
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|f| f.len() == 3 && f[0] == "bluetooth")
        .collect();
    (
        rows.iter().any(|f| f[1] == "blocked"),
        rows.iter().any(|f| f[2] == "blocked"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfkill_states() {
        let l = "wlan unblocked unblocked\nbluetooth blocked unblocked\n";
        assert_eq!(rfkill(l), (true, false));
        assert_eq!(rfkill("bluetooth unblocked blocked\n"), (false, true));
        assert_eq!(rfkill("wlan blocked blocked\n"), (false, false));
        assert_eq!(rfkill(""), (false, false));
    }

    #[test]
    fn devices_and_info() {
        let l = list("Device AA:BB:CC:DD:EE:FF WH-1000XM4\nDevice 11:22:33:44:55:66 MX Keys\n");
        assert_eq!(l[0], ("AA:BB:CC:DD:EE:FF".into(), "WH-1000XM4".into()));
        let mut d = Device::default();
        read_info(
            &mut d,
            "\tPaired: yes\n\tConnected: yes\n\tIcon: audio-headset\n\tBattery Percentage: 0x46 (70)\n",
        );
        assert!(d.paired && d.connected);
        assert_eq!(d.battery, Some(70));
        assert_eq!(kind(&d.icon), "headphones");
    }

    #[test]
    fn pairing_dialogue() {
        let (send, q, done) = pair_reply("AA", "[agent] Confirm passkey 482913 (yes/no): ");
        assert!(send.is_none() && !done);
        assert!(q.unwrap().contains("482913"));
        assert!(
            pair_reply("AA", "Pairing successful")
                .0
                .unwrap()
                .contains("trust AA")
        );
        assert!(pair_reply("AA", "Failed to pair: org.bluez.Error").2);
    }

    #[test]
    fn not_installed_offers_install() {
        let rows = rows(&Some(State::default()));
        assert!(
            rows.iter()
                .any(|r| matches!(r, Row::Item { field: Field::Sys(f), .. } if f == "install"))
        );
    }
}
