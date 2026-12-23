//! What a taskbar would show: time, date, battery, network, volume.

use std::process::{Command, Stdio};

/// Time and date in the local zone and language (one `date` run).
pub fn clock() -> (String, String) {
    let out = Command::new("date")
        .arg("+%H:%M%n%a %d %b")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut lines = out.lines();
    let time = lines.next().unwrap_or_default().trim().to_string();
    let date = lines.next().unwrap_or_default().trim().to_string();
    (time, date)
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

/// Runs `cmd`, giving up after two seconds: a busy NetworkManager or
/// PipeWire must not hold the menu up.
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        out.read_to_string(&mut s).ok();
        s
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            _ => {
                child.kill().ok();
                child.wait().ok();
                return None;
            }
        }
    };
    let text = reader.join().ok()?;
    status.success().then_some(text)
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

/// The Entropy_OS commit an update would bring, when the daily check found
/// one (nix/modules/updates.nix).
pub fn update_waiting() -> Option<String> {
    std::fs::read_to_string("/var/lib/entropy/update-available")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
