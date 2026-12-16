//! The pages that show and change the computer itself (Sound, Network,
//! Bluetooth, Power, Displays, Users, Backups & updates), as opposed to the
//! shell's own settings. They read the system in the background, act at once
//! (no ^S, except where a page says so), and hand anything that needs the
//! admin password to `entropy-system` through pkexec.

pub mod bluetooth;
pub mod display;
pub mod network;
pub mod power;
pub mod sound;
pub mod updates;
pub mod users;

use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::Instant,
};

/// The pages this module draws.
pub const PAGES: &[&str] = &[
    "display",
    "sound",
    "network",
    "bluetooth",
    "power",
    "updates",
    "users",
];

/// A command's standard output, if it ran and succeeded.
pub fn out(cmd: &str, args: &[&str]) -> Option<String> {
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

/// Whether a command is on the PATH.
pub fn have(cmd: &str) -> bool {
    which(cmd).is_some()
}

pub fn which(cmd: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(cmd))
        .find(|p| p.is_file())
}

/// Splits one line of `nmcli -t` / `bluetoothctl`-style terse output on `:`,
/// honouring `\:` and `\\` escapes.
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

/// Removes terminal colour codes and carriage returns (bluetoothctl's output).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c == '\x01' || c == '\x02' || c == '\r' {
        } else {
            out.push(c);
        }
    }
    out
}

/// The root helper, by its resolved store path: the polkit action names that
/// path, so pkexec shows our message and keeps the password for a while.
pub fn helper() -> Option<String> {
    which("entropy-system").map(|p| std::fs::canonicalize(&p).unwrap_or(p).display().to_string())
}

/// NixOS's setuid pkexec. The one in polkit's package, which a session's
/// PATH can find first, refuses to run ("pkexec must be setuid root").
pub fn pkexec() -> String {
    let wrapper = "/run/wrappers/bin/pkexec";
    if std::path::Path::new(wrapper).exists() {
        wrapper
    } else {
        "pkexec"
    }
    .to_string()
}

/// `/etc/nixos/entropy.json`'s value for `key`, as text ("" if unset).
pub fn system_setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string("/etc/nixos/entropy.json").ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get(key).map(|x| match x {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

/// A key pressed on a system page row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Enter,
    Left,
    Right,
    Del,
    Char(char),
}

/// What a page asks Settings to do.
pub enum Act {
    None,
    /// A quick command; the page is read again after it.
    Run(Vec<String>),
    /// A slower command, shown in a popup with its output.
    Job(Job),
    Form(Form),
    Confirm(Confirm),
    /// Leave the screen to a command (passwd) and come back.
    Terminal(Vec<String>),
    Msg(String),
    /// Keep the displays as just applied (saves displays.toml).
    DisplayKeep,
    /// Put the displays back as they were before ^S.
    DisplayRevert,
}

impl Act {
    pub fn run(argv: &[&str]) -> Act {
        Act::Run(argv.iter().map(|s| s.to_string()).collect())
    }

    /// The root helper through pkexec: the admin password is asked for.
    pub fn admin(title: &str, args: &[&str], stdin: Option<String>) -> Act {
        match helper() {
            Some(h) => {
                let mut argv = vec![pkexec(), h];
                argv.extend(args.iter().map(|s| s.to_string()));
                Act::Job(Job::new(title, argv, stdin, JobKind::Admin))
            }
            None => Act::Msg(
                "entropy-system isn't installed, so Settings can't change the system.".into(),
            ),
        }
    }

    pub fn job(title: &str, argv: &[&str]) -> Act {
        Act::Job(Job::new(
            title,
            argv.iter().map(|s| s.to_string()).collect(),
            None,
            JobKind::Plain,
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobKind {
    Plain,
    /// pkexec + entropy-system: exit 126/127 mean no password or not allowed.
    Admin,
    /// bluetoothctl driven over stdin to pair with a device.
    Pair(String),
}

/// A command running in the background, shown in a popup.
pub struct Job {
    pub title: String,
    pub argv: Vec<String>,
    pub stdin: Option<String>,
    pub kind: JobKind,
    pub lines: Vec<String>,
    /// Set when it ends: Ok, or the reason it failed.
    pub done: Option<Result<(), String>>,
    /// A yes/no question from the command (a pairing code to confirm).
    pub question: Option<String>,
    pub started: Instant,
}

impl Job {
    pub fn new(title: &str, argv: Vec<String>, stdin: Option<String>, kind: JobKind) -> Self {
        Self {
            title: title.into(),
            argv,
            stdin,
            kind,
            lines: Vec::new(),
            done: None,
            question: None,
            started: Instant::now(),
        }
    }
}

/// A small form: labelled text fields and ‹ choices ›.
#[derive(Clone, Debug)]
pub struct Form {
    pub title: String,
    pub fields: Vec<FormField>,
    pub sel: usize,
    pub submit: Submit,
    pub note: String,
}

#[derive(Clone, Debug)]
pub struct FormField {
    pub label: String,
    pub value: String,
    pub secret: bool,
    /// When set, ←→ pick from these instead of typing.
    pub choices: Vec<String>,
}

impl FormField {
    pub fn text(label: &str, value: &str) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            secret: false,
            choices: Vec::new(),
        }
    }
    pub fn secret(label: &str) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            secret: true,
            choices: Vec::new(),
        }
    }
    pub fn choice(label: &str, choices: &[&str]) -> Self {
        Self {
            label: label.into(),
            value: choices[0].into(),
            secret: false,
            choices: choices.iter().map(|s| s.to_string()).collect(),
        }
    }
}

/// What a submitted form does.
#[derive(Clone, Debug)]
pub enum Submit {
    WifiPassword(String),
    HiddenNetwork,
    VpnFile,
    AddUser,
    FullName(String),
}

impl Form {
    pub fn values(&self) -> Vec<String> {
        self.fields.iter().map(|f| f.value.clone()).collect()
    }

    pub fn done(&self) -> Act {
        let v = self.values();
        match &self.submit {
            Submit::WifiPassword(ssid) => network::connect(ssid, &v[0], false),
            Submit::HiddenNetwork => network::connect(&v[0], &v[1], true),
            Submit::VpnFile => network::import_vpn(&v[0]),
            Submit::AddUser => users::add(&v[0], &v[1], &v[2], &v[3]),
            Submit::FullName(user) => users::full_name(user, &v[0]),
        }
    }
}

/// A question with buttons. With a deadline, a button is chosen by itself
/// when time runs out (the display revert).
pub struct Confirm {
    pub title: String,
    pub lines: Vec<String>,
    pub buttons: Vec<(String, Act)>,
    pub sel: usize,
    pub deadline: Option<(Instant, usize)>,
}

impl Confirm {
    pub fn new(title: &str, lines: &[&str], buttons: Vec<(&str, Act)>) -> Self {
        Self {
            title: title.into(),
            lines: lines.iter().map(|s| s.to_string()).collect(),
            buttons: buttons
                .into_iter()
                .map(|(l, a)| (l.to_string(), a))
                .collect(),
            sel: 0,
            deadline: None,
        }
    }
}

/// What each page read from the system last.
#[derive(Default)]
pub struct Sys {
    pub sound: Option<sound::State>,
    pub network: Option<network::State>,
    pub bluetooth: Option<bluetooth::State>,
    pub power: Option<power::State>,
    pub display: Option<display::State>,
    pub users: Option<users::State>,
    pub updates: Option<updates::State>,
}

/// One page's reading, sent back from the background thread.
pub enum Probe {
    Sound(sound::State),
    Network(network::State),
    Bluetooth(bluetooth::State),
    Power(power::State),
    Display(display::State),
    Users(users::State),
    Updates(updates::State),
}

/// Reads a page (runs on a background thread).
pub fn probe(page: &str) -> Option<Probe> {
    Some(match page {
        "sound" => Probe::Sound(sound::probe()),
        "network" => Probe::Network(network::probe()),
        "bluetooth" => Probe::Bluetooth(bluetooth::probe()),
        "power" => Probe::Power(power::probe()),
        "display" => Probe::Display(display::probe()),
        "users" => Probe::Users(users::probe()),
        "updates" => Probe::Updates(updates::probe()),
        _ => return None,
    })
}

impl Sys {
    pub fn store(&mut self, p: Probe) {
        match p {
            Probe::Sound(s) => self.sound = Some(s),
            Probe::Network(s) => self.network = Some(s),
            Probe::Bluetooth(s) => self.bluetooth = Some(s),
            Probe::Power(s) => self.power = Some(s),
            Probe::Display(s) => {
                // Keep unapplied edits; take the new reading otherwise.
                match &mut self.display {
                    Some(d) if d.dirty() => d.live = s.live,
                    _ => self.display = Some(s),
                }
            }
            Probe::Users(s) => self.users = Some(s),
            Probe::Updates(s) => self.updates = Some(s),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_split() {
        assert_eq!(terse(r"*:Home\:5G:80"), vec!["*", "Home:5G", "80"]);
        assert_eq!(terse(r"a\\b:"), vec![r"a\b", ""]);
    }

    #[test]
    fn ansi() {
        assert_eq!(
            strip_ansi("\x1b[0;94m[bluetooth]\x1b[0m# hi\r"),
            "[bluetooth]# hi"
        );
    }
}
