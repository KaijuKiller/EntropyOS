//! entropy-settings: Entropy_OS Settings, a terminal app.
//!
//! Laid out like chat_killer and text_killer (docs/style-guide.md): a top bar,
//! a numbered sidebar of categories, the page, a status line of [fields] and
//! a prompt line with the keys. Edits stay local until ^S applies them; the
//! dock and the step menu pick the changes up by themselves.
//!
//!   entropy-settings [--page ID]     ID: appearance, dock, menu, workspaces, …
//!   entropy-settings --idle-args     swayidle's arguments (the entropy-idle service)
//!   entropy-settings --night-light   runs wlsunset as set in Displays, or exits
//!   entropy-settings --apply-displays  the saved display layout (at login)
//!
//! The system pages (Sound, Network, …; see `sys`) read the computer in the
//! background and act at once; slow or admin actions show a popup.

mod graphics;
mod pages;
mod sys;

use std::{
    collections::BTreeMap,
    io::{self, BufRead, Read, Write},
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    time::{Duration, Instant},
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use entropy_shell::controller;
use entropy_shell::{
    Palette, Rgb, ShellConfig,
    config::SETTINGS_PAGES,
    desktop::{self, App as DesktopApp},
    palette::{self, THEMES},
};
use pages::{Ctx, Field, Row};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

fn c(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

#[derive(PartialEq)]
enum Focus {
    Side,
    Main,
}

enum Mode {
    Normal,
    /// Choosing something to add: candidates, filter text, selection, and where it goes.
    Picker {
        items: Vec<(String, String)>,
        filter: String,
        sel: usize,
        target: Target,
    },
    /// Typing a workspace name; `index` is the one being renamed, or None for a new one.
    Rename {
        index: Option<usize>,
        buf: String,
    },
    ConfirmQuit,
    Help,
    Form(sys::Form),
    Confirm(sys::Confirm),
    /// The popup of `App::job`.
    Job,
}

/// Messages from background threads.
enum Msg {
    Probe(sys::Probe),
    /// The system page read is done (even if it read nothing).
    Probed,
    JobLine(String),
    JobDone(Result<(), String>),
    RunDone(Option<String>),
}

#[derive(Clone, Copy)]
enum Target {
    DockSide(usize),
    DockLong(usize),
    MenuItems,
    Favorites,
    Wallpaper,
    /// Workspace `i`'s own wallpaper.
    WsWallpaper(usize),
}

struct App {
    cfg: ShellConfig,
    saved: ShellConfig,
    apps: BTreeMap<String, DesktopApp>,
    browser: Option<String>,
    browser_saved: Option<String>,
    pal: Palette,
    page: usize,
    focus: Focus,
    sel: usize,
    mode: Mode,
    msg: String,
    quit: bool,
    sys: sys::Sys,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    probing: bool,
    probe_now: bool,
    last_probe: Instant,
    job: Option<sys::Job>,
    job_stdin: Option<ChildStdin>,
    /// A command to run on the terminal itself (passwd), outside the screen.
    term_cmd: Option<Vec<String>>,
    /// Draws the marks in kitty and Ghostty; None elsewhere.
    kitty: Option<graphics::Kitty>,
    /// Where the last frame wants mark drawings.
    marks_want: std::cell::RefCell<Vec<graphics::Place>>,
    /// Settings › Controller: the layout chosen with ←→ (else the connected one's).
    pad_layout: Option<controller::Layout>,
    /// A shortcut waiting for its new combination from entropy-pad, since when.
    pad_record: Option<(usize, Instant)>,
}

fn current_browser() -> Option<String> {
    let out = std::process::Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() {
        desktop::default_for("x-scheme-handler/https").map(|a| a.id)
    } else {
        Some(id)
    }
}

impl App {
    fn page_id(&self) -> &'static str {
        SETTINGS_PAGES[self.page].0
    }

    fn rows(&self) -> Vec<Row> {
        let ctx = Ctx {
            cfg: &self.cfg,
            apps: &self.apps,
            browser: self.browser.as_deref(),
            marks: self.mark_grid(),
        };
        match self.page_id() {
            "dock" => pages::dock(&ctx),
            "menu" => pages::menu(&ctx),
            "appearance" => pages::appearance(&ctx),
            "keyboard" => pages::keyboard(&ctx),
            "controller" => pages::controller(
                &ctx,
                &controller::read_pads(),
                self.pad_layout(),
                self.pad_record.map(|r| r.0),
            ),
            "workspaces" => pages::workspaces(&ctx),
            "default-apps" => pages::default_apps(&ctx),
            "about" => pages::about(),
            "sound" => sys::sound::rows(&self.sys.sound),
            "network" => sys::network::rows(&self.sys.network),
            "bluetooth" => sys::bluetooth::rows(&self.sys.bluetooth),
            "power" => sys::power::rows(&self.sys.power, &self.cfg.power),
            "memory" => sys::memory::rows(&self.sys.memory),
            "display" => sys::display::rows(&self.sys.display, &self.cfg.night),
            "users" => sys::users::rows(&self.sys.users),
            "updates" => sys::updates::rows(&self.sys.updates),
            _ => pages::unbuilt(SETTINGS_PAGES[self.page].1),
        }
    }

    fn pad_layout(&self) -> controller::Layout {
        self.pad_layout
            .or_else(|| controller::read_pads().first().map(|p| p.layout))
            .unwrap_or(controller::Layout::Steam)
    }

    /// Keys of Settings › Controller that the general ones don't cover.
    /// True when handled.
    fn controller_key(&mut self, code: KeyCode, field: &Option<Field>) -> bool {
        use controller::{Action, Layout};
        if self.pad_record.is_some() {
            if code == KeyCode::Esc {
                self.stop_recording();
                return true;
            }
            return !matches!(code, KeyCode::Up | KeyCode::Down | KeyCode::Char('j' | 'k'));
        }
        let layout = self.pad_layout();
        match (code, field) {
            (KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') | KeyCode::Enter | KeyCode::Char(' '), Some(Field::PadLayout)) => {
                let i = Layout::ALL.iter().position(|&l| l == layout).unwrap_or(0) as i32;
                let d = if matches!(code, KeyCode::Left | KeyCode::Char('h')) { -1 } else { 1 };
                self.pad_layout = Some(Layout::ALL[(i + d).rem_euclid(Layout::ALL.len() as i32) as usize]);
                true
            }
            (KeyCode::Enter | KeyCode::Char(' '), Some(Field::PadAction(i))) => {
                let dir = controller::runtime_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::remove_file(controller::recorded_file());
                if std::fs::write(controller::record_file(), "").is_ok() {
                    self.pad_record = Some((*i, Instant::now()));
                    self.msg = format!("Hold {} and press a button on the controller.", layout.guide());
                }
                true
            }
            (KeyCode::Delete | KeyCode::Char('x'), Some(Field::PadAction(i))) => {
                self.cfg.controller.set(layout, Action::ALL[*i], None);
                true
            }
            (KeyCode::Char('r'), _) => {
                self.cfg.controller.reset(layout);
                self.msg = format!("{}: back to the standard shortcuts.", layout.title());
                true
            }
            _ => false,
        }
    }

    fn stop_recording(&mut self) {
        self.pad_record = None;
        let _ = std::fs::remove_file(controller::record_file());
    }

    /// Takes a combination entropy-pad recorded, or gives up after a while.
    fn check_recording(&mut self) {
        let Some((i, since)) = self.pad_record else {
            return;
        };
        if let Ok(text) = std::fs::read_to_string(controller::recorded_file()) {
            let _ = std::fs::remove_file(controller::recorded_file());
            let mut f = text.trim().split('\t');
            if let (Some(l), Some(b)) = (f.next().and_then(controller::Layout::from_id), f.next())
                && controller::BUTTONS.contains(&b)
            {
                // Pressed on another kind of controller: that one's layout.
                self.pad_layout = Some(l);
                self.cfg.controller.set(l, controller::Action::ALL[i], Some(b));
                self.msg = format!("{} + {}: ^S to apply.", l.guide(), l.label(b));
            }
            self.stop_recording();
        } else if since.elapsed() >= Duration::from_secs(15) {
            self.stop_recording();
            self.msg = if controller::read_pads().is_empty() {
                "No controller is connected.".into()
            } else {
                "No button was pressed.".into()
            };
        }
    }

    fn dirty(&self) -> bool {
        self.cfg != self.saved
            || self.browser != self.browser_saved
            || self.sys.display.as_ref().is_some_and(|d| d.dirty())
    }

    /// The mark tiles' layout, if this terminal draws images and the page is
    /// wide enough for at least four tiles a row; else the plain row is used.
    fn mark_grid(&self) -> Option<pages::MarkGrid> {
        self.kitty.as_ref()?;
        let (w, _) = crossterm::terminal::size().ok()?;
        // Sidebar (26), margins, and the rows' indent.
        let width = w.checked_sub(26 + 2 + 3)?;
        let (cw, ch) = graphics::cell_px();
        let rows = 3u16;
        let cols = ((rows as u32 * ch) as f32 / cw as f32)
            .round()
            .clamp(4.0, 8.0) as u16;
        let tile = cols.max(9) + 2;
        let per_row = (((width + 1) / (tile + 1)) as usize).min(7);
        (per_row >= 4).then_some(pages::MarkGrid {
            per_row,
            tile,
            cols,
            rows,
        })
    }

    fn is_sys_page(&self) -> bool {
        sys::PAGES.contains(&self.page_id())
    }

    /// Background work: reads the system page now and then, collects what
    /// threads send back, and runs out a timed popup.
    fn tick(&mut self) {
        self.check_recording();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Probe(p) => {
                    self.sys.store(p);
                    // The rows changed under the cursor: keep it on one that can be chosen.
                    let s = self.selectable();
                    if !s.contains(&self.sel) {
                        self.sel = s.first().copied().unwrap_or(0);
                    }
                }
                Msg::Probed => self.probing = false,
                Msg::JobLine(l) => self.job_line(l),
                Msg::JobDone(r) => {
                    self.job_stdin = None;
                    if let Some(j) = &mut self.job {
                        j.question = None;
                        j.done = Some(r);
                    }
                    self.probe_now = true;
                }
                Msg::RunDone(err) => {
                    if let Some(e) = err {
                        self.msg = e;
                    }
                    self.probe_now = true;
                }
            }
        }
        if let Mode::Confirm(c) = &mut self.mode
            && let Some((at, i)) = c.deadline
            && Instant::now() >= at
        {
            let act = std::mem::replace(&mut c.buttons[i].1, sys::Act::None);
            self.mode = Mode::Normal;
            self.do_act(act);
        }
        let every = match self.page_id() {
            "users" | "updates" => 10,
            "display" => 5,
            _ => 2,
        };
        if self.is_sys_page()
            && !self.probing
            && (self.probe_now || self.last_probe.elapsed() >= Duration::from_secs(every))
        {
            self.probing = true;
            self.probe_now = false;
            self.last_probe = Instant::now();
            let tx = self.tx.clone();
            let page = self.page_id();
            std::thread::spawn(move || {
                if let Some(p) = sys::probe(page) {
                    let _ = tx.send(Msg::Probe(p));
                }
                let _ = tx.send(Msg::Probed);
            });
        }
    }

    fn do_act(&mut self, act: sys::Act) {
        use sys::Act;
        match act {
            Act::None => {}
            Act::Run(argv) => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let r = Command::new(&argv[0])
                        .args(&argv[1..])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped())
                        .output();
                    let err = match r {
                        Ok(o) if o.status.success() => None,
                        Ok(o) => Some(
                            String::from_utf8_lossy(&o.stderr)
                                .lines()
                                .last()
                                .unwrap_or("it failed")
                                .trim()
                                .to_string(),
                        ),
                        Err(e) => Some(format!("{}: {e}", argv[0])),
                    };
                    let _ = tx.send(Msg::RunDone(err));
                });
                self.probe_now = true;
            }
            Act::Job(job) => self.start_job(job),
            Act::Form(f) => self.mode = Mode::Form(f),
            Act::Confirm(c) => self.mode = Mode::Confirm(c),
            Act::Terminal(argv) => self.term_cmd = Some(argv),
            Act::Msg(m) => self.msg = m,
            Act::DisplayKeep => {
                if let Some(d) = &self.sys.display {
                    self.msg = match sys::display::save(&d.live) {
                        Ok(()) => "Displays kept.".into(),
                        Err(e) => format!("Kept, but not saved for next login: {e}"),
                    };
                }
            }
            Act::DisplayRevert => {
                if let Some(d) = &mut self.sys.display {
                    let before = std::mem::take(&mut d.before);
                    self.msg = match sys::display::apply(&before) {
                        Ok(()) => "Displays put back.".into(),
                        Err(e) => format!("Could not put the displays back: {e}"),
                    };
                    d.live = before.clone();
                    d.edit = before;
                }
                self.probe_now = true;
            }
        }
    }

    fn start_job(&mut self, mut job: sys::Job) {
        let interactive = matches!(job.kind, sys::JobKind::Pair(_));
        let mut cmd = Command::new(&job.argv[0]);
        cmd.args(&job.argv[1..])
            .stdin(if job.stdin.is_some() || interactive {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                job.done = Some(Err(format!("{}: {e}", job.argv[0])));
                self.job = Some(job);
                self.mode = Mode::Job;
                return;
            }
        };
        let mut stdin = child.stdin.take();
        if let (Some(w), Some(text)) = (&mut stdin, &job.stdin) {
            let _ = w.write_all(text.as_bytes());
            let _ = w.flush();
        }
        self.job_stdin = if interactive { stdin } else { None };
        let tx = self.tx.clone();
        if let Some(err) = child.stderr.take() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for l in io::BufReader::new(err).lines().map_while(Result::ok) {
                    let _ = tx.send(Msg::JobLine(l));
                }
            });
        }
        let stdout = child.stdout.take();
        let kind = job.kind.clone();
        std::thread::spawn(move || {
            if let Some(mut o) = stdout {
                // By chunks, so prompts without a newline ("(yes/no): ") arrive.
                let (mut buf, mut pending) = ([0u8; 4096], String::new());
                while let Ok(n) = o.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    pending.push_str(&String::from_utf8_lossy(&buf[..n]));
                    while let Some(i) = pending.find('\n') {
                        let line: String = pending.drain(..=i).collect();
                        let _ = tx.send(Msg::JobLine(line.trim_end().to_string()));
                    }
                    if pending.contains("(yes/no)") || pending.trim_end().ends_with(':') {
                        let _ = tx.send(Msg::JobLine(std::mem::take(&mut pending)));
                    }
                }
                if !pending.is_empty() {
                    let _ = tx.send(Msg::JobLine(pending));
                }
            }
            let r = match child.wait() {
                Ok(s) if s.success() => Ok(()),
                Ok(s) => Err(match (kind, s.code()) {
                    (sys::JobKind::Admin, Some(126)) => {
                        "No password was given, so nothing changed.".to_string()
                    }
                    (sys::JobKind::Admin, Some(127)) => {
                        "Not allowed: only an administrator can change this.".to_string()
                    }
                    _ => String::new(),
                }),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Msg::JobDone(r));
        });
        self.job = Some(job);
        self.mode = Mode::Job;
    }

    fn job_line(&mut self, raw: String) {
        let Some(job) = &mut self.job else { return };
        let line = sys::strip_ansi(&raw);
        let shown = line
            .trim()
            .trim_start_matches("[bluetooth]#")
            .trim()
            .to_string();
        if let sys::JobKind::Pair(mac) = &job.kind {
            let (send, question, _) = sys::bluetooth::pair_reply(mac, &line);
            if let (Some(text), Some(w)) = (send, &mut self.job_stdin) {
                let _ = w.write_all(text.as_bytes());
                let _ = w.flush();
            }
            if question.is_some() {
                job.question = question;
            }
        }
        if !shown.is_empty()
            && !shown.starts_with("[CHG]")
            && !shown.starts_with("[NEW]")
            && !shown.starts_with("[DEL]")
        {
            job.lines.push(shown);
            if job.lines.len() > 200 {
                job.lines.remove(0);
            }
        }
    }

    fn job_answer(&mut self, yes: bool) {
        if let Some(j) = &mut self.job {
            j.question = None;
        }
        if let Some(w) = &mut self.job_stdin {
            let _ = w.write_all(if yes { b"yes\n" } else { b"no\n" });
            let _ = w.flush();
        }
    }

    fn sys_key(&mut self, field: &str, k: sys::Key) -> sys::Act {
        use sys::*;
        match self.page_id() {
            "sound" => sound::key(field, k),
            "network" => network::key(&self.sys.network, field, k),
            "bluetooth" => bluetooth::key(&self.sys.bluetooth, field, k),
            "power" => power::key(&self.sys.power, field, k),
            "memory" => memory::key(&mut self.sys.memory, field, k),
            "display" => display::key(&mut self.sys.display, field, k),
            "users" => users::key(&self.sys.users, field, k),
            "updates" => updates::key(&self.sys.updates, field, k),
            _ => Act::None,
        }
    }

    fn selectable(&self) -> Vec<usize> {
        self.rows()
            .iter()
            .enumerate()
            .filter(|(_, r)| r.selectable())
            .map(|(i, _)| i)
            .collect()
    }

    fn go_page(&mut self, p: usize) {
        if p < SETTINGS_PAGES.len() {
            self.page = p;
            self.sel = self.selectable().first().copied().unwrap_or(0);
        }
    }

    fn move_sel(&mut self, down: bool) {
        let s = self.selectable();
        if s.is_empty() {
            return;
        }
        let pos = s.iter().position(|&i| i == self.sel).unwrap_or(0);
        let next = if down {
            (pos + 1).min(s.len() - 1)
        } else {
            pos.saturating_sub(1)
        };
        self.sel = s[next];
    }

    /// Keeps the selection on the same list entry after the rows are rebuilt.
    fn select_field(&mut self, f: &Field) {
        if let Some(i) = self.rows().iter().position(|r| r.field() == Some(f)) {
            self.sel = i;
        } else {
            let s = self.selectable();
            self.sel = s
                .iter()
                .copied()
                .filter(|&i| i <= self.sel)
                .last()
                .or(s.first().copied())
                .unwrap_or(0);
        }
    }

    fn current(&self) -> Option<Row> {
        self.rows().get(self.sel).cloned()
    }

    fn save(&mut self) {
        let mut notes = Vec::new();
        if let Err(e) = self.cfg.save() {
            self.msg = format!("Could not save: {e}");
            return;
        }
        // A new default layout replaces what was remembered for that workspace.
        let (ws, was) = (&self.cfg.workspaces, &self.saved.workspaces);
        let reset: Vec<usize> = (0..9).filter(|&i| ws.layout(i) != was.layout(i)).map(|i| i + 1).collect();
        if !reset.is_empty()
            && let Err(e) = entropy_shell::workspace::forget_layouts(&reset)
        {
            notes.push(format!("remembered layouts not reset: {e}"));
        }
        let a = &self.cfg.appearance;
        let theme_changed = a.theme != self.saved.appearance.theme;
        if (theme_changed
            || a.bright != self.saved.appearance.bright
            || !palette::user_path().exists())
            && let Some(t) = palette::theme(&a.theme)
        {
            let pal = t.palette(a.bright);
            if let Err(e) = entropy_shell::config::write_atomic(
                &palette::user_path(),
                &pal.to_toml(&t.label(a.bright)),
            ) {
                notes.push(format!("theme not written: {e}"));
            }
            self.pal = pal;
        }
        if theme_changed && let Err(e) = entropy_shell::icons::follow_theme(&a.theme) {
            notes.push(format!("icons not switched: {e}"));
        }
        // Recolor running apps that follow the desktop theme (style guide §5).
        for app in &self.cfg.appearance.apply_to {
            let _ = std::process::Command::new("pkill")
                .args(["-USR1", "-x", app])
                .stderr(std::process::Stdio::null())
                .status();
        }
        if self.browser != self.browser_saved
            && let Some(id) = &self.browser
        {
            let ok = std::process::Command::new("xdg-settings")
                .args(["set", "default-web-browser", id])
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                for mime in [
                    "x-scheme-handler/http",
                    "x-scheme-handler/https",
                    "text/html",
                    "application/xhtml+xml",
                ] {
                    let _ = std::process::Command::new("xdg-mime")
                        .args(["default", id, mime])
                        .status();
                }
            }
            self.browser_saved = self.browser.clone();
        }
        let restart = |unit: &str| {
            let _ = Command::new("systemctl")
                .args(["--user", "restart", unit])
                .stderr(Stdio::null())
                .spawn();
        };
        if self.cfg.power != self.saved.power {
            restart("entropy-idle.service");
        }
        if self.cfg.night != self.saved.night {
            restart("entropy-night-light.service");
        }
        if let Some(d) = &mut self.sys.display
            && d.dirty()
        {
            match sys::display::apply(&d.edit) {
                Ok(()) => {
                    d.before = d.live.clone();
                    d.live = d.edit.clone();
                    let mut c = sys::Confirm::new(
                        " Keep these display settings? ",
                        &["  If the screen looks wrong, wait: it goes back by itself."],
                        vec![
                            ("Keep", sys::Act::DisplayKeep),
                            ("Go back", sys::Act::DisplayRevert),
                        ],
                    );
                    c.deadline = Some((Instant::now() + Duration::from_secs(15), 1));
                    self.mode = Mode::Confirm(c);
                }
                Err(e) => {
                    d.edit = d.live.clone();
                    notes.push(format!("displays not changed: {e}"));
                }
            }
        }
        if self.cfg.keyboard != self.saved.keyboard {
            // Show or remove the keyboard button now (entropy-keyboard --sync).
            let _ = std::process::Command::new("entropy-keyboard")
                .arg("--sync")
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        self.saved = self.cfg.clone();
        self.msg = if notes.is_empty() {
            "Applied.".into()
        } else {
            format!("Applied; {}", notes.join("; "))
        };
    }

    fn add(&mut self) {
        let row = self.current();
        let field = row.as_ref().and_then(|r| r.field().cloned());
        let (page, target) = match (self.page_id(), &field) {
            ("dock", Some(Field::DockItem(true, i))) => ("dock", Target::DockSide(i + 1)),
            ("dock", Some(Field::DockItem(false, i))) => ("dock", Target::DockLong(i + 1)),
            ("dock", _) => ("dock", Target::DockLong(self.cfg.dock.blocks.len())),
            ("menu", Some(Field::Favorite(_))) => ("favorites", Target::Favorites),
            ("menu", _) => ("menu", Target::MenuItems),
            ("appearance", Some(Field::Wallpaper)) => return self.choose_wallpaper(),
            ("workspaces", _) => {
                if self.cfg.workspaces.names.len() < 9 {
                    self.mode = Mode::Rename {
                        index: None,
                        buf: String::new(),
                    };
                }
                return;
            }
            _ => return,
        };
        let ctx = Ctx {
            cfg: &self.cfg,
            apps: &self.apps,
            browser: None,
            marks: None,
        };
        let items = pages::add_candidates(&ctx, page);
        self.mode = Mode::Picker {
            items,
            filter: String::new(),
            sel: 0,
            target,
        };
    }

    fn choose_wallpaper(&mut self) {
        let items = pages::wallpaper_candidates();
        let sel = items
            .iter()
            .position(|i| i.0 == self.cfg.desktop.wallpaper)
            .unwrap_or(0);
        self.mode = Mode::Picker {
            items,
            filter: String::new(),
            sel,
            target: Target::Wallpaper,
        };
    }

    /// The wallpaper picker for workspace `i`: "Same as desktop" first.
    fn choose_ws_wallpaper(&mut self, i: usize) {
        let mut items = pages::wallpaper_candidates();
        items[0].1 = "Same as desktop".into();
        let cur = self.cfg.workspaces.wallpapers.get(i).cloned().unwrap_or_default();
        let sel = items.iter().position(|it| it.0 == cur).unwrap_or(0);
        self.mode = Mode::Picker {
            items,
            filter: String::new(),
            sel,
            target: Target::WsWallpaper(i),
        };
    }

    fn picked(&mut self, id: String, target: Target) {
        match target {
            Target::Wallpaper => self.cfg.desktop.wallpaper = id,
            Target::WsWallpaper(i) => self.cfg.workspaces.set_wallpaper(i, &id),
            Target::DockSide(at) => self
                .cfg
                .dock
                .side
                .insert(at.min(self.cfg.dock.side.len()), id),
            Target::DockLong(at) => self
                .cfg
                .dock
                .blocks
                .insert(at.min(self.cfg.dock.blocks.len()), id),
            Target::MenuItems => self.cfg.toggle_menu_item(&id),
            Target::Favorites => self.cfg.favorites.apps.push(id),
        }
    }

    fn key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        self.msg.clear();
        match &mut self.mode {
            Mode::Help => {
                self.mode = Mode::Normal;
                return;
            }
            Mode::ConfirmQuit => {
                match k.code {
                    KeyCode::Char('s') => {
                        self.save();
                        self.quit = true;
                    }
                    KeyCode::Char('d') => self.quit = true,
                    _ => self.mode = Mode::Normal,
                }
                return;
            }
            Mode::Picker {
                items,
                filter,
                sel,
                target,
            } => {
                let shown: Vec<(String, String)> = items
                    .iter()
                    .filter(|(id, l)| {
                        let f = filter.to_lowercase();
                        l.to_lowercase().contains(&f) || id.to_lowercase().contains(&f)
                    })
                    .cloned()
                    .collect();
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Up => *sel = sel.saturating_sub(1),
                    KeyCode::Down => *sel = (*sel + 1).min(shown.len().saturating_sub(1)),
                    KeyCode::Backspace => {
                        filter.pop();
                        *sel = 0;
                    }
                    KeyCode::Enter => {
                        let target = *target;
                        if let Some((id, _)) = shown.get(*sel).cloned() {
                            self.mode = Mode::Normal;
                            self.picked(id, target);
                        } else if matches!(target, Target::Wallpaper | Target::WsWallpaper(_))
                            && !filter.trim().is_empty()
                        {
                            // Nothing matched: take what was typed as a path.
                            let path = filter.trim().to_string();
                            self.mode = Mode::Normal;
                            if pages::wallpaper_path_ok(&path) {
                                self.picked(path, target);
                            } else {
                                self.msg = format!("No image at {path}");
                            }
                        }
                    }
                    KeyCode::Char(ch) if !ctrl => {
                        filter.push(ch);
                        *sel = 0;
                    }
                    _ => {}
                }
                return;
            }
            Mode::Rename { index, buf } => {
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Backspace => {
                        buf.pop();
                    }
                    KeyCode::Enter => {
                        let name = buf.trim().to_string();
                        let index = *index;
                        self.mode = Mode::Normal;
                        if !name.is_empty() {
                            match index {
                                Some(i) => self.cfg.workspaces.names[i] = name,
                                None => self.cfg.workspaces.names.push(name),
                            }
                        }
                    }
                    KeyCode::Char(ch) if !ctrl && buf.chars().count() < 24 => buf.push(ch),
                    _ => {}
                }
                return;
            }
            Mode::Form(form) => {
                let n = form.fields.len();
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Tab | KeyCode::Down => form.sel = (form.sel + 1) % n,
                    KeyCode::BackTab | KeyCode::Up => form.sel = (form.sel + n - 1) % n,
                    KeyCode::Left | KeyCode::Right if !form.fields[form.sel].choices.is_empty() => {
                        let f = &mut form.fields[form.sel];
                        let i = f.choices.iter().position(|c| *c == f.value).unwrap_or(0);
                        let m = f.choices.len();
                        f.value = f.choices[if k.code == KeyCode::Left {
                            (i + m - 1) % m
                        } else {
                            (i + 1) % m
                        }]
                        .clone();
                    }
                    KeyCode::Backspace => {
                        form.fields[form.sel].value.pop();
                    }
                    KeyCode::Enter => {
                        if form.sel + 1 < n && !form.fields[form.sel + 1].choices.is_empty()
                            || form.sel + 1 < n && form.fields[form.sel + 1].value.is_empty()
                        {
                            form.sel += 1;
                        } else {
                            let act = form.done();
                            self.mode = Mode::Normal;
                            self.do_act(act);
                        }
                    }
                    KeyCode::Char(ch)
                        if !ctrl
                            && form.fields[form.sel].choices.is_empty()
                            && form.fields[form.sel].value.chars().count() < 200 =>
                    {
                        form.fields[form.sel].value.push(ch);
                    }
                    _ => {}
                }
                return;
            }
            Mode::Confirm(c) => {
                let n = c.buttons.len();
                match k.code {
                    KeyCode::Left | KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => {
                        c.sel = (c.sel + n - 1) % n
                    }
                    KeyCode::Right | KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
                        c.sel = (c.sel + 1) % n
                    }
                    KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Esc => {
                        // Esc takes the timed choice (go back), else cancels.
                        let i = match (k.code, c.deadline) {
                            (KeyCode::Esc, Some((_, i))) => i,
                            (KeyCode::Esc, None) => {
                                self.mode = Mode::Normal;
                                return;
                            }
                            _ => c.sel,
                        };
                        let act = std::mem::replace(&mut c.buttons[i].1, sys::Act::None);
                        self.mode = Mode::Normal;
                        self.do_act(act);
                    }
                    _ => {}
                }
                return;
            }
            Mode::Job => {
                let (asking, done) = self
                    .job
                    .as_ref()
                    .map_or((false, true), |j| (j.question.is_some(), j.done.is_some()));
                match k.code {
                    KeyCode::Enter | KeyCode::Char('y') if asking => self.job_answer(true),
                    KeyCode::Esc | KeyCode::Char('n') if asking => self.job_answer(false),
                    KeyCode::Enter | KeyCode::Esc if done => {
                        self.mode = Mode::Normal;
                        self.job = None;
                        self.probe_now = true;
                    }
                    _ => {}
                }
                return;
            }
            Mode::Normal => {}
        }

        // Keys that work everywhere.
        match k.code {
            KeyCode::Char('q') if ctrl => return self.request_quit(),
            KeyCode::Char('s') if ctrl => return self.save(),
            KeyCode::F(1) | KeyCode::Char('?') => {
                self.mode = Mode::Help;
                return;
            }
            KeyCode::Char(d @ '1'..='9') if !ctrl => {
                self.go_page(d as usize - '1' as usize);
                return;
            }
            _ => {}
        }

        if self.focus == Focus::Side {
            match k.code {
                KeyCode::Up | KeyCode::Char('k') => self.go_page(self.page.saturating_sub(1)),
                KeyCode::Down | KeyCode::Char('j') => self.go_page(self.page + 1),
                KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                    if !self.selectable().is_empty() {
                        self.focus = Focus::Main;
                    }
                }
                KeyCode::Esc | KeyCode::Char('q') => self.request_quit(),
                _ => {}
            }
            return;
        }

        let row = self.current();
        let field = row.as_ref().and_then(|r| r.field().cloned());
        if self.page_id() == "controller" && self.controller_key(k.code, &field) {
            return;
        }
        if self.is_sys_page() {
            let key = match k.code {
                KeyCode::Enter | KeyCode::Char(' ') => Some(sys::Key::Enter),
                KeyCode::Left | KeyCode::Char('h') => Some(sys::Key::Left),
                KeyCode::Right | KeyCode::Char('l') => Some(sys::Key::Right),
                KeyCode::Delete | KeyCode::Char('x') => Some(sys::Key::Del),
                KeyCode::Char(c) if !ctrl && !matches!(c, 'j' | 'k' | 'q' | 'J' | 'K') => {
                    Some(sys::Key::Char(c))
                }
                _ => None,
            };
            if let Some(key) = key {
                let f = match &field {
                    Some(Field::Sys(f)) => Some(f.clone()),
                    _ if matches!(key, sys::Key::Char(_)) => Some(String::new()),
                    _ => None,
                };
                if let Some(f) = f {
                    let act = self.sys_key(&f, key);
                    self.do_act(act);
                    return;
                }
            }
        }
        match k.code {
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => self.focus = Focus::Side,
            KeyCode::Up | KeyCode::Char('K') if shift || k.code == KeyCode::Char('K') => {
                self.shift(field, -1)
            }
            KeyCode::Down | KeyCode::Char('J') if shift || k.code == KeyCode::Char('J') => {
                self.shift(field, 1)
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(false),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(true),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Right | KeyCode::Char('l') => {
                if let Some(f) = &field {
                    let dir = if matches!(k.code, KeyCode::Left | KeyCode::Char('h')) {
                        -1
                    } else {
                        1
                    };
                    pages::cycle(&mut self.cfg, f, dir);
                    self.select_field(f);
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => match (&row, &field) {
                (Some(Row::Theme { idx, .. }), _) => {
                    self.cfg.appearance.theme = THEMES[*idx].id.to_string()
                }
                (_, Some(Field::Browser(id))) => self.browser = Some(id.clone()),
                (_, Some(Field::Wallpaper)) => self.choose_wallpaper(),
                (_, Some(Field::WsWallpaper(i))) => self.choose_ws_wallpaper(*i),
                (_, Some(Field::WsName(i))) => {
                    self.mode = Mode::Rename {
                        index: Some(*i),
                        buf: self.cfg.workspaces.names[*i].clone(),
                    }
                }
                (_, Some(f)) => pages::toggle(&mut self.cfg, f),
                _ => {}
            },
            KeyCode::Char('a') => self.add(),
            KeyCode::Delete | KeyCode::Char('x') if matches!(field, Some(Field::Wallpaper)) => {
                self.cfg.desktop.wallpaper.clear()
            }
            KeyCode::Delete | KeyCode::Char('x') if matches!(field, Some(Field::WsWallpaper(_))) => {
                if let Some(Field::WsWallpaper(i)) = field {
                    self.cfg.workspaces.set_wallpaper(i, "");
                }
            }
            KeyCode::Delete | KeyCode::Char('x') if matches!(field, Some(Field::WsName(_))) => {
                if let Some(f @ Field::WsName(i)) = &field {
                    // Keep at least one workspace.
                    if self.cfg.workspaces.names.len() > 1 {
                        self.cfg.workspaces.remove(*i);
                    }
                    self.select_field(f);
                }
            }
            KeyCode::Delete | KeyCode::Char('x') => {
                if let Some(f) = &field
                    && let Some((list, i)) = pages::list_mut(&mut self.cfg, f)
                {
                    // Keep at least one workspace.
                    if !(matches!(f, Field::WsName(_)) && list.len() == 1) && i < list.len() {
                        list.remove(i);
                    }
                    self.select_field(f);
                }
            }
            KeyCode::Char('q') => self.request_quit(),
            _ => {}
        }
    }

    /// Moves the selected list entry up or down.
    fn shift(&mut self, field: Option<Field>, dir: i32) {
        let Some(f) = field else { return };
        if let Field::WsName(i) = f {
            let j = i as i32 + dir;
            if j >= 0 && (j as usize) < self.cfg.workspaces.names.len() {
                self.cfg.workspaces.swap(i, j as usize);
                self.select_field(&Field::WsName(j as usize));
            }
            return;
        }
        let Some((list, i)) = pages::list_mut(&mut self.cfg, &f) else {
            return;
        };
        let j = i as i32 + dir;
        if j < 0 || j as usize >= list.len() {
            return;
        }
        list.swap(i, j as usize);
        let moved = match f {
            Field::DockItem(s, _) => Field::DockItem(s, j as usize),
            Field::MenuItem(_) => Field::MenuItem(j as usize),
            Field::Favorite(_) => Field::Favorite(j as usize),
            Field::WsName(_) => Field::WsName(j as usize),
            other => other,
        };
        self.select_field(&moved);
    }

    fn request_quit(&mut self) {
        if self.dirty() {
            self.mode = Mode::ConfirmQuit;
        } else {
            self.quit = true;
        }
    }

    // --- drawing -------------------------------------------------------------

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
            Layout::horizontal([Constraint::Length(26), Constraint::Min(20)]).areas(body);

        let white = Color::Rgb(255, 255, 255);
        let page_label = SETTINGS_PAGES[self.page].1;
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    " entropy_settings ",
                    Style::default()
                        .fg(white)
                        .bg(c(p.accent))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" │ ", Style::default().fg(c(p.bright))),
                Span::styled(
                    page_label,
                    Style::default().fg(c(p.text)).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    "    F1 help · Tab switch pane · ^S apply · ^Q quit",
                    Style::default().fg(c(p.muted)),
                ),
            ]))
            .style(Style::default().bg(c(p.surface))),
            top,
        );

        // Sidebar.
        let mut lines = vec![Line::from(heading(p, "SETTINGS"))];
        for (i, (_, label, built)) in SETTINGS_PAGES.iter().enumerate() {
            let n = if i < 9 {
                format!(" {} ", i + 1)
            } else {
                "   ".into()
            };
            let active = i == self.page;
            let line = if active {
                let bg = if self.focus == Focus::Side {
                    p.mid
                } else {
                    p.deep
                };
                Line::from(vec![
                    Span::styled(n, Style::default().fg(white).add_modifier(Modifier::BOLD)),
                    Span::styled(
                        format!("{label:<22}"),
                        Style::default().fg(white).add_modifier(Modifier::BOLD),
                    ),
                ])
                .style(Style::default().bg(c(bg)))
            } else {
                Line::from(vec![
                    Span::styled(n, Style::default().fg(c(p.mid))),
                    Span::styled(
                        *label,
                        Style::default().fg(if *built { c(p.text) } else { c(p.muted) }),
                    ),
                ])
            };
            lines.push(line);
        }
        f.render_widget(
            Paragraph::new(lines).block(
                Block::default()
                    .borders(Borders::RIGHT)
                    .border_style(Style::default().fg(c(p.line))),
            ),
            side,
        );

        // Page.
        let rows = self.rows();
        let sel = if self.focus == Focus::Main {
            Some(self.sel)
        } else {
            None
        };
        let lines: Vec<Line> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| self.row_line(r, sel == Some(i)))
            .collect();
        let h = main.height as usize;
        let scroll = if self.sel + 3 > h {
            (self.sel + 3 - h) as u16
        } else {
            0
        };
        let inner = main.inner(ratatui::layout::Margin {
            horizontal: 1,
            vertical: 0,
        });
        f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
        // Mark drawings, while nothing covers the page and they fit whole.
        let mut want = Vec::new();
        if matches!(self.mode, Mode::Normal) {
            for (i, r) in rows.iter().enumerate() {
                if let Row::Pics {
                    places,
                    cols,
                    rows: h,
                    ..
                } = r
                    && i >= scroll as usize
                    && i - scroll as usize + *h as usize <= inner.height as usize
                {
                    for &(mark, x) in places {
                        if x + cols <= inner.width {
                            want.push(graphics::Place {
                                mark,
                                x: inner.x + x,
                                y: inner.y + (i - scroll as usize) as u16,
                                cols: *cols,
                                rows: *h,
                            });
                        }
                    }
                }
            }
        }
        *self.marks_want.borrow_mut() = want;

        // Status line: [fields].
        let fields = [
            page_label.to_string(),
            format!(
                "theme {}",
                palette::theme(&self.cfg.appearance.theme)
                    .map(|t| t.label(self.cfg.appearance.bright))
                    .unwrap_or("?".into())
            ),
            if self.dirty() {
                "unsaved".into()
            } else {
                "saved".into()
            },
        ];
        let mut spans = vec![Span::raw(" ")];
        for fl in fields {
            spans.push(Span::styled("[", Style::default().fg(c(p.bright))));
            spans.push(Span::styled(fl, Style::default().fg(c(p.text))));
            spans.push(Span::styled("] ", Style::default().fg(c(p.bright))));
        }
        if !self.msg.is_empty() {
            spans.push(Span::styled(self.msg.clone(), Style::default().fg(c(p.ok))));
        }
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::default().bg(c(p.surface))),
            status,
        );

        let hints = match (&self.mode, &self.focus, self.page_id()) {
            (
                Mode::Picker {
                    target: Target::Wallpaper | Target::WsWallpaper(_),
                    ..
                },
                ..,
            ) => "type to filter, or a full path · ↑↓ choose · Enter use · Esc cancel",
            (Mode::Picker { .. }, ..) => "type to filter · ↑↓ choose · Enter add · Esc cancel",
            (Mode::Rename { .. }, ..) => "type a name · Enter save · Esc cancel",
            (Mode::ConfirmQuit, ..) => {
                "unsaved changes: s save and quit · d discard and quit · Esc stay"
            }
            (Mode::Form(f), ..) => f.note.as_str(),
            (Mode::Confirm(_), ..) => "←→ choose · Enter confirm · Esc cancel",
            (Mode::Job, ..) => match &self.job {
                Some(j) if j.question.is_some() => "Enter yes · Esc no",
                Some(j) if j.done.is_some() => "Enter close",
                _ => "working…",
            },
            (_, Focus::Side, _) => "↑↓ category · Enter or Tab open · 1-9 jump · q quit",
            (_, _, "dock") => {
                "←→ change value · Enter toggle · a add block · Del remove · Shift+↑↓ move · ^S apply"
            }
            (_, _, "menu") => "Enter toggle · a add · Del remove · Shift+↑↓ move · ^S apply",
            (_, _, "workspaces") => {
                "←→ count · Enter rename · a add · Del remove · Shift+↑↓ move · ^S apply"
            }
            (_, _, "sound") => "←→ volume · Enter default or mute · m mute · changes at once",
            (_, _, "network") => "Enter connect · Del forget · r search again",
            (_, _, "bluetooth") => "Enter connect or pair · s search · Del forget",
            (_, _, "power") => "←→ change · Enter choose · ^S apply the timers",
            (_, _, "display") => "Enter pick an output · ←→ change · ^S apply",
            (_, _, "users") => "Enter options · a add a user",
            (_, _, "memory") => "Enter choose · ←→ size · for everyone: admin password",
            (_, _, "updates") => "Enter choose · versions need the admin password",
            _ => "↑↓ choose · Enter select · ^S apply · Esc back",
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!("[{}] ", self.page_id()),
                    Style::default().fg(c(p.accent)),
                ),
                Span::styled(hints, Style::default().fg(c(p.muted))),
            ])),
            prompt,
        );

        match &self.mode {
            Mode::Picker {
                items,
                filter,
                sel,
                target,
            } => {
                let title = if matches!(target, Target::Wallpaper) {
                    " Wallpaper "
                } else {
                    " Add "
                };
                self.draw_picker(f, area, title, items, filter, *sel)
            }
            Mode::Rename { index, buf } => {
                let title = if index.is_some() {
                    " Rename workspace "
                } else {
                    " New workspace "
                };
                let r = centered(area, 44, 3);
                f.render_widget(Clear, r);
                f.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(buf.clone(), Style::default().fg(c(p.text))),
                        Span::styled("█", Style::default().fg(c(p.accent))),
                    ]))
                    .block(self.popup(title)),
                    r,
                );
            }
            Mode::ConfirmQuit => {
                let r = centered(area, 50, 3);
                f.render_widget(Clear, r);
                f.render_widget(
                    Paragraph::new(" s save and quit · d discard · Esc stay")
                        .style(Style::default().fg(c(p.text)))
                        .block(self.popup(" Unsaved changes ")),
                    r,
                );
            }
            Mode::Help => {
                let r = centered(area, 62, 14);
                f.render_widget(Clear, r);
                let help = [
                    ("Tab / Esc", "switch between the categories and the page"),
                    ("1-9", "jump to a category"),
                    ("↑↓ or j k", "move"),
                    ("←→ or h l", "change a ‹ value ›"),
                    ("Enter / Space", "toggle, choose, rename"),
                    ("a", "add a block, step, favorite or workspace"),
                    ("Del or x", "remove the selected entry"),
                    ("Shift+↑↓ or J K", "move the selected entry"),
                    ("^S", "apply"),
                    ("^Q", "quit"),
                ];
                let lines: Vec<Line> = help
                    .iter()
                    .map(|(k, d)| {
                        Line::from(vec![
                            Span::styled(format!(" {k:<17}"), Style::default().fg(c(p.accent))),
                            Span::styled(*d, Style::default().fg(c(p.text))),
                        ])
                    })
                    .collect();
                f.render_widget(Paragraph::new(lines).block(self.popup(" Keys ")), r);
            }
            Mode::Form(form) => self.draw_form(f, area, form),
            Mode::Confirm(c) => self.draw_confirm(f, area, c),
            Mode::Job => self.draw_job(f, area),
            Mode::Normal => {}
        }
    }

    fn draw_form(&self, f: &mut Frame, area: Rect, form: &sys::Form) {
        let p = &self.pal;
        let r = centered(area, 62, form.fields.len() as u16 * 2 + 3);
        f.render_widget(Clear, r);
        let mut lines = vec![Line::raw("")];
        for (i, fl) in form.fields.iter().enumerate() {
            let on = i == form.sel;
            let shown = if fl.secret {
                "•".repeat(fl.value.chars().count())
            } else {
                fl.value.clone()
            };
            let mut spans = vec![
                Span::styled(
                    if on { " ▸ " } else { "   " },
                    Style::default().fg(c(p.bright)),
                ),
                Span::styled(format!("{:<12}", fl.label), Style::default().fg(c(p.text2))),
            ];
            if fl.choices.is_empty() {
                spans.push(Span::styled(
                    format!(" {shown:<38}"),
                    Style::default().fg(c(p.text)).bg(c(p.raised)),
                ));
                if on {
                    spans.push(Span::styled("█", Style::default().fg(c(p.accent))));
                }
            } else {
                spans.push(Span::styled(
                    format!("‹ {shown} ›"),
                    if on {
                        Style::default().fg(Color::Rgb(255, 255, 255)).bg(c(p.mid))
                    } else {
                        Style::default().fg(c(p.text))
                    },
                ));
            }
            lines.push(Line::from(spans));
            lines.push(Line::raw(""));
        }
        f.render_widget(Paragraph::new(lines).block(self.popup(&form.title)), r);
    }

    fn draw_confirm(&self, f: &mut Frame, area: Rect, cf: &sys::Confirm) {
        let p = &self.pal;
        let vertical = cf.buttons.len() > 3;
        let extra = if cf.deadline.is_some() { 2 } else { 0 };
        let h = cf.lines.len() as u16
            + if vertical {
                cf.buttons.len() as u16 + 1
            } else {
                2
            }
            + 3
            + extra;
        let r = centered(area, 66, h);
        f.render_widget(Clear, r);
        let mut lines = vec![Line::raw("")];
        for l in &cf.lines {
            lines.push(Line::from(Span::styled(
                l.clone(),
                Style::default().fg(c(p.text)),
            )));
        }
        if let Some((at, i)) = cf.deadline {
            let left = at.saturating_duration_since(Instant::now()).as_secs() + 1;
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {} in ", cf.buttons[i].0),
                    Style::default().fg(c(p.text2)),
                ),
                Span::styled(
                    format!("{left} s"),
                    Style::default()
                        .fg(c(p.bright))
                        .add_modifier(Modifier::BOLD),
                ),
            ]));
        }
        lines.push(Line::raw(""));
        let button = |i: usize, label: &str| {
            if i == cf.sel {
                Span::styled(
                    format!(" {label} "),
                    Style::default()
                        .fg(Color::Rgb(255, 255, 255))
                        .bg(c(p.accent))
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Span::styled(
                    format!(" {label} "),
                    Style::default().fg(c(p.text)).bg(c(p.raised)),
                )
            }
        };
        if vertical {
            for (i, (label, _)) in cf.buttons.iter().enumerate() {
                lines.push(Line::from(vec![Span::raw("  "), button(i, label)]));
            }
        } else {
            let mut spans = vec![Span::raw("  ")];
            for (i, (label, _)) in cf.buttons.iter().enumerate() {
                spans.push(button(i, label));
                spans.push(Span::raw("   "));
            }
            lines.push(Line::from(spans));
        }
        f.render_widget(Paragraph::new(lines).block(self.popup(&cf.title)), r);
    }

    fn draw_job(&self, f: &mut Frame, area: Rect) {
        let p = &self.pal;
        let Some(job) = &self.job else { return };
        let r = centered(area, 76, 16.min(area.height));
        f.render_widget(Clear, r);
        let room = r.height.saturating_sub(6) as usize;
        let mut lines = vec![Line::raw("")];
        let status = match &job.done {
            None => {
                // The diamond's filled half goes round clockwise (top, right,
                // bottom, left).
                let spin =
                    ["⬘", "⬗", "⬙", "⬖"][(job.started.elapsed().as_millis() / 250 % 4) as usize];
                let waiting = matches!(job.kind, sys::JobKind::Admin) && job.lines.is_empty();
                Span::styled(
                    format!(
                        "  {spin} {}",
                        if waiting {
                            "Waiting for the admin password…"
                        } else {
                            "Working…"
                        }
                    ),
                    Style::default().fg(c(p.bright)),
                )
            }
            Some(Ok(())) => Span::styled(
                "  ✓ Done.",
                Style::default().fg(c(p.ok)).add_modifier(Modifier::BOLD),
            ),
            Some(Err(e)) => Span::styled(
                format!(
                    "  ✗ {}",
                    if e.is_empty() {
                        "It didn't work; the last lines say why."
                    } else {
                        e
                    }
                ),
                Style::default().fg(c(p.error)).add_modifier(Modifier::BOLD),
            ),
        };
        lines.push(Line::from(status));
        lines.push(Line::raw(""));
        let w = r.width.saturating_sub(6) as usize;
        for l in job.lines.iter().rev().take(room).rev() {
            let t: String = l.chars().take(w).collect();
            lines.push(Line::from(Span::styled(
                format!("  {t}"),
                Style::default().fg(c(p.muted)),
            )));
        }
        if let Some(q) = &job.question {
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {q}  "),
                    Style::default().fg(c(p.text)).add_modifier(Modifier::BOLD),
                ),
                Span::styled("Enter yes · Esc no", Style::default().fg(c(p.muted))),
            ]));
        }
        f.render_widget(
            Paragraph::new(lines).block(self.popup(&format!(" {} ", job.title))),
            r,
        );
    }

    fn popup<'a>(&self, title: &'a str) -> Block<'a> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(if self.pal.is_bright {
                BorderType::Thick
            } else {
                BorderType::Plain
            })
            .border_style(Style::default().fg(c(self.pal.accent)))
            .title(Span::styled(
                title,
                Style::default()
                    .fg(c(self.pal.bright))
                    .add_modifier(Modifier::BOLD),
            ))
            .style(Style::default().bg(c(self.pal.surface)))
    }

    fn draw_picker(
        &self,
        f: &mut Frame,
        area: Rect,
        title: &str,
        items: &[(String, String)],
        filter: &str,
        sel: usize,
    ) {
        let p = &self.pal;
        let r = centered(area, 72, area.height.saturating_sub(6).min(22));
        f.render_widget(Clear, r);
        let fl = filter.to_lowercase();
        let shown: Vec<&(String, String)> = items
            .iter()
            .filter(|(id, l)| l.to_lowercase().contains(&fl) || id.to_lowercase().contains(&fl))
            .collect();
        let mut lines = vec![
            Line::from(vec![
                Span::styled(" / ", Style::default().fg(c(p.accent))),
                Span::styled(filter.to_string(), Style::default().fg(c(p.text))),
                Span::styled("█", Style::default().fg(c(p.accent))),
            ]),
            Line::raw(""),
        ];
        let room = r.height.saturating_sub(4) as usize;
        let start = sel.saturating_sub(room.saturating_sub(1));
        for (i, (id, label)) in shown.iter().enumerate().skip(start).take(room) {
            let on = i == sel;
            let st = if on {
                Style::default().bg(c(p.deep))
            } else {
                Style::default()
            };
            lines.push(
                Line::from(vec![
                    Span::styled(
                        if on { " ▸ " } else { "   " },
                        Style::default().fg(c(p.bright)),
                    ),
                    Span::styled(format!("{label:<24}"), Style::default().fg(c(p.text))),
                    Span::styled(id.clone(), Style::default().fg(c(p.muted))),
                ])
                .style(st),
            );
        }
        if shown.is_empty() {
            lines.push(Line::from(Span::styled(
                "   nothing matches",
                Style::default().fg(c(p.muted)),
            )));
        }
        f.render_widget(Paragraph::new(lines).block(self.popup(title)), r);
    }

    fn row_line(&self, r: &Row, sel: bool) -> Line<'static> {
        let p = &self.pal;
        let white = Color::Rgb(255, 255, 255);
        let st = |rgb: Rgb| Style::default().fg(c(rgb));
        let marker = || Span::styled(if sel { " ▸ " } else { "   " }, st(p.bright));
        let line = match r {
            Row::Blank => Line::raw(""),
            Row::Head(t, hint) => Line::from(vec![
                heading(p, t),
                Span::styled(
                    if hint.is_empty() {
                        String::new()
                    } else {
                        format!("   {hint}")
                    },
                    st(p.muted),
                ),
            ]),
            Row::Note(t) => Line::from(Span::styled(format!("   {t}"), st(p.muted))),
            Row::Group(t) => Line::from(Span::styled(format!("   {t}"), st(p.mid))),
            Row::Choice { label, value, .. } => {
                let v = format!("‹ {value} ›");
                Line::from(vec![
                    marker(),
                    Span::styled(format!("{label:<13}"), st(p.text)),
                    if sel {
                        Span::styled(
                            v,
                            Style::default()
                                .fg(white)
                                .bg(c(p.mid))
                                .add_modifier(Modifier::BOLD),
                        )
                    } else {
                        Span::styled(v, st(p.text))
                    },
                ])
            }
            Row::Check { label, on, .. } => Line::from(vec![
                marker(),
                Span::styled(
                    if *on { "[x] " } else { "[ ] " },
                    st(if *on { p.accent } else { p.muted }),
                ),
                Span::styled(label.clone(), st(if *on { p.text } else { p.text2 })),
            ]),
            Row::Item {
                glyph,
                name,
                kind,
                note,
                ..
            } => Line::from(vec![
                marker(),
                Span::styled(
                    format!("{glyph:<3}"),
                    st(if sel { p.bright } else { p.accent }),
                ),
                Span::styled(format!("{name:<20}"), st(p.text)),
                Span::styled(format!("{kind:<10}"), st(p.text2)),
                Span::styled(note.clone(), st(p.muted)),
            ]),
            Row::Theme { idx, current } => {
                let t = &THEMES[*idx];
                Line::from(vec![
                    marker(),
                    Span::styled(
                        "  ",
                        Style::default().bg(c(t.palette(self.cfg.appearance.bright).accent)),
                    ),
                    Span::styled(format!(" {:<12}", t.name), st(p.text)),
                    Span::styled(t.blurb, st(p.muted)),
                    Span::styled(if *current { "   ✓ chosen" } else { "" }, st(p.accent)),
                ])
            }
            Row::Info(k, v) => Line::from(vec![
                Span::styled(format!("   {k:<12}"), st(p.text2)),
                Span::styled(v.clone(), st(p.text)),
            ]),
            Row::Meter {
                label, pct, muted, ..
            } => {
                let w = 20usize;
                let n = (*pct as usize * w).div_ceil(100).min(w);
                let fill = if *muted {
                    p.muted
                } else if sel {
                    p.bright
                } else {
                    p.accent
                };
                let name: String = label.chars().take(16).collect();
                Line::from(vec![
                    marker(),
                    Span::styled(format!("{name:<17}"), st(p.text)),
                    Span::styled("█".repeat(n), st(fill)),
                    Span::styled("█".repeat(w - n), st(p.raised)),
                    Span::styled(format!(" {pct:>3}%"), st(p.text)),
                    Span::styled(if *muted { "  muted" } else { "" }, st(p.muted)),
                ])
            }
            Row::Art(spans) | Row::Pics { spans, .. } => Line::from(
                spans
                    .iter()
                    .map(|(t, tone)| {
                        let col = match tone {
                            pages::Tone::Text => p.text,
                            pages::Tone::Dim => p.text2,
                            pages::Tone::Muted => p.muted,
                            pages::Tone::Line => p.line,
                            pages::Tone::Accent => p.accent,
                            pages::Tone::Faint => p.raised,
                        };
                        Span::styled(t.clone(), st(col))
                    })
                    .collect::<Vec<_>>(),
            ),
        };
        if sel {
            line.style(Style::default().bg(c(p.deep)))
        } else {
            line
        }
    }
}

/// A section heading: `accent` capitals, or in a Bright theme a badge,
/// white on the bar colour (style guide F2).
fn heading(p: &Palette, t: &str) -> Span<'static> {
    let bold = Style::default().add_modifier(Modifier::BOLD);
    if p.is_bright {
        Span::styled(
            format!(" {t} "),
            bold.fg(Color::Rgb(255, 255, 255)).bg(c(p.dim)),
        )
    } else {
        Span::styled(format!(" {t}"), bold.fg(c(p.accent)))
    }
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

fn main() -> anyhow::Result<()> {
    let mut start = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--page" => start = args.next(),
            "--idle-args" => {
                println!("{}", ShellConfig::load().power.swayidle_args());
                return Ok(());
            }
            "--night-light" => {
                use std::os::unix::process::CommandExt;
                let Some(a) = ShellConfig::load().night.wlsunset_args() else {
                    return Ok(());
                };
                return Err(Command::new("wlsunset").args(a).exec().into());
            }
            "--apply-displays" => return sys::display::apply_saved(),
            "-h" | "--help" => {
                let ids: Vec<&str> = SETTINGS_PAGES.iter().map(|p| p.0).collect();
                println!(
                    "usage: entropy-settings [--page ID]\npages: {}",
                    ids.join(", ")
                );
                return Ok(());
            }
            _ => anyhow::bail!("unknown option {a} (try --help)"),
        }
    }
    let cfg = ShellConfig::load();
    let browser = current_browser();
    let (tx, rx) = channel();
    let mut app = App {
        saved: cfg.clone(),
        cfg,
        apps: desktop::all_apps(),
        browser_saved: browser.clone(),
        browser,
        pal: Palette::load(),
        page: 0,
        focus: Focus::Side,
        sel: 0,
        mode: Mode::Normal,
        msg: String::new(),
        quit: false,
        sys: sys::Sys::default(),
        tx,
        rx,
        probing: false,
        probe_now: true,
        last_probe: Instant::now(),
        job: None,
        job_stdin: None,
        term_cmd: None,
        kitty: graphics::supported().then(graphics::Kitty::default),
        marks_want: Default::default(),
        pad_layout: None,
        pad_record: None,
    };
    app.go_page(0);
    if let Some(id) = start {
        if let Some(i) = SETTINGS_PAGES.iter().position(|p| p.0 == id) {
            app.go_page(i);
            // A system page has nothing to choose until it has read the system.
            if !app.selectable().is_empty() || app.is_sys_page() {
                app.focus = Focus::Main;
            }
        }
    }

    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen)?;
    let mut term = Terminal::new(CrosstermBackend::new(out))?;
    let result = (|| -> anyhow::Result<()> {
        while !app.quit {
            app.tick();
            if let Some(argv) = app.term_cmd.take() {
                // Hand the terminal to the command (passwd), then come back.
                disable_raw_mode()?;
                execute!(
                    term.backend_mut(),
                    LeaveAlternateScreen,
                    crossterm::cursor::Show
                )?;
                let ok = Command::new(&argv[0])
                    .args(&argv[1..])
                    .status()
                    .is_ok_and(|s| s.success());
                print!(
                    "\n{} Press Enter to go back to Settings.",
                    if ok { "Done." } else { "Nothing was changed." }
                );
                let _ = io::stdout().flush();
                let _ = io::stdin().read_line(&mut String::new());
                enable_raw_mode()?;
                execute!(term.backend_mut(), EnterAlternateScreen)?;
                term.clear()?;
                if let Some(k) = &mut app.kitty {
                    k.forget();
                }
                app.msg = if ok {
                    "Password changed.".into()
                } else {
                    String::new()
                };
            }
            term.draw(|f| app.draw(f))?;
            if let Some(k) = &mut app.kitty {
                let want = app.marks_want.borrow();
                k.sync(term.backend_mut(), &want, app.pal.bright)?;
            }
            if event::poll(Duration::from_millis(200))?
                && let Event::Key(k) = event::read()?
                && k.kind == KeyEventKind::Press
            {
                app.key(k);
            }
        }
        Ok(())
    })();
    if app.kitty.is_some() {
        graphics::Kitty::clear(term.backend_mut())?;
    }
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen)?;
    result
}
