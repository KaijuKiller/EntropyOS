//! Settings › Network: Wi-Fi, wired and VPN connections through
//! NetworkManager (`nmcli`). Whoever is at the computer may change networks
//! without the admin password (a polkit rule in the NixOS module).

use super::{
    Act, Confirm, Form, FormField, Job, JobKind, Key, Submit, have, out, system_setting, terse,
};
use crate::pages::{Field, Row};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wifi {
    pub ssid: String,
    pub signal: u32,
    pub secure: bool,
    pub connected: bool,
    pub saved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Conn {
    pub name: String,
    pub kind: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub available: bool,
    pub wifi_on: bool,
    pub airplane: bool,
    pub has_wifi: bool,
    pub networks: Vec<Wifi>,
    /// Ethernet devices: (device, state, connection).
    pub wired: Vec<(String, String, String)>,
    pub vpns: Vec<Conn>,
    /// The active Wi-Fi or wired connection: (name, device).
    pub active: Option<(String, String)>,
    pub ip: String,
    pub autoconnect: bool,
    pub metered: bool,
    /// The Wi-Fi adapter, to say why no networks show.
    pub adapter: entropy_shell::wifi::Adapter,
    /// Extra firmware installed through Settings (entropy.json's "firmware").
    pub firmware: Vec<String>,
}

/// Firmware Entropy_OS may not ship (the makers don't allow passing it on),
/// which the computer downloads itself when it's chosen here: (id, name,
/// where it comes from). The ids are entropy.json's, checked by entropy-system.
pub const FIRMWARE: [(&str, &str, &str); 2] = [
    (
        "broadcom-bt",
        "Broadcom Bluetooth",
        "from Broadcom's Windows driver",
    ),
    (
        "b43",
        "Older Broadcom Wi-Fi (b43)",
        "from Broadcom's old Linux driver",
    ),
];

/// entropy.json's "firmware" list, as text from system_setting.
pub fn parse_firmware(json: Option<&str>) -> Vec<String> {
    json.and_then(|j| serde_json::from_str::<Vec<String>>(j).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|id| FIRMWARE.iter().any(|f| f.0 == id))
        .collect()
}

pub fn probe() -> State {
    let firmware = parse_firmware(system_setting("firmware").as_deref());
    if !have("nmcli") {
        return State {
            firmware,
            ..Default::default()
        };
    }
    let Some(radio) = out("nmcli", &["-t", "-f", "WIFI,WWAN", "radio"]) else {
        return State {
            firmware,
            ..Default::default()
        };
    };
    let r = terse(radio.trim());
    let mut st = State {
        available: true,
        adapter: entropy_shell::wifi::adapter(),
        firmware,
        ..Default::default()
    };
    st.wifi_on = r.first().is_some_and(|x| x == "enabled");
    st.airplane = !st.wifi_on && r.get(1).is_none_or(|x| x != "enabled");

    let saved: Vec<Conn> = out(
        "nmcli",
        &["-t", "-f", "NAME,TYPE,ACTIVE", "connection", "show"],
    )
    .unwrap_or_default()
    .lines()
    .map(terse)
    .filter(|f| f.len() >= 3)
    .map(|f| Conn {
        name: f[0].clone(),
        kind: f[1].clone(),
        active: f[2] == "yes",
    })
    .collect();
    st.vpns = saved
        .iter()
        .filter(|c| c.kind == "wireguard" || c.kind == "vpn")
        .cloned()
        .collect();

    for f in out(
        "nmcli",
        &["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION", "device"],
    )
    .unwrap_or_default()
    .lines()
    .map(terse)
    {
        if f.len() < 4 {
            continue;
        }
        match f[1].as_str() {
            "wifi" => {
                st.has_wifi = true;
                if f[2] == "connected" {
                    st.active = Some((f[3].clone(), f[0].clone()));
                }
            }
            "ethernet" => {
                if f[2] == "connected" && st.active.is_none() {
                    st.active = Some((f[3].clone(), f[0].clone()));
                }
                st.wired.push((f[0].clone(), f[2].clone(), f[3].clone()));
            }
            _ => {}
        }
    }
    if st.wifi_on {
        let list = out(
            "nmcli",
            &[
                "-t",
                "-f",
                "IN-USE,SSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
                "--rescan",
                "no",
            ],
        )
        .unwrap_or_default();
        st.networks = parse_wifi(&list, &saved);
    }
    if let Some((name, dev)) = &st.active {
        st.ip = out("nmcli", &["-g", "IP4.ADDRESS", "device", "show", dev])
            .and_then(|s| {
                s.lines()
                    .next()
                    .map(|l| l.split('/').next().unwrap_or("").to_string())
            })
            .unwrap_or_default();
        if let Some(s) = out(
            "nmcli",
            &[
                "-t",
                "-f",
                "connection.autoconnect,connection.metered",
                "connection",
                "show",
                name,
            ],
        ) {
            for l in s.lines() {
                match l.split_once(':') {
                    Some(("connection.autoconnect", v)) => st.autoconnect = v == "yes",
                    Some(("connection.metered", v)) => st.metered = v == "yes",
                    _ => {}
                }
            }
        }
    }
    st
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`: one entry per
/// name, strongest first, hidden networks left out.
pub fn parse_wifi(list: &str, saved: &[Conn]) -> Vec<Wifi> {
    let mut out: Vec<Wifi> = Vec::new();
    for f in list.lines().map(terse) {
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let w = Wifi {
            ssid: f[1].clone(),
            signal: f[2].parse().unwrap_or(0),
            secure: !f[3].is_empty() && f[3] != "--",
            connected: f[0] == "*",
            saved: saved.iter().any(|c| c.name == f[1]),
        };
        match out.iter_mut().find(|x| x.ssid == w.ssid) {
            Some(x) => {
                x.connected |= w.connected;
                x.signal = x.signal.max(w.signal);
            }
            None => out.push(w),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)));
    out
}

pub use entropy_shell::wifi::bars;

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![Row::Blank];
    let Some(st) = st else {
        rows.push(Row::Note("Reading the network…".into()));
        return rows;
    };
    rows.push(Row::Head("STATUS".into(), String::new()));
    rows.push(Row::Blank);
    if !st.available {
        rows.push(Row::Note(
            "NetworkManager isn't running, so networks can't be set here.".into(),
        ));
        return rows;
    }
    match &st.active {
        Some((name, dev)) => {
            rows.push(Row::Info("Connected".into(), format!("{name} ({dev})")));
            if !st.ip.is_empty() {
                rows.push(Row::Info("Address".into(), st.ip.clone()));
            }
        }
        None => rows.push(Row::Info("Connected".into(), "no".into())),
    }
    rows.push(Row::Check {
        label: "Airplane mode".into(),
        on: st.airplane,
        field: Field::Sys("airplane".into()),
    });

    if st.has_wifi {
        rows.push(Row::Blank);
        rows.push(Row::Head(
            "WI-FI".into(),
            "Enter connects · Del forgets · r searches again".into(),
        ));
        rows.push(Row::Blank);
        rows.push(Row::Check {
            label: "Wi-Fi on".into(),
            on: st.wifi_on,
            field: Field::Sys("wifi-radio".into()),
        });
        for w in &st.networks {
            rows.push(Row::Item {
                glyph: bars(w.signal).into(),
                name: w.ssid.clone(),
                kind: if w.secure {
                    "secured".into()
                } else {
                    "open".into()
                },
                note: if w.connected {
                    "● connected".into()
                } else if w.saved {
                    "saved".into()
                } else {
                    String::new()
                },
                field: Field::Sys(format!("wifi:{}", w.ssid)),
            });
        }
        if let Some(why) = entropy_shell::wifi::problem(&st.adapter, st.networks.len()) {
            rows.push(Row::Note(why));
        }
        rows.push(Row::Item {
            glyph: String::new(),
            name: "Other network…".into(),
            kind: String::new(),
            note: "a hidden one, by name".into(),
            field: Field::Sys("hidden".into()),
        });
    }

    if !st.has_wifi {
        // No Wi-Fi device: say so, rather than leave the section out.
        rows.push(Row::Blank);
        rows.push(Row::Head("WI-FI".into(), String::new()));
        rows.push(Row::Blank);
        if let Some(why) = entropy_shell::wifi::problem(&st.adapter, 0) {
            rows.push(Row::Note(why));
        }
    }

    if !st.wired.is_empty() {
        rows.push(Row::Blank);
        rows.push(Row::Head("WIRED".into(), String::new()));
        rows.push(Row::Blank);
        for (dev, state, conn) in &st.wired {
            let note = if state == "connected" {
                format!("● {conn}")
            } else {
                state.replace("unavailable", "cable unplugged")
            };
            rows.push(Row::Info(dev.clone(), note));
        }
    }

    rows.push(Row::Blank);
    rows.push(Row::Head(
        "VPN".into(),
        "Enter turns on or off · Del removes".into(),
    ));
    rows.push(Row::Blank);
    for v in &st.vpns {
        rows.push(Row::Item {
            glyph: if v.active {
                "●".into()
            } else {
                String::new()
            },
            name: v.name.clone(),
            kind: if v.kind == "wireguard" {
                "WireGuard".into()
            } else {
                "VPN".into()
            },
            note: if v.active { "on".into() } else { "off".into() },
            field: Field::Sys(format!("vpn:{}", v.name)),
        });
    }
    rows.push(Row::Item {
        glyph: String::new(),
        name: "Add a WireGuard file…".into(),
        kind: String::new(),
        note: ".conf".into(),
        field: Field::Sys("vpn-add".into()),
    });

    if let Some((name, _)) = &st.active {
        rows.push(Row::Blank);
        rows.push(Row::Head("THIS CONNECTION".into(), name.clone()));
        rows.push(Row::Blank);
        rows.push(Row::Check {
            label: "Connect automatically".into(),
            on: st.autoconnect,
            field: Field::Sys("autoconnect".into()),
        });
        rows.push(Row::Check {
            label: "Metered (fewer background downloads)".into(),
            on: st.metered,
            field: Field::Sys("metered".into()),
        });
    }

    rows.push(Row::Blank);
    rows.push(Row::Head(
        "EXTRA FIRMWARE".into(),
        "Enter installs or removes · admin password".into(),
    ));
    rows.push(Row::Blank);
    for (id, name, from) in FIRMWARE {
        rows.push(Row::Item {
            glyph: if st.firmware.iter().any(|f| f == id) {
                "●".into()
            } else {
                String::new()
            },
            name: name.into(),
            kind: String::new(),
            note: from.into(),
            field: Field::Sys(format!("firmware:{id}")),
        });
    }
    rows.push(Row::Note(
        "Not on the USB: Broadcom doesn't allow passing it on. Installing downloads it.".into(),
    ));
    rows.push(Row::Note(
        "Needs the internet another way (cable, phone) if it's for the Wi-Fi.".into(),
    ));
    rows
}

/// The firmware list with `id` added or taken away, as JSON for entropy-system.
pub fn toggle_firmware(have: &[String], id: &str) -> String {
    let mut list: Vec<&str> = FIRMWARE
        .iter()
        .map(|f| f.0)
        .filter(|f| (*f == id) != have.iter().any(|h| h == f))
        .collect();
    list.sort();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}

/// Connects to a Wi-Fi network; the password goes to nmcli on stdin.
pub fn connect(ssid: &str, password: &str, hidden: bool) -> Act {
    if ssid.trim().is_empty() {
        return Act::Msg("A network name is needed.".into());
    }
    let mut argv: Vec<String> = ["nmcli", "--ask", "device", "wifi", "connect", ssid]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if hidden {
        argv.extend(["hidden".to_string(), "yes".to_string()]);
    }
    let stdin = (!password.is_empty()).then(|| format!("{password}\n"));
    Act::Job(Job::new(
        &format!("Connecting to {ssid}"),
        argv,
        stdin,
        JobKind::Plain,
    ))
}

pub fn import_vpn(path: &str) -> Act {
    let path = crate::pages::expand_tilde(path.trim());
    if !std::path::Path::new(&path).is_file() {
        return Act::Msg(format!("No file at {path}"));
    }
    Act::job(
        "Adding the VPN",
        &[
            "nmcli",
            "connection",
            "import",
            "type",
            "wireguard",
            "file",
            &path,
        ],
    )
}

pub fn key(st: &Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    let (kind, arg) = field.split_once(':').unwrap_or((field, ""));
    let active = st.active.as_ref().map(|a| a.0.clone()).unwrap_or_default();
    let yes = |b: bool| if b { "yes" } else { "no" };
    match (kind, k) {
        ("airplane", Key::Enter) => Act::run(&[
            "nmcli",
            "radio",
            "all",
            if st.airplane { "on" } else { "off" },
        ]),
        ("wifi-radio", Key::Enter) => Act::run(&[
            "nmcli",
            "radio",
            "wifi",
            if st.wifi_on { "off" } else { "on" },
        ]),
        (_, Key::Char('r')) => Act::run(&["nmcli", "device", "wifi", "rescan"]),
        ("wifi", Key::Enter) => {
            let Some(w) = st.networks.iter().find(|w| w.ssid == arg) else {
                return Act::None;
            };
            if w.connected {
                Act::Msg(format!("Already connected to {arg}."))
            } else if w.saved {
                Act::job(
                    &format!("Connecting to {arg}"),
                    &["nmcli", "connection", "up", "id", arg],
                )
            } else if !w.secure {
                connect(arg, "", false)
            } else {
                Act::Form(Form {
                    title: format!(" Connect to {arg} "),
                    fields: vec![FormField::secret("Password")],
                    sel: 0,
                    submit: Submit::WifiPassword(arg.into()),
                    note: "Enter connect · Esc cancel".into(),
                })
            }
        }
        ("wifi", Key::Del) => {
            let Some(w) = st.networks.iter().find(|w| w.ssid == arg) else {
                return Act::None;
            };
            if !w.saved {
                return Act::Msg(format!("{arg} isn't saved."));
            }
            Act::Confirm(Confirm::new(
                " Forget this network? ",
                &[&format!("  {arg}: its password is deleted.")],
                vec![
                    (
                        "Forget",
                        Act::run(&["nmcli", "connection", "delete", "id", arg]),
                    ),
                    ("Cancel", Act::None),
                ],
            ))
        }
        ("hidden", Key::Enter) => Act::Form(Form {
            title: " Other network ".into(),
            fields: vec![FormField::text("Name", ""), FormField::secret("Password")],
            sel: 0,
            submit: Submit::HiddenNetwork,
            note: "Tab next field · Enter connect · Esc cancel".into(),
        }),
        ("vpn", Key::Enter) => {
            let on = st.vpns.iter().any(|v| v.name == arg && v.active);
            Act::job(
                &format!("{} {arg}", if on { "Turning off" } else { "Turning on" }),
                &[
                    "nmcli",
                    "connection",
                    if on { "down" } else { "up" },
                    "id",
                    arg,
                ],
            )
        }
        ("vpn", Key::Del) => Act::Confirm(Confirm::new(
            " Remove this VPN? ",
            &[&format!("  {arg} is deleted from this computer.")],
            vec![
                (
                    "Remove",
                    Act::run(&["nmcli", "connection", "delete", "id", arg]),
                ),
                ("Cancel", Act::None),
            ],
        )),
        ("vpn-add", Key::Enter) => Act::Form(Form {
            title: " Add a WireGuard VPN ".into(),
            fields: vec![FormField::text("File", "~/")],
            sel: 0,
            submit: Submit::VpnFile,
            note: "The .conf file your VPN provider gave you · Enter add".into(),
        }),
        ("autoconnect", Key::Enter) => Act::run(&[
            "nmcli",
            "connection",
            "modify",
            &active,
            "connection.autoconnect",
            yes(!st.autoconnect),
        ]),
        ("metered", Key::Enter) => Act::run(&[
            "nmcli",
            "connection",
            "modify",
            &active,
            "connection.metered",
            yes(!st.metered),
        ]),
        ("firmware", Key::Enter) => {
            let Some((_, name, from)) = FIRMWARE.iter().find(|f| f.0 == arg) else {
                return Act::None;
            };
            let on = st.firmware.iter().any(|f| f == arg);
            let json = toggle_firmware(&st.firmware, arg);
            let (title, verb) = if on {
                ("Removing firmware", "Remove")
            } else {
                ("Installing firmware", "Install")
            };
            let lines: Vec<String> = if on {
                vec![format!("  {name} is removed at the next rebuild.")]
            } else {
                vec![
                    format!("  {name}: downloaded {from}"),
                    "  to this computer (Broadcom doesn't allow passing it on).".into(),
                ]
            };
            let mut lines: Vec<&str> = lines.iter().map(|l| l.as_str()).collect();
            lines.push("  Asks for the admin password, then rebuilds (a few minutes).");
            Act::Confirm(Confirm::new(
                &format!(" {verb} firmware? "),
                &lines,
                vec![
                    (verb, Act::admin(title, &["set", "firmware", &json], None)),
                    ("Cancel", Act::None),
                ],
            ))
        }
        _ => Act::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_choices() {
        assert_eq!(parse_firmware(Some(r#"["b43","nope"]"#)), vec!["b43"]);
        assert!(parse_firmware(None).is_empty());
        assert!(parse_firmware(Some("true")).is_empty());
        let none: Vec<String> = vec![];
        assert_eq!(toggle_firmware(&none, "b43"), r#"["b43"]"#);
        let both = vec!["b43".to_string(), "broadcom-bt".to_string()];
        assert_eq!(toggle_firmware(&both, "b43"), r#"["broadcom-bt"]"#);
        assert_eq!(
            toggle_firmware(&["b43".to_string()], "broadcom-bt"),
            r#"["b43","broadcom-bt"]"#
        );
    }

    #[test]
    fn wifi_list() {
        let saved = vec![Conn {
            name: "Flat 4B".into(),
            kind: "802-11-wireless".into(),
            active: false,
        }];
        let list =
            "*:Home\\:5G:80:WPA2\n :Flat 4B:40:WPA2\n :Flat 4B:55:WPA2\n ::70:WPA2\n :Cafe:30:\n";
        let w = parse_wifi(list, &saved);
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].ssid, "Home:5G");
        assert!(w[0].connected);
        assert_eq!(w[1].ssid, "Flat 4B");
        assert_eq!(w[1].signal, 55);
        assert!(w[1].saved);
        assert!(!w[2].secure);
    }
}
