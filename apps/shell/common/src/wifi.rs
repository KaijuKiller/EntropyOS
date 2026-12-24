//! Wi-Fi through NetworkManager (`nmcli`), for Settings ▸ Network and the
//! installer: the adapter's state in plain words, and the networks in reach.

use std::process::{Command, Stdio};

fn out(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Splits one line of `nmcli -t` output on its unescaped colons.
pub fn terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut esc = false;
    for ch in line.chars() {
        match (esc, ch) {
            (true, c) => {
                out.last_mut().unwrap().push(c);
                esc = false;
            }
            (false, '\\') => esc = true,
            (false, ':') => out.push(String::new()),
            (false, c) => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// What NetworkManager and the kernel say about the Wi-Fi adapter.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adapter {
    /// NetworkManager is running.
    pub nm: bool,
    /// NetworkManager has a Wi-Fi device.
    pub present: bool,
    /// The kernel has a wireless interface (a driver is loaded), whatever
    /// NetworkManager makes of it.
    pub kernel: bool,
    /// The device's state: "disconnected", "connected", "unavailable"...
    pub state: String,
    /// Not blocked by a switch or key on the computer.
    pub hw_on: bool,
    /// Turned on in software (Settings, airplane mode).
    pub sw_on: bool,
}

pub fn adapter() -> Adapter {
    let mut a = Adapter {
        kernel: std::fs::read_dir("/sys/class/net").is_ok_and(|d| {
            d.flatten().any(|e| e.path().join("wireless").exists())
        }),
        ..Default::default()
    };
    if let Some(r) = out("nmcli", &["-t", "-f", "WIFI-HW,WIFI", "radio"]) {
        a.nm = true;
        let f = terse(r.trim());
        a.hw_on = f.first().is_some_and(|x| x == "enabled");
        a.sw_on = f.get(1).is_some_and(|x| x == "enabled");
    }
    for f in out("nmcli", &["-t", "-f", "TYPE,STATE", "device"])
        .unwrap_or_default()
        .lines()
        .map(terse)
    {
        if f.len() >= 2 && f[0] == "wifi" {
            a.present = true;
            a.state = f[1].clone();
            if f[1].starts_with("connected") {
                break;
            }
        }
    }
    a
}

/// Why no networks can be listed, in plain words; None when Wi-Fi works.
/// `found` is how many networks are in the list.
pub fn problem(a: &Adapter, found: usize) -> Option<String> {
    if !a.nm {
        return Some("NetworkManager isn't running, so Wi-Fi can't be used.".into());
    }
    if !a.present {
        return Some(if a.kernel {
            "The Wi-Fi adapter has a driver but NetworkManager can't use it.".into()
        } else {
            "No Wi-Fi adapter found. If this computer has Wi-Fi, Entropy_OS doesn't \
             have its driver yet."
                .into()
        });
    }
    if !a.hw_on {
        return Some(
            "Wi-Fi is switched off on the computer itself: a switch, or a key \
             (often Fn with an aeroplane or antenna)."
                .into(),
        );
    }
    if !a.sw_on {
        return Some("Wi-Fi is turned off.".into());
    }
    if a.state == "unavailable" {
        return Some(
            "The Wi-Fi adapter isn't ready: it may need firmware Entropy_OS \
             doesn't have."
                .into(),
        );
    }
    (found == 0).then(|| "Searching… no networks found yet.".into())
}

/// A network in reach.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub ssid: String,
    /// 0–100.
    pub signal: u32,
    pub secure: bool,
    pub connected: bool,
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`: one entry per
/// name (the strongest), connected first, then by signal.
pub fn parse_list(list: &str) -> Vec<Network> {
    let mut out: Vec<Network> = Vec::new();
    for f in list.lines().map(terse) {
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let n = Network {
            ssid: f[1].clone(),
            signal: f[2].parse().unwrap_or(0),
            secure: !f[3].is_empty() && f[3] != "--",
            connected: f[0] == "*",
        };
        match out.iter_mut().find(|x| x.ssid == n.ssid) {
            Some(x) => {
                x.connected |= n.connected;
                x.signal = x.signal.max(n.signal);
            }
            None => out.push(n),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)));
    out
}

/// The networks NetworkManager has seen (`rescan`: ask it to look again
/// first, which takes a few seconds).
pub fn networks(rescan: bool) -> Vec<Network> {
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
            if rescan { "yes" } else { "no" },
        ],
    )
    .unwrap_or_default();
    parse_list(&list)
}

/// Signal as bars, for lists.
pub fn bars(signal: u32) -> &'static str {
    match signal {
        67.. => "▂▄▆",
        34..67 => "▂▄ ",
        _ => "▂  ",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_problems() {
        let l = parse_list("*:Home\\:5G:80:WPA2\n:Home\\:5G:60:WPA2\n:Cafe:40:\n::90:WPA2\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].ssid, "Home:5G");
        assert!(l[0].connected && l[0].secure);
        assert!(!l[1].secure);

        let ok = Adapter {
            nm: true,
            present: true,
            kernel: true,
            state: "disconnected".into(),
            hw_on: true,
            sw_on: true,
        };
        assert_eq!(problem(&ok, 3), None);
        assert!(problem(&ok, 0).unwrap().starts_with("Searching"));
        let none = Adapter {
            present: false,
            kernel: false,
            ..ok.clone()
        };
        assert!(problem(&none, 0).unwrap().contains("driver"));
        let blocked = Adapter {
            hw_on: false,
            ..ok.clone()
        };
        assert!(problem(&blocked, 0).unwrap().contains("switched off"));
        let fw = Adapter {
            state: "unavailable".into(),
            ..ok
        };
        assert!(problem(&fw, 0).unwrap().contains("firmware"));
    }
}
