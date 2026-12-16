//! What a taskbar would show: time, date, battery, network, volume.

use std::process::{Command, Stdio};

pub fn clock() -> (String, String) {
    let out = |fmt: &str| {
        Command::new("date")
            .arg(format!("+{fmt}"))
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    (out("%H:%M"), out("%a %d %b"))
}

pub fn battery() -> Option<String> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("BAT") {
            continue;
        }
        let cap = std::fs::read_to_string(e.path().join("capacity")).ok()?;
        let state = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        let plus = if state.trim() == "Charging" { "+" } else { "" };
        return Some(format!("bat {}%{plus}", cap.trim()));
    }
    None
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

pub fn network() -> Option<String> {
    let out = run(
        "nmcli",
        &["-t", "-f", "NAME,TYPE", "connection", "show", "--active"],
    )?;
    let name = out
        .lines()
        .filter_map(|l| l.rsplit_once(':'))
        .find(|(_, t)| *t != "loopback")
        .map(|(n, _)| n.to_string());
    Some(name.unwrap_or_else(|| "offline".into()))
}

pub fn volume() -> Option<String> {
    let out = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
    let mut parts = out.split_whitespace().skip(1);
    let v: f32 = parts.next()?.parse().ok()?;
    let muted = out.contains("MUTED");
    Some(format!(
        "vol {}%{}",
        (v * 100.0).round() as i32,
        if muted { " muted" } else { "" }
    ))
}
