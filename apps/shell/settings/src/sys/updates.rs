//! Settings › Backups & updates: system versions (NixOS generations) with
//! roll back, updating from the installed flake, and backups (not yet: they
//! need the installer's btrfs layout).

use super::{Act, Confirm, Key};
use crate::pages::{Field, Row};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Version {
    pub number: u32,
    /// Seconds since 1970.
    pub built: u64,
    /// `built` as a local date, worked out when read.
    pub when: String,
    pub nixos: String,
    pub running: bool,
    /// The one the computer starts next time.
    pub next: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub versions: Vec<Version>,
    /// /etc/nixos is a flake that reads entropy.json, so updates can run.
    pub can_update: bool,
    pub home_btrfs: bool,
}

pub fn probe() -> State {
    let profiles = Path::new("/nix/var/nix/profiles");
    let running = std::fs::canonicalize("/run/current-system").ok();
    let next = std::fs::canonicalize(profiles.join("system")).ok();
    let mut versions = Vec::new();
    for e in std::fs::read_dir(profiles).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(n) = name
            .strip_prefix("system-")
            .and_then(|r| r.strip_suffix("-link"))
            .and_then(|n| n.parse().ok())
        else {
            continue;
        };
        let target = std::fs::canonicalize(e.path()).ok();
        let built = std::fs::symlink_metadata(e.path())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let nixos = std::fs::read_to_string(e.path().join("nixos-version"))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        versions.push(Version {
            number: n,
            built,
            when: date(built),
            nixos,
            running: target.is_some() && target == running,
            next: target.is_some() && target == next,
        });
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.number));
    let flake = std::fs::read_to_string("/etc/nixos/flake.nix").unwrap_or_default();
    let fs = super::out("stat", &["-f", "-c", "%T", "/home"]).unwrap_or_default();
    State {
        versions,
        can_update: flake.contains("entropy.json"),
        home_btrfs: fs.trim() == "btrfs",
    }
}

/// "16 Dec 2026, 09:14" in local time (via `date`, which knows the zone).
pub fn date(secs: u64) -> String {
    super::out("date", &["-d", &format!("@{secs}"), "+%d %b %Y, %H:%M"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![
        Row::Blank,
        Row::Head("UPDATES".into(), String::new()),
        Row::Blank,
    ];
    let Some(st) = st else {
        rows.push(Row::Note("Reading the system versions…".into()));
        return rows;
    };
    if let Some(v) = st.versions.iter().find(|v| v.running) {
        rows.push(Row::Info(
            "Running".into(),
            format!("version {} · NixOS {}", v.number, v.nixos),
        ));
    }
    if st.can_update {
        rows.push(Row::Item {
            glyph: "◆".into(),
            name: "Update now…".into(),
            kind: String::new(),
            note: "fetches the newest Entropy_OS and rebuilds".into(),
            field: Field::Sys("update".into()),
        });
        match entropy_shell::status::update_waiting() {
            Some(rev) => rows.push(Row::Info(
                "Waiting".into(),
                format!("a newer Entropy_OS ({})", &rev[..rev.len().min(7)]),
            )),
            None => rows.push(Row::Note(
                "Checked daily; a red mark on the dock's clock means an update is waiting.".into(),
            )),
        }
    } else {
        rows.push(Row::Note(
            "Updates need an installed system (/etc/nixos with the Entropy_OS".into(),
        ));
        rows.push(Row::Note(
            "flake). A live session runs what is on the USB stick.".into(),
        ));
    }
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "SYSTEM VERSIONS".into(),
        "every change keeps the one before · Enter to go back".into(),
    ));
    rows.push(Row::Blank);
    if st.versions.is_empty() {
        rows.push(Row::Note("No earlier versions on this computer.".into()));
    }
    for v in st.versions.iter().take(20) {
        let note = match (v.running, v.next) {
            (true, true) => "● running".to_string(),
            (true, false) => "● running · not next start".into(),
            (false, true) => "starts next time".into(),
            _ => String::new(),
        };
        rows.push(Row::Item {
            glyph: String::new(),
            name: format!("{:>3}  {}", v.number, v.when),
            kind: String::new(),
            note,
            field: Field::Sys(format!("ver:{}", v.number)),
        });
    }
    if st.versions.len() > 20 {
        rows.push(Row::Note(format!("and {} older", st.versions.len() - 20)));
    }
    if st.versions.len() > 2 {
        rows.push(Row::Item {
            glyph: String::new(),
            name: "Remove old versions…".into(),
            kind: String::new(),
            note: "frees disk space".into(),
            field: Field::Sys("keep".into()),
        });
    }
    rows.push(Row::Note(
        "Older versions are also in the boot menu.".into(),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Head("BACKUPS".into(), "home folder".into()));
    rows.push(Row::Blank);
    rows.push(Row::Note(
        "Hourly snapshots of the home folder need the btrfs disk layout".into(),
    ));
    rows.push(Row::Note(if st.home_btrfs {
        "(this computer has it). Settings will turn them on with btrbk.".into()
    } else {
        "the installer sets up; then they are switched on here (btrbk).".into()
    }));
    rows
}

pub fn key(st: &Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    if k != Key::Enter {
        return Act::None;
    }
    if let Some(n) = field.strip_prefix("ver:") {
        let Some(v) = st.versions.iter().find(|v| v.number.to_string() == n) else {
            return Act::None;
        };
        if v.running && v.next {
            return Act::Msg("This is the version running now.".into());
        }
        return Act::Confirm(Confirm::new(
            &format!(" Go back to version {n}? "),
            &[
                &format!("  The system goes back to {}.", v.when),
                "  Your files and settings are not touched, and the newer",
                "  versions stay in the list. Needs the admin password.",
            ],
            vec![
                (
                    "Now",
                    Act::admin(&format!("Switching to version {n}"), &["rollback", n], None),
                ),
                (
                    "From the next start",
                    Act::admin(
                        &format!("Starting version {n} next time"),
                        &["boot", n],
                        None,
                    ),
                ),
                ("Cancel", Act::None),
            ],
        ));
    }
    match field {
        "update" => Act::Confirm(Confirm::new(
            " Update Entropy_OS? ",
            &[
                "  Fetches the newest version and rebuilds the system. It can",
                "  take a while; the current version stays in the list.",
            ],
            vec![
                ("Update", Act::admin("Updating", &["update"], None)),
                ("Cancel", Act::None),
            ],
        )),
        "keep" => Act::Confirm(Confirm::new(
            " Remove old versions ",
            &["  Keeps the newest ones and deletes the rest from the boot menu."],
            vec![
                (
                    "Keep the newest 5",
                    Act::admin("Removing old versions", &["keep", "5"], None),
                ),
                (
                    "Keep the newest 10",
                    Act::admin("Removing old versions", &["keep", "10"], None),
                ),
                ("Cancel", Act::None),
            ],
        )),
        _ => Act::None,
    }
}
