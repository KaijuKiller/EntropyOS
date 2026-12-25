//! entropy-install: puts Entropy_OS on this computer. A terminal app laid out
//! like Settings: a top bar, the steps down the side, the page, a status line
//! and the keys.
//!
//!   Network → Disk → You → Time zone → Browser → Install
//!
//! Network is optional (everything is on the USB stick); Wi-Fi joined there
//! is copied to the new system. When the computer is already online, the
//! installer opens on Disk.
//!
//! The work is done by `entropy-install-run` (root, through sudo; see
//! nix/iso/installer.nix): `probe` lists the disks, `install` takes the
//! choices as JSON on stdin and reports `STEP n text` lines as it goes.
//! ENTROPY_INSTALL_RUN names another helper (for tests).

use std::{
    io::{self, BufRead, Write},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use entropy_shell::{
    Palette, Rgb,
    wifi::{self, Adapter, Network},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use serde::Deserialize;

const STEPS: [&str; 6] = ["Network", "Disk", "You", "Time zone", "Browser", "Install"];
const NET: usize = 0;
const DISK: usize = 1;
const YOU: usize = 2;
const ZONE: usize = 3;
const BROWSER: usize = 4;
const INSTALL: usize = 5;
/// What the copy needs, with room to spare.
const MIN_BYTES: u64 = 24 << 30;
const INSTALL_STEPS: [&str; 6] = [
    "Checking",
    "Making partitions",
    "Formatting",
    "Copying Entropy_OS",
    "Setting up your account",
    "Finishing",
];

fn c(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
struct Disk {
    path: String,
    size: u64,
    #[serde(default)]
    model: String,
    #[serde(default)]
    tran: String,
    #[serde(default)]
    removable: bool,
    #[serde(default)]
    boot_medium: bool,
    #[serde(default)]
    gpt: bool,
    #[serde(default)]
    parts: u32,
    #[serde(default)]
    os: String,
    #[serde(default)]
    free: u64,
}

impl Disk {
    fn usable(&self) -> bool {
        !self.boot_medium && self.size >= MIN_BYTES
    }
    /// Room for Entropy_OS next to what's there.
    fn can_share(&self) -> bool {
        self.gpt && self.parts > 0 && self.free >= MIN_BYTES
    }
    fn label(&self) -> String {
        let name = self.path.trim_start_matches("/dev/");
        let model = if self.model.is_empty() {
            "Disk"
        } else {
            &self.model
        };
        format!("{model} ({name})")
    }
    fn what(&self) -> String {
        if self.boot_medium {
            "this USB stick".into()
        } else if self.os.is_empty() {
            "empty".into()
        } else if self.os == "other" {
            "has partitions".into()
        } else {
            self.os.clone()
        }
    }
}

pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Erase,
    Share,
}

#[derive(Clone, Copy, PartialEq)]
enum Browser {
    Ladybird,
    Firefox,
}

/// The fields of the You page, in order.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Field {
    Name,
    User,
    Pass,
    Pass2,
    SameKey,
    Key,
    Key2,
}

#[derive(Default)]
struct Account {
    name: String,
    user: String,
    /// The user name was typed, so the full name no longer fills it in.
    user_edited: bool,
    pass: String,
    pass2: String,
    /// The disk password is the login password.
    same_key: bool,
    key: String,
    key2: String,
}

/// What the Network page shows, read in the background.
#[derive(Clone, Default)]
struct Net {
    adapter: Adapter,
    networks: Vec<Network>,
    /// How this computer is online now ("Wi-Fi: Home", "Ethernet"), if it is.
    online: Option<String>,
}

fn read_net(rescan: bool) -> Net {
    let networks = wifi::networks(rescan);
    let adapter = wifi::adapter();
    let mut online = None;
    if let Ok(o) = Command::new("nmcli")
        .args(["-t", "-f", "TYPE,STATE,CONNECTION", "device"])
        .stderr(Stdio::null())
        .output()
    {
        for f in String::from_utf8_lossy(&o.stdout).lines().map(wifi::terse) {
            if f.len() >= 3 && f[1] == "connected" {
                match f[0].as_str() {
                    "wifi" => online = Some(format!("Wi-Fi: {}", f[2])),
                    "ethernet" if online.is_none() => online = Some("Ethernet (cable)".into()),
                    _ => {}
                }
            }
        }
    }
    Net {
        adapter,
        networks,
        online,
    }
}

/// The Network page's password prompt, and a join in progress.
enum Join {
    No,
    Password { ssid: String, pass: String },
    Going(String),
}

enum Run {
    /// Choosing.
    No,
    /// The helper is working: the step it's on and its last lines.
    Going {
        rx: Receiver<String>,
        step: usize,
        log: Vec<String>,
    },
    Done,
    Failed(String),
}

struct App {
    pal: Palette,
    step: usize,
    net: Net,
    /// The background reader's results, and when it last ran.
    net_rx: Receiver<Net>,
    net_tx: Sender<Net>,
    net_at: Instant,
    net_reading: bool,
    join: Join,
    /// Results of joining: Ok(ssid) or Err(why).
    join_rx: Option<Receiver<Result<String, String>>>,
    disks: Vec<Disk>,
    probe_error: Option<String>,
    /// Selected row on the current page.
    sel: usize,
    disk: Option<usize>,
    mode: Mode,
    encrypt: bool,
    acct: Account,
    zones: Vec<String>,
    zone_filter: String,
    zone: String,
    browser: Browser,
    message: String,
    confirm: bool,
    run: Run,
    quit: bool,
}

fn helper() -> Command {
    match std::env::var("ENTROPY_INSTALL_RUN") {
        Ok(cmd) => Command::new(cmd),
        Err(_) if rustix::process::geteuid().is_root() => Command::new("entropy-install-run"),
        Err(_) => {
            let mut c = Command::new("sudo");
            c.args(["-n", "entropy-install-run"]);
            c
        }
    }
}

fn probe() -> Result<Vec<Disk>, String> {
    let out = helper()
        .arg("probe")
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("can't run entropy-install-run: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("bad disk list: {e}"))
}

fn time_zones() -> Vec<String> {
    // tzdata's list of zones, one per region (no old aliases).
    let mut z: Vec<String> = ["/etc/zoneinfo", "/usr/share/zoneinfo"]
        .iter()
        .find_map(|d| std::fs::read_to_string(format!("{d}/zone1970.tab")).ok())
        .map(|tab| {
            tab.lines()
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split('\t').nth(2).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if z.is_empty() {
        z = Command::new("timedatectl")
            .arg("list-timezones")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect())
            .unwrap_or_default();
    }
    z.push("UTC".into());
    z.sort();
    z.dedup();
    z
}

/// A user name from a full name: its first word, lower case, letters only.
fn user_from(name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("");
    let mut u: String = first
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .take(32)
        .collect();
    if u.starts_with(|c: char| c.is_ascii_digit()) {
        u.insert(0, 'u');
    }
    u
}

fn valid_user(u: &str) -> bool {
    let mut cs = u.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_lowercase() || c == '_')
        && u.len() <= 32
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && !["root", "nixos", "nobody", "greeter"].contains(&u)
}

impl App {
    fn new() -> Self {
        let (disks, probe_error) = match probe() {
            Ok(d) => (d, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let zone = std::fs::read_link("/etc/localtime")
            .ok()
            .and_then(|p| {
                let s = p.to_string_lossy().to_string();
                s.split_once("zoneinfo/").map(|(_, z)| z.to_string())
            })
            .unwrap_or_else(|| "UTC".into());
        let disk = disks.iter().position(Disk::usable);
        let (net_tx, net_rx) = channel();
        let net = read_net(false);
        // Already online (a cable, or Wi-Fi joined in the live session): the
        // Network step is done, so start on Disk.
        let step = if net.online.is_some() { DISK } else { NET };
        let mut app = App {
            pal: Palette::load(),
            step,
            net,
            net_rx,
            net_tx,
            net_at: Instant::now(),
            net_reading: false,
            join: Join::No,
            join_rx: None,
            disks,
            probe_error,
            sel: 0,
            disk,
            mode: Mode::Erase,
            encrypt: false,
            acct: Account {
                same_key: true,
                ..Default::default()
            },
            zones: time_zones(),
            zone_filter: String::new(),
            zone,
            browser: Browser::Ladybird,
            message: String::new(),
            confirm: false,
            run: Run::No,
            quit: false,
        };
        app.sel = if step == DISK { app.disk.unwrap_or(0) } else { 0 };
        app.fit_mode();
        if step == NET {
            app.read_net_soon(true);
        }
        app
    }

    /// Reads the network state in the background (`rescan`: look again for
    /// Wi-Fi, which takes a few seconds).
    fn read_net_soon(&mut self, rescan: bool) {
        if self.net_reading {
            return;
        }
        self.net_reading = true;
        self.net_at = Instant::now();
        let tx = self.net_tx.clone();
        std::thread::spawn(move || {
            tx.send(read_net(rescan)).ok();
        });
    }

    /// Joins a Wi-Fi network in the background; the password goes to nmcli
    /// on stdin.
    fn join_wifi(&mut self, ssid: String, pass: Option<String>) {
        let (tx, rx) = channel();
        self.join = Join::Going(ssid.clone());
        self.join_rx = Some(rx);
        std::thread::spawn(move || {
            let mut cmd = Command::new("nmcli");
            if pass.is_some() {
                cmd.arg("--ask");
            }
            cmd.args(["device", "wifi", "connect", &ssid])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            let res = cmd.spawn().and_then(|mut child| {
                if let (Some(p), Some(mut stdin)) = (&pass, child.stdin.take()) {
                    writeln!(stdin, "{p}").ok();
                }
                child.wait_with_output()
            });
            let r = match res {
                Ok(o) if o.status.success() => Ok(ssid),
                Ok(o) => {
                    let e = String::from_utf8_lossy(&o.stderr).to_string();
                    Err(if e.contains("Secrets were required") || e.contains("802-1X") {
                        "Couldn't join: wrong password?".into()
                    } else {
                        format!(
                            "Couldn't join {ssid}: {}",
                            e.lines().last().unwrap_or("it failed").trim_start_matches("Error: ")
                        )
                    })
                }
                Err(e) => Err(format!("Couldn't run nmcli: {e}")),
            };
            tx.send(r).ok();
        });
    }

    /// Background results for the Network page.
    fn poll_net(&mut self) {
        while let Ok(n) = self.net_rx.try_recv() {
            self.net = n;
            self.net_reading = false;
            if self.step == NET {
                self.sel = self.sel.min(self.net.networks.len().saturating_sub(1));
            }
        }
        if let Some(rx) = &self.join_rx
            && let Ok(r) = rx.try_recv()
        {
            self.join_rx = None;
            self.join = Join::No;
            match r {
                Ok(ssid) => {
                    self.message = format!("Joined {ssid}; the new system will join it too.");
                }
                Err(e) => self.message = e,
            }
            self.read_net_soon(false);
        }
        if self.step == NET && self.net_at.elapsed() >= Duration::from_secs(4) {
            self.read_net_soon(false);
        }
    }

    fn chosen(&self) -> Option<&Disk> {
        self.disk.and_then(|i| self.disks.get(i))
    }

    /// Sharing needs room; erase otherwise.
    fn fit_mode(&mut self) {
        let share = self.chosen().is_some_and(Disk::can_share);
        if !share {
            self.mode = Mode::Erase;
        } else if self.chosen().is_some_and(|d| d.os == "Windows") {
            self.mode = Mode::Share;
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut f = vec![Field::Name, Field::User, Field::Pass, Field::Pass2];
        if self.encrypt {
            f.push(Field::SameKey);
            if !self.acct.same_key {
                f.extend([Field::Key, Field::Key2]);
            }
        }
        f
    }

    fn filtered_zones(&self) -> Vec<&String> {
        let f = self.zone_filter.to_lowercase();
        self.zones
            .iter()
            .filter(|z| f.is_empty() || z.to_lowercase().contains(&f))
            .collect()
    }

    /// Rows on the Disk page: the disks, then the options.
    fn disk_rows(&self) -> usize {
        self.disks.len() + 3
    }

    /// Why this page can't be left yet.
    fn problem(&self, step: usize) -> Option<String> {
        match step {
            DISK => match self.chosen() {
                None => Some("Choose the disk to install on.".into()),
                Some(d) if !d.usable() => Some("That disk can't be used.".into()),
                Some(d) if self.mode == Mode::Share && !d.can_share() => {
                    Some("There isn't enough free space on that disk.".into())
                }
                _ => None,
            },
            YOU => {
                let a = &self.acct;
                if a.name.trim().is_empty() {
                    Some("Type your name.".into())
                } else if a.name.contains(':') {
                    Some("A name can't contain ':'.".into())
                } else if !valid_user(&a.user) {
                    Some("User names: small letters, digits, - and _; starting with a letter.".into())
                } else if a.pass.is_empty() {
                    Some("Choose a password.".into())
                } else if a.pass != a.pass2 {
                    Some("The passwords don't match.".into())
                } else if self.encrypt && !a.same_key && a.key.is_empty() {
                    Some("Choose the disk password.".into())
                } else if self.encrypt && !a.same_key && a.key != a.key2 {
                    Some("The disk passwords don't match.".into())
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn plan(&self) -> serde_json::Value {
        let d = self.chosen().map(|d| d.path.clone()).unwrap_or_default();
        let a = &self.acct;
        let key = if a.same_key { &a.pass } else { &a.key };
        serde_json::json!({
            "disk": d,
            "mode": if self.mode == Mode::Erase { "erase" } else { "free" },
            "encrypt": self.encrypt,
            "passphrase": if self.encrypt { key.as_str() } else { "" },
            "fullname": a.name.trim(),
            "user": a.user,
            "password": a.pass,
            "timezone": self.zone,
            "browser": if self.browser == Browser::Firefox { "firefox" } else { "ladybird" },
        })
    }

    fn start(&mut self) {
        let plan = self.plan().to_string();
        let child = helper()
            .arg("install")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                self.run = Run::Failed(format!("can't run entropy-install-run: {e}"));
                return;
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(plan.as_bytes()).ok();
        }
        let (tx, rx) = channel();
        let stdout = child.stdout.take();
        std::thread::spawn(move || {
            if let Some(out) = stdout {
                for line in io::BufReader::new(out).lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            tx.send(if ok { "EXIT 0".into() } else { "EXIT 1".into() }).ok();
        });
        self.run = Run::Going {
            rx,
            step: 0,
            log: Vec::new(),
        };
    }

    fn poll(&mut self) {
        let Run::Going { rx, step, log } = &mut self.run else {
            return;
        };
        let mut next = None;
        while let Ok(line) = rx.try_recv() {
            if let Some(rest) = line.strip_prefix("STEP ") {
                if let Some((n, _)) = rest.split_once(' ') {
                    *step = n.parse::<usize>().unwrap_or(1).saturating_sub(1);
                }
            } else if let Some(e) = line.strip_prefix("ERROR ") {
                next = Some(Run::Failed(e.to_string()));
            } else if line == "DONE" {
                next = Some(Run::Done);
            } else if line == "EXIT 1" && next.is_none() {
                next = Some(Run::Failed(
                    "The installer stopped without saying why (details: /tmp/entropy-install.log)."
                        .into(),
                ));
            } else if !line.starts_with("EXIT") && !line.trim().is_empty() {
                log.push(line);
                if log.len() > 200 {
                    log.remove(0);
                }
            }
        }
        if let Some(n) = next {
            self.run = n;
        }
    }

    fn go(&mut self, to: usize) {
        if to > self.step
            && let Some(p) = self.problem(self.step)
        {
            self.message = p;
            return;
        }
        self.message.clear();
        self.step = to.min(STEPS.len() - 1);
        self.sel = match self.step {
            DISK => self.disk.unwrap_or(0),
            BROWSER => self.browser as usize,
            _ => 0,
        };
        if self.step == NET {
            self.read_net_soon(true);
        }
    }

    fn key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match &self.run {
            Run::Going { .. } => return,
            Run::Done => {
                match k.code {
                    KeyCode::Enter => {
                        Command::new("systemctl").arg("reboot").spawn().ok();
                        self.quit = true;
                    }
                    KeyCode::Esc | KeyCode::Char('q') => self.quit = true,
                    _ => {}
                }
                return;
            }
            Run::Failed(_) => {
                if matches!(k.code, KeyCode::Esc | KeyCode::Enter) {
                    self.run = Run::No;
                }
                return;
            }
            Run::No => {}
        }
        if ctrl && k.code == KeyCode::Char('q') {
            self.quit = true;
            return;
        }
        if self.confirm {
            match k.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    self.confirm = false;
                    self.start();
                }
                KeyCode::Char('n') | KeyCode::Esc => self.confirm = false,
                _ => {}
            }
            return;
        }
        if self.step == NET && !matches!(self.join, Join::No) {
            return self.key_join(k);
        }
        match k.code {
            KeyCode::Tab => return self.go(self.step + 1),
            KeyCode::BackTab => return self.go(self.step.saturating_sub(1)),
            KeyCode::Esc if self.step == ZONE && !self.zone_filter.is_empty() => {
                self.zone_filter.clear();
                return;
            }
            KeyCode::Esc => return self.go(self.step.saturating_sub(1)),
            _ => {}
        }
        match self.step {
            NET => self.key_net(k),
            DISK => self.key_disk(k),
            YOU => self.key_you(k),
            ZONE => self.key_zone(k),
            BROWSER => match k.code {
                KeyCode::Up | KeyCode::Down => self.sel = 1 - self.sel.min(1),
                KeyCode::Char(' ') | KeyCode::Enter => {
                    self.browser = if self.sel == 0 {
                        Browser::Ladybird
                    } else {
                        Browser::Firefox
                    };
                    if k.code == KeyCode::Enter {
                        self.go(INSTALL);
                    }
                }
                _ => {}
            },
            _ => {
                if k.code == KeyCode::Enter {
                    if let Some((i, p)) = (0..INSTALL).find_map(|i| self.problem(i).map(|p| (i, p))) {
                        self.step = i;
                        self.message = p;
                    } else {
                        self.confirm = true;
                    }
                }
            }
        }
    }

    fn key_net(&mut self, k: KeyEvent) {
        let n = self.net.networks.len();
        match k.code {
            KeyCode::Up if n > 0 => self.sel = (self.sel + n - 1) % n,
            KeyCode::Down if n > 0 => self.sel = (self.sel + 1) % n,
            KeyCode::Char('r') => {
                self.message = "Searching…".into();
                self.read_net_soon(true);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let Some(w) = self.net.networks.get(self.sel).cloned() else {
                    // Nothing to join: Enter goes on.
                    return self.go(DISK);
                };
                if w.connected {
                    return self.go(DISK);
                }
                self.message.clear();
                if w.secure {
                    self.join = Join::Password {
                        ssid: w.ssid,
                        pass: String::new(),
                    };
                } else {
                    self.join_wifi(w.ssid, None);
                }
            }
            _ => {}
        }
    }

    /// Typing a Wi-Fi password (or waiting while it joins).
    fn key_join(&mut self, k: KeyEvent) {
        let Join::Password { ssid, pass } = &mut self.join else {
            return; // joining: wait
        };
        match k.code {
            KeyCode::Esc => self.join = Join::No,
            KeyCode::Backspace => {
                pass.pop();
            }
            KeyCode::Enter if !pass.is_empty() => {
                let (ssid, pass) = (ssid.clone(), pass.clone());
                self.join_wifi(ssid, Some(pass));
            }
            KeyCode::Char(ch) => pass.push(ch),
            _ => {}
        }
    }

    fn key_disk(&mut self, k: KeyEvent) {
        let n = self.disk_rows();
        match k.code {
            KeyCode::Up => self.sel = (self.sel + n - 1) % n,
            KeyCode::Down => self.sel = (self.sel + 1) % n,
            KeyCode::Char(' ') | KeyCode::Enter => {
                let nd = self.disks.len();
                if self.sel < nd {
                    if self.disks[self.sel].usable() {
                        self.disk = Some(self.sel);
                        self.fit_mode();
                        self.message.clear();
                    } else {
                        self.message = if self.disks[self.sel].boot_medium {
                            "That's the USB stick Entropy_OS is running from.".into()
                        } else {
                            format!("Entropy_OS needs at least {}.", gb(MIN_BYTES))
                        };
                    }
                } else if self.sel == nd {
                    self.mode = Mode::Erase;
                } else if self.sel == nd + 1 {
                    if self.chosen().is_some_and(Disk::can_share) {
                        self.mode = Mode::Share;
                    } else {
                        self.message = format!(
                            "Needs {} of unpartitioned space on a GPT disk. In Windows, Disk Management › Shrink Volume makes room.",
                            gb(MIN_BYTES)
                        );
                    }
                } else {
                    self.encrypt = !self.encrypt;
                }
                if k.code == KeyCode::Enter && self.sel < nd && self.disk == Some(self.sel) {
                    self.sel = nd + if self.mode == Mode::Erase { 0 } else { 1 };
                }
            }
            _ => {}
        }
    }

    fn key_you(&mut self, k: KeyEvent) {
        let fields = self.fields();
        self.sel = self.sel.min(fields.len() - 1);
        let f = fields[self.sel];
        match k.code {
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(fields.len() - 1),
            KeyCode::Enter => {
                if self.sel + 1 < fields.len() {
                    self.sel += 1;
                } else {
                    self.go(ZONE);
                }
            }
            KeyCode::Char(' ') if f == Field::SameKey => self.acct.same_key = !self.acct.same_key,
            KeyCode::Backspace => {
                if let Some(s) = self.text(f) {
                    s.pop();
                }
                if f == Field::User {
                    self.acct.user_edited = true;
                }
            }
            KeyCode::Char(ch) => {
                if let Some(s) = self.text(f) {
                    s.push(ch);
                }
                if f == Field::User {
                    self.acct.user_edited = true;
                }
            }
            _ => {}
        }
        if f == Field::Name && !self.acct.user_edited {
            self.acct.user = user_from(&self.acct.name);
        }
    }

    fn text(&mut self, f: Field) -> Option<&mut String> {
        let a = &mut self.acct;
        Some(match f {
            Field::Name => &mut a.name,
            Field::User => &mut a.user,
            Field::Pass => &mut a.pass,
            Field::Pass2 => &mut a.pass2,
            Field::Key => &mut a.key,
            Field::Key2 => &mut a.key2,
            Field::SameKey => return None,
        })
    }

    fn key_zone(&mut self, k: KeyEvent) {
        let n = self.filtered_zones().len();
        match k.code {
            KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Down => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            KeyCode::PageUp => self.sel = self.sel.saturating_sub(10),
            KeyCode::PageDown => self.sel = (self.sel + 10).min(n.saturating_sub(1)),
            KeyCode::Enter => {
                if let Some(z) = self.filtered_zones().get(self.sel) {
                    self.zone = z.to_string();
                    self.go(BROWSER);
                }
            }
            KeyCode::Backspace => {
                self.zone_filter.pop();
                self.sel = 0;
            }
            KeyCode::Char(ch) => {
                self.zone_filter.push(ch);
                self.sel = 0;
            }
            _ => {}
        }
    }

    // ---- drawing -------------------------------------------------------

    fn draw(&self, f: &mut Frame) {
        let p = &self.pal;
        let area = f.area();
        f.render_widget(Block::default().style(Style::default().bg(c(p.base))), area);
        let [top, body, status, prompt] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let [side, main] =
            Layout::horizontal([Constraint::Length(20), Constraint::Min(20)]).areas(body);
        let white = Color::Rgb(255, 255, 255);
        let bold = Style::default().add_modifier(Modifier::BOLD);

        let title = match self.run {
            Run::No => format!("{} of {}  {}", self.step + 1, STEPS.len(), STEPS[self.step]),
            _ => "Installing".into(),
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" entropy_install ", bold.fg(white).bg(c(p.accent))),
                Span::styled(" │ ", Style::default().fg(c(p.bright))),
                Span::styled(title, bold.fg(c(p.text))),
            ]))
            .style(Style::default().bg(c(p.surface))),
            top,
        );

        let mut lines = vec![Line::from(Span::styled(" STEPS", bold.fg(c(p.accent))))];
        for (i, s) in STEPS.iter().enumerate() {
            let (mark, st) = if i == self.step && matches!(self.run, Run::No) {
                ("▸ ", bold.fg(white).bg(c(p.deep)))
            } else if i < self.step || !matches!(self.run, Run::No) {
                ("✓ ", Style::default().fg(c(p.muted)))
            } else {
                ("  ", Style::default().fg(c(p.text)))
            };
            lines.push(
                Line::from(vec![
                    Span::styled(format!(" {mark}"), st.fg(c(p.bright))),
                    Span::styled(format!("{s:<16}"), st),
                ])
                .style(st),
            );
        }
        f.render_widget(
            Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::RIGHT)
                    .border_style(Style::default().fg(c(p.line))),
            ),
            side,
        );

        let inner = main.inner(ratatui::layout::Margin {
            horizontal: 2,
            vertical: 1,
        });
        let page = match &self.run {
            Run::No => match self.step {
                NET => self.page_net(),
                DISK => self.page_disk(),
                YOU => self.page_you(),
                ZONE => self.page_zone(inner.height as usize),
                BROWSER => self.page_browser(),
                _ => self.page_summary(),
            },
            Run::Going { step, log, .. } => self.page_progress(*step, log, inner.height as usize),
            Run::Done => vec![
                Line::from(Span::styled("ENTROPY_OS IS INSTALLED", bold.fg(c(p.accent)))),
                Line::from(""),
                Line::from("Take out the USB stick, then restart."),
                Line::from(""),
                Line::from(Span::styled(
                    format!("Log in as {}.", self.acct.user),
                    Style::default().fg(c(p.text2)),
                )),
            ],
            Run::Failed(e) => vec![
                Line::from(Span::styled("THE INSTALL STOPPED", bold.fg(c(p.error)))),
                Line::from(""),
                Line::from(e.clone()),
                Line::from(""),
                Line::from(Span::styled(
                    "Everything it did is in /tmp/entropy-install.log (gone after a restart).",
                    Style::default().fg(c(p.text2)),
                )),
                Line::from(Span::styled(
                    "Nothing more was changed. Esc goes back to the choices.",
                    Style::default().fg(c(p.text2)),
                )),
            ],
        };
        f.render_widget(Paragraph::new(page).wrap(Wrap { trim: false }), inner);

        let msg = if self.message.is_empty() {
            Span::raw("")
        } else {
            Span::styled(format!(" {}", self.message), Style::default().fg(c(p.warn)))
        };
        f.render_widget(
            Paragraph::new(Line::from(msg)).style(Style::default().bg(c(p.surface))),
            status,
        );
        let keys = match (&self.run, self.step) {
            (Run::Going { .. }, _) => " Installing. Don't turn the computer off.",
            (Run::Done, _) => " Enter restart now · Esc stay in the live session",
            (Run::Failed(_), _) => " Esc back to the choices",
            (_, NET) => match self.join {
                Join::Password { .. } => " type the password · Enter join · Esc cancel",
                Join::Going(_) => " Joining…",
                Join::No => " ↑↓ move · Enter join · r search again · Tab skip · ^Q quit",
            },
            (_, DISK) => " ↑↓ move · Space choose · Tab next · Esc back · ^Q quit",
            (_, YOU) => " ↑↓ field · type · Enter next field · Tab next · Esc back",
            (_, ZONE) => " type to search · ↑↓ move · Enter choose · Esc back",
            (_, BROWSER) => " ↑↓ move · Enter choose · Esc back",
            _ => " Enter install · Esc back · ^Q quit",
        };
        f.render_widget(
            Paragraph::new(Span::styled(keys, Style::default().fg(c(p.muted)))),
            prompt,
        );

        if self.confirm {
            self.draw_confirm(f, area);
        }
    }

    fn draw_confirm(&self, f: &mut Frame, area: Rect) {
        let p = &self.pal;
        let w = 60.min(area.width);
        let r = Rect::new((area.width - w) / 2, area.height / 2 - 4, w, 8);
        f.render_widget(Clear, r);
        let d = self.chosen().map(Disk::label).unwrap_or_default();
        let what = if self.mode == Mode::Erase {
            format!("Everything on {d} will be erased.")
        } else {
            format!("Entropy_OS goes in the free space on {d}.")
        };
        f.render_widget(
            Paragraph::new(vec![
                Line::from(""),
                Line::from(Span::styled(
                    format!(" {what}"),
                    Style::default().fg(c(p.text)),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    " Install now?  y yes · n no",
                    Style::default().fg(c(p.bright)).add_modifier(Modifier::BOLD),
                )),
            ])
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(c(p.accent)))
                    .title(" Install ")
                    .style(Style::default().bg(c(p.surface))),
            ),
            r,
        );
    }

    fn heading(&self, t: &str) -> Line<'static> {
        Line::from(Span::styled(
            t.to_string(),
            Style::default()
                .fg(c(self.pal.accent))
                .add_modifier(Modifier::BOLD),
        ))
    }

    fn row(&self, selected: bool, spans: Vec<Span<'static>>) -> Line<'static> {
        let mut l = Line::from(spans);
        if selected {
            l = l.style(Style::default().bg(c(self.pal.deep)));
        }
        l
    }

    fn page_net(&self) -> Vec<Line<'static>> {
        let p = &self.pal;
        let mut v = vec![
            Line::from(vec![
                Span::styled(
                    "CONNECT TO THE INTERNET",
                    Style::default().fg(c(p.accent)).add_modifier(Modifier::BOLD),
                ),
                Span::styled("  optional", Style::default().fg(c(p.muted))),
            ]),
            Line::from(""),
        ];
        if let Some(on) = &self.net.online {
            v.push(Line::from(vec![
                Span::styled(" ● ", Style::default().fg(c(p.ok))),
                Span::styled(format!("Online · {on}"), Style::default().fg(c(p.text))),
            ]));
            v.push(Line::from(""));
        }
        for (i, w) in self.net.networks.iter().enumerate() {
            let note = if w.connected {
                "● connected"
            } else if w.secure {
                "secured"
            } else {
                "open"
            };
            v.push(self.row(
                self.sel == i,
                vec![
                    Span::styled(
                        format!(" {}  ", wifi::bars(w.signal)),
                        Style::default().fg(c(p.bright)),
                    ),
                    Span::styled(format!("{:<28}", w.ssid), Style::default().fg(c(p.text))),
                    Span::styled(note, Style::default().fg(c(p.text2))),
                ],
            ));
        }
        if let Some(why) = wifi::problem(&self.net.adapter, self.net.networks.len()) {
            v.push(Line::from(Span::styled(
                format!(" {why}"),
                Style::default().fg(c(if why.starts_with("Searching") { p.muted } else { p.warn })),
            )));
        }
        match &self.join {
            Join::Password { ssid, pass } => {
                v.push(Line::from(""));
                v.push(Line::from(vec![
                    Span::styled(format!(" Password for {ssid}: "), Style::default().fg(c(p.text2))),
                    Span::styled(
                        format!("{}▏", "•".repeat(pass.chars().count())),
                        Style::default().fg(c(p.text)).bg(c(p.deep)),
                    ),
                ]));
            }
            Join::Going(ssid) => {
                v.push(Line::from(""));
                v.push(Line::from(Span::styled(
                    format!(" Joining {ssid}…"),
                    Style::default().fg(c(p.bright)),
                )));
            }
            Join::No => {}
        }
        v.push(Line::from(""));
        for note in [
            " Not needed to install: everything is on the USB stick.",
            " Wi-Fi you join here is saved on the new system too.",
        ] {
            v.push(Line::from(Span::styled(note, Style::default().fg(c(p.muted)))));
        }
        v
    }

    fn page_disk(&self) -> Vec<Line<'static>> {
        let p = &self.pal;
        let mut v = vec![self.heading("INSTALL ON"), Line::from("")];
        if let Some(e) = &self.probe_error {
            v.push(Line::from(Span::styled(
                format!("Couldn't read the disks: {e}"),
                Style::default().fg(c(p.error)),
            )));
        }
        for (i, d) in self.disks.iter().enumerate() {
            let on = self.disk == Some(i);
            let fg = if d.usable() { p.text } else { p.muted };
            v.push(self.row(
                self.sel == i,
                vec![
                    Span::styled(
                        if on { " ● " } else { " ○ " },
                        Style::default().fg(c(p.bright)),
                    ),
                    Span::styled(format!("{:<34}", d.label()), Style::default().fg(c(fg))),
                    Span::styled(format!("{:>10}   ", gb(d.size)), Style::default().fg(c(fg))),
                    Span::styled(d.what(), Style::default().fg(c(p.text2))),
                ],
            ));
        }
        let n = self.disks.len();
        v.push(Line::from(""));
        let d = self.chosen();
        let radio = |on: bool| if on { " (•) " } else { " ( ) " };
        let erase_note = match d {
            Some(d) if d.parts > 0 => "  everything on it is lost",
            _ => "",
        };
        v.push(self.row(
            self.sel == n,
            vec![
                Span::styled(radio(self.mode == Mode::Erase), Style::default().fg(c(p.bright))),
                Span::styled("Erase the whole disk", Style::default().fg(c(p.text))),
                Span::styled(erase_note, Style::default().fg(c(p.warn))),
            ],
        ));
        let share = d.is_some_and(Disk::can_share);
        let share_label = match d {
            Some(d) if share => format!(
                "Next to {}: use {} of free space",
                if d.os.is_empty() || d.os == "other" { "what's there" } else { &d.os },
                gb(d.free)
            ),
            _ => "Next to what's there (needs free space)".into(),
        };
        v.push(self.row(
            self.sel == n + 1,
            vec![
                Span::styled(radio(self.mode == Mode::Share), Style::default().fg(c(p.bright))),
                Span::styled(
                    share_label,
                    Style::default().fg(c(if share { p.text } else { p.muted })),
                ),
            ],
        ));
        v.push(self.row(
            self.sel == n + 2,
            vec![
                Span::styled(
                    if self.encrypt { " [x] " } else { " [ ] " },
                    Style::default().fg(c(p.bright)),
                ),
                Span::styled("Encrypt with a password", Style::default().fg(c(p.text))),
                Span::styled("  asked for at every start", Style::default().fg(c(p.muted))),
            ],
        ));
        v
    }

    fn page_you(&self) -> Vec<Line<'static>> {
        let p = &self.pal;
        let a = &self.acct;
        let mut v = vec![self.heading("YOUR ACCOUNT"), Line::from("")];
        let fields = self.fields();
        for (i, f) in fields.iter().enumerate() {
            let sel = i == self.sel;
            let (label, value) = match f {
                Field::Name => ("Your name", a.name.clone()),
                Field::User => ("User name", a.user.clone()),
                Field::Pass => ("Password", "•".repeat(a.pass.chars().count())),
                Field::Pass2 => ("Again", "•".repeat(a.pass2.chars().count())),
                Field::SameKey => (
                    "Disk password",
                    if a.same_key {
                        "[x] the same as the login password".into()
                    } else {
                        "[ ] the same as the login password".into()
                    },
                ),
                Field::Key => ("Disk password", "•".repeat(a.key.chars().count())),
                Field::Key2 => ("Again", "•".repeat(a.key2.chars().count())),
            };
            let cursor = if sel && *f != Field::SameKey { "▏" } else { "" };
            v.push(self.row(
                sel,
                vec![
                    Span::styled(format!(" {label:<15}"), Style::default().fg(c(p.text2))),
                    Span::styled(format!("{value}{cursor}"), Style::default().fg(c(p.text))),
                ],
            ));
            if *f == Field::Pass2 && self.encrypt {
                v.push(Line::from(""));
            }
        }
        v.push(Line::from(""));
        v.push(Line::from(Span::styled(
            " You log in with the user name; you're the computer's administrator.",
            Style::default().fg(c(p.muted)),
        )));
        v
    }

    fn page_zone(&self, height: usize) -> Vec<Line<'static>> {
        let p = &self.pal;
        let mut v = vec![
            self.heading("TIME ZONE"),
            Line::from(vec![
                Span::styled(" Now: ", Style::default().fg(c(p.text2))),
                Span::styled(self.zone.clone(), Style::default().fg(c(p.text))),
            ]),
            Line::from(vec![
                Span::styled(" Search: ", Style::default().fg(c(p.text2))),
                Span::styled(format!("{}▏", self.zone_filter), Style::default().fg(c(p.text))),
            ]),
            Line::from(""),
        ];
        let zones = self.filtered_zones();
        if zones.is_empty() {
            v.push(Line::from(Span::styled(" no match", Style::default().fg(c(p.muted)))));
        }
        let rows = height.saturating_sub(v.len()).max(1);
        let start = self.sel.saturating_sub(rows - 1);
        for (i, z) in zones.iter().enumerate().skip(start).take(rows) {
            v.push(self.row(
                i == self.sel,
                vec![Span::styled(format!(" {z}"), Style::default().fg(c(p.text)))],
            ));
        }
        v
    }

    fn page_browser(&self) -> Vec<Line<'static>> {
        let p = &self.pal;
        let opts = [
            (Browser::Ladybird, "Ladybird", "Entropy-styled, new and independent; many sites still break"),
            (Browser::Firefox, "Firefox", "works with every site"),
        ];
        let mut v = vec![self.heading("WEB BROWSER"), Line::from("")];
        for (i, (b, name, note)) in opts.iter().enumerate() {
            v.push(self.row(
                self.sel == i,
                vec![
                    Span::styled(
                        if self.browser == *b { " (•) " } else { " ( ) " },
                        Style::default().fg(c(p.bright)),
                    ),
                    Span::styled(format!("{name:<10}"), Style::default().fg(c(p.text))),
                    Span::styled(note.to_string(), Style::default().fg(c(p.muted))),
                ],
            ));
        }
        v.push(Line::from(""));
        v.push(Line::from(Span::styled(
            " Both are installed; Settings › Default apps changes this later.",
            Style::default().fg(c(p.muted)),
        )));
        v
    }

    fn page_summary(&self) -> Vec<Line<'static>> {
        let p = &self.pal;
        let d = self.chosen();
        let kv = |k: &str, v: String| {
            Line::from(vec![
                Span::styled(format!(" {k:<12}"), Style::default().fg(c(p.text2))),
                Span::styled(v, Style::default().fg(c(p.text))),
            ])
        };
        let disk = d
            .map(|d| format!("{}, {}", d.label(), gb(d.size)))
            .unwrap_or_else(|| "none chosen".into());
        let how = match self.mode {
            Mode::Erase => "erase it all".to_string(),
            Mode::Share => format!(
                "use {} of free space, keep {}",
                d.map(|d| gb(d.free)).unwrap_or_default(),
                d.map(|d| d.what()).unwrap_or_default()
            ),
        };
        let mut v = vec![
            self.heading("READY TO INSTALL"),
            Line::from(""),
            kv("Disk", disk),
            kv("", how),
            kv("Encrypted", if self.encrypt { "yes".into() } else { "no".into() }),
            kv("Name", format!("{} ({})", self.acct.name.trim(), self.acct.user)),
            kv("Time zone", self.zone.clone()),
            kv(
                "Network",
                match &self.net.online {
                    Some(on) if on.starts_with("Wi-Fi") => format!("{on} (saved on the new system)"),
                    Some(on) => on.clone(),
                    None => "not connected (Settings › Network later)".into(),
                },
            ),
            kv(
                "Browser",
                if self.browser == Browser::Firefox { "Firefox".into() } else { "Ladybird".into() },
            ),
            Line::from(""),
        ];
        if self.mode == Mode::Erase && d.is_some_and(|d| d.parts > 0) {
            v.push(Line::from(Span::styled(
                format!(" Everything on this disk ({}) will be erased.", d.map(Disk::what).unwrap_or_default()),
                Style::default().fg(c(p.warn)).add_modifier(Modifier::BOLD),
            )));
            v.push(Line::from(""));
        }
        v.push(Line::from(Span::styled(
            " [ Install ]  Enter",
            Style::default()
                .fg(Color::Rgb(255, 255, 255))
                .bg(c(p.accent))
                .add_modifier(Modifier::BOLD),
        )));
        v.push(Line::from(""));
        v.push(Line::from(Span::styled(
            " Takes a few minutes. Nothing is downloaded.",
            Style::default().fg(c(p.muted)),
        )));
        v
    }

    fn page_progress(&self, step: usize, log: &[String], height: usize) -> Vec<Line<'static>> {
        let p = &self.pal;
        let mut v = vec![self.heading("INSTALLING"), Line::from("")];
        for (i, s) in INSTALL_STEPS.iter().enumerate() {
            let (mark, fg) = match i.cmp(&step) {
                std::cmp::Ordering::Less => ("✓", p.muted),
                std::cmp::Ordering::Equal => ("▸", p.bright),
                std::cmp::Ordering::Greater => (" ", p.text2),
            };
            v.push(Line::from(vec![
                Span::styled(format!(" {mark} "), Style::default().fg(c(p.bright))),
                Span::styled(s.to_string(), Style::default().fg(c(fg))),
            ]));
        }
        v.push(Line::from(""));
        let room = height.saturating_sub(v.len());
        for l in log.iter().skip(log.len().saturating_sub(room)) {
            v.push(Line::from(Span::styled(
                format!(" {l}"),
                Style::default().fg(c(p.muted)),
            )));
        }
        v
    }
}

fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        println!("usage: entropy-install   (puts Entropy_OS on this computer)");
        return Ok(());
    }
    let mut app = App::new();
    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen)?;
    let mut term = Terminal::new(CrosstermBackend::new(out))?;
    let res = (|| -> anyhow::Result<()> {
        while !app.quit {
            app.poll();
            app.poll_net();
            term.draw(|f| app.draw(f))?;
            if event::poll(Duration::from_millis(150))?
                && let Event::Key(k) = event::read()?
                && k.kind == KeyEventKind::Press
            {
                app.key(k);
            }
        }
        Ok(())
    })();
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen)?;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(os: &str, parts: u32, free: u64, gpt: bool) -> Disk {
        Disk {
            path: "/dev/nvme0n1".into(),
            size: 500_000_000_000,
            model: "Samsung 980".into(),
            tran: "nvme".into(),
            removable: false,
            boot_medium: false,
            gpt,
            parts,
            os: os.into(),
            free,
        }
    }

    #[test]
    fn user_names() {
        assert_eq!(user_from("Ada Lovelace"), "ada");
        assert_eq!(user_from("Zoë"), "zo");
        assert_eq!(user_from("7of9"), "u7of9");
        assert!(valid_user("ada"));
        assert!(valid_user("a-b_c1"));
        assert!(!valid_user("Ada"));
        assert!(!valid_user("root"));
        assert!(!valid_user("1ada"));
        assert!(!valid_user(""));
    }

    #[test]
    fn sharing_needs_room_on_gpt() {
        assert!(disk("Windows", 4, 120_000_000_000, true).can_share());
        assert!(!disk("Windows", 4, 10_000_000_000, true).can_share());
        assert!(!disk("Windows", 4, 120_000_000_000, false).can_share());
        assert!(!disk("", 0, 500_000_000_000, true).can_share());
        let mut usb = disk("", 1, 0, false);
        usb.boot_medium = true;
        assert!(!usb.usable());
    }

    #[test]
    fn probe_output_parses() {
        let json = r#"[{"path":"/dev/sda","size":32000000000,"model":"SanDisk Ultra","tran":"usb","removable":true,"boot_medium":true,"gpt":false,"parts":2,"os":"other","free":0},
                       {"path":"/dev/vdb","size":40000000000,"model":"","tran":"","removable":false,"boot_medium":false,"gpt":false,"parts":0,"os":"","free":0}]"#;
        let d: Vec<Disk> = serde_json::from_str(json).unwrap();
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].what(), "this USB stick");
        assert_eq!(d[1].label(), "Disk (vdb)");
        assert!(d[1].usable());
    }
}
