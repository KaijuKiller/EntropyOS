//! entropy-stepmenu: the Entropy_OS step menu.
//!
//! A NeXTSTEP-style cascade of steps on a full-screen, see-through overlay
//! (so a click anywhere else closes it). Steps open on click (or on hover:
//! Settings › Step menu);
//! right-click an app for Favorites / Dock / main-menu actions. Keys: arrows
//! or hjkl, Enter, Esc, and the Menu key (or `m`) for the right-click menu.
//!
//!   entropy-stepmenu              open at the top-left (or close if open)
//!   entropy-stepmenu --at-pointer open where the pointer is
//!   entropy-stepmenu --from-dock  open beside the dock's corner block
//!
//! Tear-off steps: each step has a strip on top with a pin. Click the pin, or
//! drag the strip, and the step stays open as a panel on the desktop
//! (`--panel STEP --at X,Y`, a process of its own), until its × is clicked.
//! Open panels are saved in shell.toml ([menu] panels) and come back at
//! login (`--restore-panels`). A panel's submenus open in the usual menu,
//! drawn over the panel (`--root STEP --at X,Y --open ROW`).

mod menu;

use std::{path::PathBuf, time::Duration};

use anyhow::Context as _;
use entropy_shell::{
    Palette, Rgb, ShellConfig, desktop,
    render::{Canvas, Icons, Text},
};
use menu::{Act, Catalog, Icon, Row};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};

const NAMESPACE: &str = "entropy-stepmenu";

/// With ENTROPY_TRACE set, notes how long each start-up step took (stderr,
/// so the journal for a session service).
fn trace(what: &str) {
    static START: std::sync::OnceLock<Option<std::time::Instant>> = std::sync::OnceLock::new();
    if let Some(t0) = START.get_or_init(|| std::env::var_os("ENTROPY_TRACE").map(|_| std::time::Instant::now())) {
        eprintln!("entropy-stepmenu[{}]: {what} at {} ms", std::process::id(), t0.elapsed().as_millis());
    }
}
const ROW: i32 = 26;
const BORDER: i32 = 2;
const HEAD: i32 = 24;
const SEP: i32 = 7;
const FONT: u32 = 16;
const HEAD_FONT: u32 = 14;
const MARGIN: i32 = 8;
/// The mark beside the first status line.
const MARK: i32 = 20;
/// The tear-off strip at the top of a step.
const STRIP: i32 = 20;

/// The strip at the top of a step.
#[derive(Clone, Debug, PartialEq)]
enum Strip {
    /// None: context menus and confirmations.
    None,
    /// In the menu: a pin that tears the step off.
    Pin(String),
    /// A torn-off panel (or the menu drawn over one): its name and ×.
    Panel(String),
}

impl Strip {
    fn h(&self) -> i32 {
        if *self == Strip::None { 0 } else { STRIP }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum StripPart {
    Bar,
    Button,
}

fn row_height(r: &Row) -> i32 {
    match r {
        Row::Item(_) => ROW,
        Row::Sep => SEP,
        Row::Head(_) => HEAD,
        Row::Status {
            first: true,
            last: true,
            ..
        } => 32,
        Row::Status { first: true, .. } | Row::Status { last: true, .. } => 24,
        Row::Status { .. } => 16,
    }
}

struct Column {
    rows: Vec<Row>,
    sel: Option<usize>,
    x: i32,
    y: i32,
    w: i32,
    /// For submenus: the row in the previous column that opened this one.
    from: Option<usize>,
    strip: Strip,
}

impl Column {
    fn h(&self) -> i32 {
        2 * BORDER + self.strip.h() + self.rows.iter().map(row_height).sum::<i32>()
    }

    /// Top of row `i`, relative to the column.
    fn row_top(&self, i: usize) -> i32 {
        BORDER + self.strip.h() + self.rows[..i].iter().map(row_height).sum::<i32>()
    }

    /// Which part of the strip (x, y) is on, if any.
    fn strip_hit(&self, x: f64, y: f64) -> Option<StripPart> {
        let (x, y) = (x as i32, y as i32);
        if self.strip == Strip::None
            || x < self.x
            || x >= self.x + self.w
            || y < self.y
            || y >= self.y + BORDER + STRIP
        {
            return None;
        }
        Some(if x >= self.x + self.w - BORDER - STRIP - 4 {
            StripPart::Button
        } else {
            StripPart::Bar
        })
    }

    fn hit(&self, x: f64, y: f64) -> Option<Option<usize>> {
        let (x, y) = (x as i32, y as i32);
        if x < self.x || x >= self.x + self.w || y < self.y || y >= self.y + self.h() {
            return None;
        }
        let mut top = self.y + BORDER + self.strip.h();
        for (i, r) in self.rows.iter().enumerate() {
            let h = row_height(r);
            if y >= top && y < top + h {
                return Some(matches!(r, Row::Item(_)).then_some(i));
            }
            top += h;
        }
        Some(None)
    }

    fn items(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Row::Item(_)))
            .map(|(i, _)| i)
            .collect()
    }

    fn item(&self, i: usize) -> Option<&menu::Item> {
        match self.rows.get(i)? {
            Row::Item(it) => Some(it),
            _ => None,
        }
    }
}

/// What this process is.
#[derive(Clone, Debug, PartialEq)]
enum Mode {
    /// The step menu: a full-screen overlay that closes when done.
    Menu,
    /// A torn-off step at (x, y), until its × is clicked.
    Panel { step: String, at: (i32, i32) },
}

#[derive(Default)]
struct Opts {
    at_pointer: bool,
    from_dock: bool,
    at: Option<(i32, i32)>,
    /// --root: the menu starts at this step (opened from its panel).
    root: Option<String>,
    /// --open / --context: a row of the root to open, or right-click.
    open: Option<(usize, bool)>,
}

fn main() -> anyhow::Result<()> {
    let mut o = Opts::default();
    let mut panel: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--at-pointer" => o.at_pointer = true,
            "--from-dock" => o.from_dock = true,
            "--launch" => {
                // Open an app the way the menu does (terminal apps get their
                // own window id), without showing the menu.
                let id = args.next().context("--launch takes a desktop file name")?;
                let id = if id.ends_with(".desktop") { id } else { format!("{id}.desktop") };
                let app = desktop::find(&id).with_context(|| format!("no app {id}"))?;
                desktop::launch(&app);
                return Ok(());
            }
            "--at" => {
                let v = args.next().unwrap_or_default();
                let (x, y) = v.split_once(',').context("--at takes X,Y")?;
                o.at = Some((
                    x.trim().parse().context("--at X")?,
                    y.trim().parse().context("--at Y")?,
                ));
            }
            "--panel" => panel = Some(args.next().context("--panel takes a step")?),
            "--root" => o.root = Some(args.next().context("--root takes a step")?),
            "--open" | "--context" => {
                let row = args.next().context("--open takes a row")?.parse().context("row")?;
                o.open = Some((row, a == "--context"));
            }
            "--restore-panels" => {
                restore_panels();
                return Ok(());
            }
            "-h" | "--help" => {
                eprintln!(
                    "usage: entropy-stepmenu [--at-pointer | --at X,Y | --from-dock | --launch APP]\n\
                     Opens the step menu, or closes it if it is open.\n\
                     --at X,Y opens it there (output coordinates).\n\
                     --launch APP opens APP.desktop as the menu would.\n\
                     --panel STEP --at X,Y keeps STEP open there (main, favorites,\n\
                       applications, settings, session or group:NAME).\n\
                     --restore-panels reopens the panels saved in shell.toml."
                );
                return Ok(());
            }
            _ => anyhow::bail!("unknown option {a}"),
        }
    }
    for step in [&panel, &o.root].into_iter().flatten() {
        anyhow::ensure!(menu::parse_spec(step).is_some(), "no step {step}");
    }

    if let Some(step) = panel {
        // One panel per step: tearing it off again moves it.
        let pidfile = panel_pidfile(&step);
        if let Some(pid) = running_instance(&pidfile) {
            rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
            std::thread::sleep(Duration::from_millis(100));
        }
        std::fs::write(&pidfile, std::process::id().to_string()).ok();
        let at = o.at.unwrap_or((MARGIN, MARGIN));
        let r = run(Mode::Panel { step, at }, o);
        std::fs::remove_file(&pidfile).ok();
        return r;
    }

    let pidfile = pidfile();
    if let Some(pid) = running_instance(&pidfile) {
        // Second press of the menu key closes it.
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
        return Ok(());
    }
    std::fs::write(&pidfile, std::process::id().to_string()).ok();
    if o.at.is_some() {
        o.at_pointer = false;
    }
    let r = run(Mode::Menu, o);
    std::fs::remove_file(&pidfile).ok();
    r
}

/// This program, for starting panels and menus from panels.
fn exe() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "entropy-stepmenu".into())
}

/// Starts a panel for `step` at (x, y) in its own process.
///
/// It gets a systemd user unit of its own where there is one, so it outlives
/// the menu it was torn off from (whose unit would take it down on exit), and
/// KillMode=process, so closing it leaves the apps opened from it running.
fn spawn_panel(step: &str, (x, y): (i32, i32)) {
    let at = format!("{x},{y}");
    let mut cmd = std::process::Command::new("systemd-run");
    cmd.args(["--user", "--quiet", "--collect", "-p", "KillMode=process"]);
    cmd.arg(format!("--description=Entropy_OS menu panel ({step})"));
    for var in ["WAYLAND_DISPLAY", "ENTROPY_TRACE", "ENTROPY_SHELL_FONT"] {
        if let Some(v) = std::env::var_os(var) {
            cmd.arg(format!("--setenv={var}={}", v.to_string_lossy()));
        }
    }
    cmd.args([&exe(), "--panel", step, "--at", &at]);
    let ok = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        desktop::spawn(&format!(
            "{} --panel {} --at {at}",
            desktop::shell_quote(&exe()),
            desktop::shell_quote(step)
        ));
    }
}

/// Reopens the panels left open last time (the session runs this at login).
fn restore_panels() {
    for p in ShellConfig::load().menu.panels {
        if menu::parse_spec(&p.step).is_some() && running_instance(&panel_pidfile(&p.step)).is_none()
        {
            spawn_panel(&p.step, (p.x, p.y));
        }
    }
}

/// Closes the panel for `step` (from the menu drawn over it) and forgets it.
fn close_panel(step: &str) {
    if let Some(pid) = running_instance(&panel_pidfile(step)) {
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
    }
    let mut cfg = ShellConfig::load();
    cfg.remove_panel(step);
    if let Err(e) = cfg.save() {
        eprintln!("entropy-stepmenu: saving shell.toml: {e}");
    }
}

fn save_panel(step: &str, (x, y): (i32, i32)) {
    let mut cfg = ShellConfig::load();
    cfg.set_panel(step, x, y);
    if let Err(e) = cfg.save() {
        eprintln!("entropy-stepmenu: saving shell.toml: {e}");
    }
}

fn panel_pidfile(step: &str) -> PathBuf {
    let safe: String = step
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let mut p = pidfile();
    let name = p.file_name().unwrap().to_string_lossy().replace(".pid", &format!("-panel-{safe}.pid"));
    p.set_file_name(name);
    p
}

fn pidfile() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let display = std::env::var("WAYLAND_DISPLAY")
        .unwrap_or_else(|_| "wayland-0".into())
        .replace('/', "_");
    PathBuf::from(dir).join(format!("{NAMESPACE}-{display}.pid"))
}

fn running_instance(pidfile: &PathBuf) -> Option<rustix::process::Pid> {
    let raw: i32 = std::fs::read_to_string(pidfile).ok()?.trim().parse().ok()?;
    let comm = std::fs::read_to_string(format!("/proc/{raw}/comm")).ok()?;
    if !comm.trim_start_matches('.').starts_with("entropy-stepmen")
        || raw == std::process::id() as i32
    {
        return None;
    }
    rustix::process::Pid::from_raw(raw)
}

fn run(mode: Mode, o: Opts) -> anyhow::Result<()> {
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;

    let surface = compositor.create_surface(&qh);
    let layer = match &mode {
        Mode::Menu => {
            let l = layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some(NAMESPACE), None);
            l.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            l.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            l.set_exclusive_zone(-1);
            // Ask for the surface now: the compositor configures it while
            // the rows are built.
            l.commit();
            l
        }
        Mode::Panel { .. } => {
            // Above windows, sized to the step; placed by margins.
            let l = layer_shell.create_layer_surface(&qh, surface, Layer::Top, Some("entropy-stepmenu-panel"), None);
            l.set_anchor(Anchor::TOP | Anchor::LEFT);
            l.set_keyboard_interactivity(KeyboardInteractivity::None);
            l.set_exclusive_zone(-1);
            l
        }
    };

    trace("start");
    let catalog = Catalog::load();
    trace("apps loaded");
    let pool = SlotPool::new(256 * 256 * 4, &shm)?;
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        size: (0, 0),
        scale: 1,
        configured: false,
        pal: Palette::load(),
        text: Text::terminus()?,
        icons: Icons::default(),
        mark: None,
        columns: Vec::new(),
        context: None,
        focus: 0,
        positioned: !o.at_pointer,
        want: o.at,
        from_dock: o.from_dock,
        pointer_pos: None,
        pointer: None,
        keyboard: None,
        exit: false,
        catalog,
        mode: mode.clone(),
        drag: None,
        pending: o.open,
        drawn: false,
        hint: None,
    };
    // The first column: the main menu, a --root step, or the panel's step.
    let (step, strip) = match (&mode, &o.root) {
        (Mode::Panel { step, .. }, _) => (step.clone(), Strip::Panel(step.clone())),
        (Mode::Menu, Some(root)) => (root.clone(), Strip::Panel(root.clone())),
        (Mode::Menu, None) => ("main".to_string(), Strip::Pin("main".into())),
    };
    let rows = app.catalog.step(&step).context("no such step")?;
    trace("rows built");
    let min = if step == "main" { 210 } else { 180 };
    let w = app.step_width(&rows, min, &strip);
    let (x, y) = match &mode {
        Mode::Panel { .. } => (0, 0),
        Mode::Menu => o.at.unwrap_or((MARGIN, MARGIN)),
    };
    app.columns.push(Column {
        rows,
        sel: None,
        x,
        y,
        w,
        from: None,
        strip,
    });
    if let Mode::Panel { step, at } = &mode {
        let c = &app.columns[0];
        app.layer.set_size(c.w as u32, c.h() as u32);
        app.layer.set_margin(at.1, 0, 0, at.0);
        save_panel(step, *at);
        // A panel's first commit needs its size, so it waits for the rows.
        app.layer.commit();
    }

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    if o.at_pointer {
        // If the pointer never enters (keyboard-only), open at the corner.
        event_loop
            .handle()
            .insert_source(
                Timer::from_duration(Duration::from_millis(150)),
                |_, _, app| {
                    if !app.positioned {
                        app.positioned = true;
                        app.draw();
                    }
                    TimeoutAction::Drop
                },
            )
            .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    }
    if matches!(mode, Mode::Menu) {
        // Shows the "click to open" hint once the pointer has rested.
        event_loop
            .handle()
            .insert_source(
                Timer::from_duration(Duration::from_millis(100)),
                |_, _, app| {
                    app.hint_tick();
                    TimeoutAction::ToDuration(Duration::from_millis(100))
                },
            )
            .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    }
    if matches!(mode, Mode::Panel { .. }) {
        // A panel stays up for hours: keep its clock, apps and favorites fresh.
        event_loop
            .handle()
            .insert_source(
                Timer::from_duration(Duration::from_secs(20)),
                |_, _, app| {
                    app.refresh_panel();
                    TimeoutAction::ToDuration(Duration::from_secs(20))
                },
            )
            .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    }
    let signals = smithay_client_toolkit::reexports::calloop::signals::Signals::new(&[
        smithay_client_toolkit::reexports::calloop::signals::Signal::SIGTERM,
        smithay_client_toolkit::reexports::calloop::signals::Signal::SIGINT,
    ])?;
    event_loop
        .handle()
        .insert_source(signals, |_, _, app| app.exit = true)
        .map_err(|e| anyhow::anyhow!("signals: {e}"))?;

    while !app.exit {
        event_loop.dispatch(None, &mut app)?;
    }
    Ok(())
}

/// A rendered mark: its id and size in pixels.
type MarkKey = (String, u32);

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    size: (u32, u32),
    scale: i32,
    configured: bool,
    pal: Palette,
    text: Text,
    icons: Icons,
    /// The chosen mark (Settings › Appearance) for the top of the main
    /// column, rendered: (id, size) → RGBA.
    mark: Option<(MarkKey, Option<Vec<u8>>)>,
    catalog: Catalog,

    columns: Vec<Column>,
    /// The right-click menu, and the app it is for.
    context: Option<(Column, desktop::App)>,
    /// Column with the keyboard.
    focus: usize,
    /// False until the menu knows where to open (with --at-pointer).
    positioned: bool,
    /// Where --at asked for the menu; clamped afresh on each configure, since
    /// a compositor can configure a small size first and the real one after.
    want: Option<(i32, i32)>,
    /// Open beside the dock's corner block (--from-dock).
    from_dock: bool,
    pointer_pos: Option<(f64, f64)>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    exit: bool,
    mode: Mode,
    /// A step being dragged by its strip.
    drag: Option<Drag>,
    /// A row of the first column to open (or right-click) once configured.
    pending: Option<(usize, bool)>,
    /// The first frame is up (for ENTROPY_TRACE).
    drawn: bool,
    /// "click to open" beside the pointer, when steps open on click.
    hint: Option<Hint>,
}

/// The pointer is resting on a row that opens a step (column, row); after
/// [`HINT_DELAY`] the hint shows at `at`.
struct Hint {
    row: (usize, usize),
    since: std::time::Instant,
    at: Option<(i32, i32)>,
}

const HINT_DELAY: Duration = Duration::from_millis(500);
const HINT_TEXT: &str = "click to open";

/// Dragging a step by its strip: in the menu it tears off where dropped;
/// a panel just moves.
struct Drag {
    ci: usize,
    /// Pointer position at the press.
    grab: (f64, f64),
    /// The column's (menu) or panel's (panel) position at the press.
    orig: (i32, i32),
    moved: bool,
}

impl App {
    fn width_for(&mut self, rows: &[Row], min: i32) -> i32 {
        let mut w = min;
        for r in rows {
            let need = match r {
                Row::Item(it) => {
                    34 + self.text.width(&it.label, FONT) + if it.opens_step() { 28 } else { 12 }
                }
                Row::Head(t) => 22 + self.text.width(&t.to_uppercase(), HEAD_FONT),
                // The first line has the mark at its right.
                Row::Status { text, first, .. } => {
                    22 + self.text.width(text, FONT) + if *first { MARK + 12 } else { 0 }
                }
                Row::Sep => 0,
            };
            w = w.max(need);
        }
        w.min(360)
    }

    /// Width for a step, room for its strip's title included.
    fn step_width(&mut self, rows: &[Row], min: i32, strip: &Strip) -> i32 {
        let w = self.width_for(rows, min);
        match strip {
            Strip::Pin(s) | Strip::Panel(s) => {
                let title = menu::spec_title(s);
                w.max(22 + self.text.width(&title, HEAD_FONT) + STRIP + 8).min(360)
            }
            Strip::None => w,
        }
    }

    fn is_panel(&self) -> bool {
        matches!(self.mode, Mode::Panel { .. })
    }

    /// Rebuilds a panel's rows (clock, apps, favorites) and resizes it.
    fn refresh_panel(&mut self) {
        let Mode::Panel { step, .. } = self.mode.clone() else { return };
        if self.drag.is_some() {
            return;
        }
        self.catalog = Catalog::load();
        self.pal = Palette::load();
        let Some(rows) = self.catalog.step(&step) else { return };
        let min = if step == "main" { 210 } else { 180 };
        let strip = self.columns[0].strip.clone();
        let w = self.step_width(&rows, min, &strip);
        let c = &mut self.columns[0];
        c.rows = rows;
        c.w = w;
        c.sel = c.sel.filter(|&i| c.item(i).is_some());
        let (w, h) = (c.w as u32, c.h() as u32);
        if (w, h) != self.size {
            self.layer.set_size(w, h);
            self.layer.commit();
        } else {
            self.draw();
        }
    }

    /// Tears column `ci` off where it is drawn now, and closes the menu.
    fn tear_off(&mut self, ci: usize) {
        let c = &self.columns[ci];
        if let Strip::Pin(step) = &c.strip {
            // Saved here too, so it is kept even before the panel is up.
            let at = (c.x.max(0), c.y.max(0));
            save_panel(step, at);
            spawn_panel(step, at);
        }
        self.exit = true;
    }

    /// Opens the full menu over this panel: at row `ri`'s submenu, or its
    /// right-click menu.
    fn menu_from_panel(&self, ri: usize, context: bool) {
        let Mode::Panel { step, at } = &self.mode else { return };
        desktop::spawn(&format!(
            "{} --root {} --at {},{} {} {ri}",
            desktop::shell_quote(&exe()),
            desktop::shell_quote(step),
            at.0,
            at.1,
            if context { "--context" } else { "--open" },
        ));
    }

    fn screen(&self) -> (i32, i32) {
        (self.size.0 as i32, self.size.1 as i32)
    }

    /// Places a new column beside `parent`'s row `row`, keeping it on screen.
    fn place(&mut self, rows: Vec<Row>, parent: usize, row: usize, strip: Strip) -> Column {
        let p = &self.columns[parent];
        let (px, pw, row_y) = (p.x, p.w, p.y + p.row_top(row));
        // Line the first item up with the row that opened the step.
        let lead = strip.h()
            + rows
                .iter()
                .take_while(|r| matches!(r, Row::Head(_)))
                .map(row_height)
                .sum::<i32>();
        let w = self.step_width(&rows, 180, &strip);
        let mut col = Column {
            rows,
            sel: None,
            x: px + pw - BORDER,
            y: row_y - BORDER - lead,
            w,
            from: Some(row),
            strip,
        };
        let (sw, sh) = self.screen();
        if col.x + col.w > sw - MARGIN {
            col.x = (px - col.w + BORDER).max(MARGIN);
        }
        col.y = col.y.min(sh - MARGIN - col.h()).max(MARGIN);
        col
    }

    fn open_sub(&mut self, ci: usize, ri: usize) {
        let Some(Act::Sub(sub)) = self.columns[ci].item(ri).map(|i| i.act.clone()) else {
            return;
        };
        if self.columns.get(ci + 1).is_some_and(|c| c.from == Some(ri)) {
            return; // already open
        }
        self.columns.truncate(ci + 1);
        let rows = self.catalog.sub(&sub);
        let strip = sub.spec().map(Strip::Pin).unwrap_or(Strip::None);
        let col = self.place(rows, ci, ri, strip);
        self.columns.push(col);
    }

    fn select(&mut self, ci: usize, ri: Option<usize>, open: bool) {
        self.focus = ci;
        self.columns[ci].sel = ri;
        if let Some(ri) = ri {
            if self.columns.get(ci + 1).is_some_and(|c| c.from != Some(ri)) {
                self.columns.truncate(ci + 1);
            }
            if open {
                self.open_sub(ci, ri);
            }
        }
    }

    fn open_context(&mut self, app: desktop::App, at: (i32, i32)) {
        let rows = self.catalog.context(&app);
        let w = self.width_for(&rows, 220);
        let mut col = Column {
            rows,
            sel: None,
            x: at.0,
            y: at.1,
            w,
            from: None,
            strip: Strip::None,
        };
        let (sw, sh) = self.screen();
        col.x = col.x.min(sw - MARGIN - col.w).max(MARGIN);
        col.y = col.y.min(sh - MARGIN - col.h()).max(MARGIN);
        self.context = Some((col, app));
    }

    fn activate(&mut self, act: Act) {
        let cfg_change = |f: &dyn Fn(&mut ShellConfig)| {
            let mut cfg = ShellConfig::load();
            f(&mut cfg);
            if let Err(e) = cfg.save() {
                eprintln!("entropy-stepmenu: saving shell.toml: {e}");
            }
        };
        match act {
            Act::Sub(_) => return,
            Act::Back => {
                self.columns.pop();
                self.focus = self.columns.len() - 1;
                self.draw();
                return;
            }
            Act::Run(cmd) => desktop::spawn(&cmd),
            Act::App(a) => desktop::launch(&a),
            Act::Settings(page) => desktop::open_settings(&page),
            Act::Lock => desktop::spawn("swaylock"),
            Act::LogOut => match std::env::var("ENTROPY_SESSION").as_deref() {
                Ok("niri") => desktop::spawn("niri msg action quit --skip-confirmation"),
                _ => desktop::spawn("loginctl terminate-session \"${XDG_SESSION_ID:-self}\""),
            },
            Act::Suspend => desktop::spawn("systemctl suspend"),
            Act::Reboot => desktop::spawn("systemctl reboot"),
            Act::PowerOff => desktop::spawn("systemctl poweroff"),
            Act::ToggleFavorite(id) => cfg_change(&|c| c.toggle_favorite(&id)),
            Act::ToggleDock(id) => cfg_change(&|c| c.toggle_dock_block(&id)),
            Act::ToggleMainMenu(id) => cfg_change(&|c| c.toggle_menu_item(&id)),
        }
        // A panel stays open; the menu is done.
        if !self.is_panel() {
            self.exit = true;
        }
    }

    // --- input ---------------------------------------------------------------

    fn motion(&mut self, x: f64, y: f64) {
        self.pointer_pos = Some((x, y));
        if self.drag.is_some() {
            self.drag_to(x, y);
            return;
        }
        if self.is_panel() {
            let hit = self.columns[0].hit(x, y).flatten();
            if hit != self.columns[0].sel {
                self.columns[0].sel = hit;
                self.draw();
            }
            return;
        }
        if let Some((ctx, _)) = &mut self.context {
            if let Some(hit) = ctx.hit(x, y) {
                ctx.sel = hit;
                self.draw();
            }
            return;
        }
        let on_hover = self.catalog.cfg.menu.open_on_hover;
        for ci in (0..self.columns.len()).rev() {
            if let Some(hit) = self.columns[ci].hit(x, y) {
                if hit.is_some() && (self.columns[ci].sel != hit || self.focus != ci) {
                    if on_hover {
                        self.select(ci, hit, true);
                    } else {
                        // Open on click: pointing only highlights, and a
                        // step already open stays open while the pointer
                        // crosses other rows on its way there.
                        self.focus = ci;
                        self.columns[ci].sel = hit;
                        // Columns to the left show the rows their open
                        // steps came from, whatever was crossed on the way.
                        for j in 0..ci {
                            if let Some(from) = self.columns[j + 1].from {
                                self.columns[j].sel = Some(from);
                            }
                        }
                    }
                    self.draw();
                }
                self.update_hint(ci, hit);
                return;
            }
        }
        self.update_hint(0, None);
    }

    /// Which row the hint is for: one that opens a step not already open,
    /// while steps open on click.
    fn update_hint(&mut self, ci: usize, hit: Option<usize>) {
        let target = hit.filter(|&ri| {
            !self.catalog.cfg.menu.open_on_hover
                && self.columns[ci].item(ri).is_some_and(|it| it.opens_step())
                && !self.columns.get(ci + 1).is_some_and(|c| c.from == Some(ri))
        });
        match (target, &self.hint) {
            (Some(ri), Some(h)) if h.row == (ci, ri) => {}
            (target, old) => {
                let shown = old.as_ref().is_some_and(|h| h.at.is_some());
                self.hint = target.map(|ri| Hint {
                    row: (ci, ri),
                    since: std::time::Instant::now(),
                    at: None,
                });
                if shown {
                    self.draw();
                }
            }
        }
    }

    fn clear_hint(&mut self) {
        if self.hint.take().is_some_and(|h| h.at.is_some()) {
            self.draw();
        }
    }

    fn hint_tick(&mut self) {
        let Some(h) = &mut self.hint else { return };
        let Some((px, py)) = self.pointer_pos else { return };
        if h.at.is_some() || h.since.elapsed() < HINT_DELAY || self.context.is_some() {
            return;
        }
        h.at = Some((px as i32 + 14, py as i32 + 16));
        self.draw();
    }

    fn drag_to(&mut self, x: f64, y: f64) {
        let Some(d) = &mut self.drag else { return };
        let (dx, dy) = (x - d.grab.0, y - d.grab.1);
        if dx.abs() + dy.abs() > 4.0 {
            d.moved = true;
        }
        if !d.moved {
            return;
        }
        match &mut self.mode {
            Mode::Menu => {
                let ci = d.ci;
                let (nx, ny) = (d.orig.0 + dx as i32, d.orig.1 + dy as i32);
                self.columns.truncate(ci + 1);
                self.focus = ci;
                let c = &mut self.columns[ci];
                (c.x, c.y) = (nx, ny);
                self.draw();
            }
            Mode::Panel { at, .. } => {
                // While the button is held, compositors (sway, Smithay's)
                // keep giving positions relative to where the panel was at
                // the press, however it has moved since.
                *at = ((d.orig.0 + dx as i32).max(0), (d.orig.1 + dy as i32).max(0));
                self.layer.set_margin(at.1, 0, 0, at.0);
                self.layer.commit();
            }
        }
    }

    fn release(&mut self) {
        let Some(d) = self.drag.take() else { return };
        match &self.mode {
            Mode::Menu if d.moved => self.tear_off(d.ci),
            Mode::Menu => self.draw(),
            Mode::Panel { step, at } => {
                if d.moved {
                    save_panel(step, *at);
                }
            }
        }
    }

    fn panel_press(&mut self, button: u32, x: f64, y: f64) {
        let Mode::Panel { step, at } = self.mode.clone() else { return };
        let col = &self.columns[0];
        if let Some(part) = col.strip_hit(x, y) {
            if button != BTN_LEFT {
                return;
            }
            match part {
                StripPart::Button => {
                    // ×: closed for good, not just for this session.
                    let mut cfg = ShellConfig::load();
                    cfg.remove_panel(&step);
                    cfg.save().ok();
                    self.exit = true;
                }
                StripPart::Bar => {
                    self.drag = Some(Drag {
                        ci: 0,
                        grab: (x, y),
                        orig: at,
                        moved: false,
                    });
                }
            }
            return;
        }
        let Some(Some(ri)) = col.hit(x, y) else { return };
        let Some(item) = col.item(ri).cloned() else { return };
        if button == BTN_RIGHT {
            if item.app().is_some() {
                self.menu_from_panel(ri, true);
            }
        } else if item.opens_step() {
            self.menu_from_panel(ri, false);
        } else {
            self.activate(item.act);
            self.draw();
        }
    }

    fn click(&mut self, button: u32, x: f64, y: f64) {
        self.hint = None;
        if self.is_panel() {
            self.panel_press(button, x, y);
            return;
        }
        // The strips: tear off (pin or drag), or a panel's title and ×.
        if self.context.is_none() {
            for ci in (0..self.columns.len()).rev() {
                let Some(part) = self.columns[ci].strip_hit(x, y) else {
                    if self.columns[ci].hit(x, y).is_some() {
                        break;
                    }
                    continue;
                };
                if button != BTN_LEFT {
                    return;
                }
                match (self.columns[ci].strip.clone(), part) {
                    (Strip::Pin(_), StripPart::Button) => self.tear_off(ci),
                    (Strip::Pin(_), StripPart::Bar) => {
                        let c = &self.columns[ci];
                        self.drag = Some(Drag {
                            ci,
                            grab: (x, y),
                            orig: (c.x, c.y),
                            moved: false,
                        });
                    }
                    (Strip::Panel(step), StripPart::Button) => {
                        close_panel(&step);
                        self.exit = true;
                    }
                    // The panel's own title: back to the panel.
                    (Strip::Panel(_), StripPart::Bar) => self.exit = true,
                    (Strip::None, _) => {}
                }
                return;
            }
        }
        if let Some((ctx, _)) = &self.context {
            match ctx.hit(x, y) {
                Some(Some(ri)) => {
                    if let Some(it) = ctx.item(ri) {
                        let act = it.act.clone();
                        self.activate(act);
                    }
                }
                Some(None) => {}
                None => {
                    self.context = None;
                    self.draw();
                }
            }
            return;
        }
        for ci in (0..self.columns.len()).rev() {
            let Some(hit) = self.columns[ci].hit(x, y) else {
                continue;
            };
            let Some(ri) = hit else { return };
            self.select(ci, Some(ri), true);
            let item = self.columns[ci].item(ri).cloned();
            if let Some(item) = item {
                if button == BTN_RIGHT {
                    if let Some(a) = item.app() {
                        self.open_context(a.clone(), (x as i32 - 4, y as i32 - 4));
                    }
                } else if !item.opens_step() {
                    self.activate(item.act);
                    return;
                }
            }
            self.draw();
            return;
        }
        // Outside every step.
        self.exit = true;
    }

    fn key(&mut self, sym: Keysym) {
        self.clear_hint();
        if let Some((ctx, _)) = &mut self.context {
            let items = ctx.items();
            match sym {
                Keysym::Escape | Keysym::Left | Keysym::h | Keysym::Menu => self.context = None,
                Keysym::Up | Keysym::k | Keysym::Down | Keysym::j => {
                    ctx.sel = Some(step(
                        &items,
                        ctx.sel,
                        matches!(sym, Keysym::Down | Keysym::j),
                    ));
                }
                Keysym::Return | Keysym::KP_Enter | Keysym::space => {
                    if let Some(act) = ctx.sel.and_then(|s| ctx.item(s)).map(|i| i.act.clone()) {
                        self.activate(act);
                        return;
                    }
                }
                _ => return,
            }
            self.draw();
            return;
        }
        let ci = self.focus.min(self.columns.len() - 1);
        let items = self.columns[ci].items();
        match sym {
            Keysym::Escape => {
                if ci == 0 {
                    self.exit = true;
                    return;
                }
                self.columns.truncate(ci);
                self.focus = ci - 1;
            }
            Keysym::Left | Keysym::h => {
                if ci > 0 {
                    self.columns.truncate(ci);
                    self.focus = ci - 1;
                }
            }
            Keysym::Up | Keysym::k | Keysym::Down | Keysym::j => {
                let next = step(
                    &items,
                    self.columns[ci].sel,
                    matches!(sym, Keysym::Down | Keysym::j),
                );
                self.select(ci, Some(next), false);
            }
            Keysym::Right | Keysym::l | Keysym::Return | Keysym::KP_Enter | Keysym::space => {
                let Some(ri) = self.columns[ci].sel else {
                    if let Some(&first) = items.first() {
                        self.select(ci, Some(first), false);
                    }
                    self.draw();
                    return;
                };
                let Some(item) = self.columns[ci].item(ri).cloned() else {
                    return;
                };
                if item.opens_step() {
                    self.open_sub(ci, ri);
                    if let Some(first) = self
                        .columns
                        .get(ci + 1)
                        .and_then(|c| c.items().first().copied())
                    {
                        self.focus = ci + 1;
                        self.columns[ci + 1].sel = Some(first);
                    }
                } else if !matches!(sym, Keysym::Right | Keysym::l) {
                    self.activate(item.act);
                    return;
                }
            }
            Keysym::Menu | Keysym::m => {
                if let Some(ri) = self.columns[ci].sel
                    && let Some(a) = self.columns[ci].item(ri).and_then(|i| i.app()).cloned()
                {
                    let c = &self.columns[ci];
                    let at = (c.x + c.w - 24, c.y + c.row_top(ri) + ROW / 2);
                    self.open_context(a, at);
                }
            }
            _ => return,
        }
        self.draw();
    }

    // --- drawing -------------------------------------------------------------

    fn draw(&mut self) {
        if !self.configured || !self.positioned {
            return;
        }
        let s = self.scale;
        let (w, h) = (self.size.0 as i32 * s, self.size.1 as i32 * s);
        if w <= 0 || h <= 0 {
            return;
        }
        let Ok((buffer, data)) = self
            .pool
            .create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        let mut cv = Canvas {
            buf: data,
            width: w,
            height: h,
        };
        cv.clear_transparent();
        let pal = self.pal;
        let key = (self.catalog.cfg.appearance.mark.clone(), (MARK * s) as u32);
        if self.mark.as_ref().is_none_or(|(k, _)| *k != key) {
            let img = entropy_shell::render::render_mark(&key.0, key.1, pal.bright).or_else(|| {
                entropy_shell::render::render_mark(
                    entropy_shell::config::OFFICIAL_MARK,
                    key.1,
                    pal.bright,
                )
            });
            self.mark = Some((key, img));
        }
        let mark = self.mark.as_ref().and_then(|(_, m)| m.as_deref());
        for (i, col) in self.columns.iter().enumerate() {
            let focused = i == self.focus && self.context.is_none();
            draw_column(
                &mut cv,
                &mut self.text,
                &mut self.icons,
                &pal,
                col,
                s,
                focused,
                false,
                mark,
            );
        }
        if let (Some(Hint { at: Some((hx, hy)), .. }), None) = (&self.hint, &self.context) {
            // Small, square, red-bordered: beside the pointer, kept on screen.
            let px = HEAD_FONT * s as u32;
            let (bw, bh) = (self.text.width(HINT_TEXT, px) + 12 * s, 20 * s);
            let bx = (hx * s).min(w - bw - s).max(0);
            let by = if hy * s + bh > h { hy * s - 36 * s } else { hy * s };
            cv.boxed(bx, by, bw, bh, s, pal.surface, pal.accent);
            self.text.draw(&mut cv, HINT_TEXT, bx + 6 * s, by, bh, px, pal.text);
        }
        if let Some((ctx, _)) = &self.context {
            draw_column(
                &mut cv,
                &mut self.text,
                &mut self.icons,
                &pal,
                ctx,
                s,
                true,
                true,
                None,
            );
        }
        let surface = self.layer.wl_surface();
        surface.set_buffer_scale(s);
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
        if !self.drawn {
            self.drawn = true;
            trace(&format!("drawn {w}x{h}"));
        }
    }
}

/// Where the main column goes when the dock's corner block opens it: next
/// to that block, clear of both arms of the dock.
fn beside_dock(
    d: &entropy_shell::config::DockConfig,
    (sw, sh): (i32, i32),
    (w, h): (i32, i32),
) -> (i32, i32) {
    use entropy_shell::config::Placement::*;
    let near = (d.margin + d.block) as i32 + 4;
    let (left, right) = (near, sw - near - w);
    let (top, bottom) = (near, sh - near - h);
    let (mid_x, mid_y) = ((sw - w) / 2, (sh - h) / 2);
    match d.placement {
        BottomLeft => (left, bottom),
        BottomRight => (right, bottom),
        TopLeft => (left, top),
        TopRight => (right, top),
        Bottom => (mid_x, bottom),
        Top => (mid_x, top),
        Left => (left, mid_y),
        Right => (right, mid_y),
    }
}

/// The next selectable row in a direction, wrapping.
fn step(items: &[usize], cur: Option<usize>, down: bool) -> usize {
    if items.is_empty() {
        return 0;
    }
    let pos = cur.and_then(|c| items.iter().position(|&i| i == c));
    let n = items.len();
    let next = match (pos, down) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(p), true) => (p + 1) % n,
        (Some(p), false) => (p + n - 1) % n,
    };
    items[next]
}

#[allow(clippy::too_many_arguments)]
fn draw_column(
    cv: &mut Canvas,
    text: &mut Text,
    icons: &mut Icons,
    pal: &Palette,
    col: &Column,
    s: i32,
    focused: bool,
    context: bool,
    mark: Option<&[u8]>,
) {
    let (x, y, w, h) = (col.x * s, col.y * s, col.w * s, col.h() * s);
    cv.boxed(x, y, w, h, BORDER * s, pal.surface, pal.accent);
    let mut top = y + BORDER * s;
    let inner_x = x + BORDER * s;
    let inner_w = w - 2 * BORDER * s;
    if let Strip::Pin(step) | Strip::Panel(step) = &col.strip {
        let sh = STRIP * s;
        let panel = matches!(col.strip, Strip::Panel(_));
        let (bg, fg) = if panel {
            (pal.accent, Rgb(255, 255, 255))
        } else {
            (pal.raised, pal.muted)
        };
        cv.fill(inner_x, top, inner_w, sh, bg);
        if !panel {
            cv.fill(inner_x, top + sh - s, inner_w, s, pal.line);
        }
        let b = 12 * s;
        let (bx, by) = (x + w - BORDER * s - 4 * s - b, top + (sh - b) / 2);
        let title = text.fit(&menu::spec_title(step), HEAD_FONT * s as u32, bx - x - 16 * s);
        text.draw(cv, &title, x + 10 * s, top, sh, HEAD_FONT * s as u32, fg);
        // The button: a pin (a square with a dot) or a close box (×).
        let line = if panel { fg } else { pal.mid };
        cv.fill(bx, by, b, s, line);
        cv.fill(bx, by + b - s, b, s, line);
        cv.fill(bx, by, s, b, line);
        cv.fill(bx + b - s, by, s, b, line);
        if panel {
            text.draw_centered(cv, "×", bx, by - s, b, b, HEAD_FONT * s as u32, fg);
        } else {
            cv.fill(bx + 4 * s, by + 4 * s, b - 8 * s, b - 8 * s, pal.bright);
        }
        top += sh;
    }
    for (i, r) in col.rows.iter().enumerate() {
        let rh = row_height(r) * s;
        match r {
            Row::Sep => cv.fill(inner_x, top + 3 * s, inner_w, s, pal.line),
            Row::Head(t) => {
                let t = text.fit(&t.to_uppercase(), HEAD_FONT * s as u32, inner_w - 16 * s);
                text.draw(cv, &t, x + 10 * s, top, rh, HEAD_FONT * s as u32, pal.muted);
            }
            Row::Status {
                text: t,
                first,
                last,
            } => {
                // Extra room above the first line and below the last.
                let (pad_top, pad_bot) = ((*first as i32) * 8 * s, (*last as i32) * 8 * s);
                let c = if *first { pal.bright } else { pal.text2 };
                text.draw(
                    cv,
                    t,
                    x + 10 * s,
                    top + pad_top,
                    rh - pad_top - pad_bot,
                    FONT * s as u32,
                    c,
                );
                if let (true, Some(img)) = (*first, mark) {
                    let m = MARK * s;
                    let band = rh - pad_top - pad_bot;
                    cv.image(
                        x + w - BORDER * s - 8 * s - m,
                        top + pad_top + (band - m) / 2,
                        m,
                        m,
                        img,
                    );
                }
            }
            Row::Item(it) => {
                let sel = col.sel == Some(i);
                let (bg, fg, tail_c, icon_c) = if sel && context {
                    (
                        Some(pal.accent),
                        Rgb(255, 255, 255),
                        Rgb(255, 255, 255),
                        Rgb(255, 255, 255),
                    )
                } else if sel {
                    (
                        Some(if focused { pal.deep } else { pal.raised }),
                        pal.text,
                        pal.bright,
                        pal.bright,
                    )
                } else if it.muted {
                    (None, pal.text2, pal.muted, pal.mid)
                } else {
                    (None, pal.text, pal.muted, pal.mid)
                };
                if let Some(bg) = bg {
                    cv.fill(inner_x, top, inner_w, rh, bg);
                }
                let icon_x = x + 10 * s;
                match &it.icon {
                    Icon::Glyph(g) => text.draw_centered(
                        cv,
                        &g.to_string(),
                        icon_x,
                        top,
                        16 * s,
                        rh,
                        FONT * s as u32,
                        icon_c,
                    ),
                    Icon::App(name) => {
                        let px = (16 * s) as u32;
                        if let Some(img) = icons.get(name, px) {
                            cv.image(
                                icon_x,
                                top + (rh - px as i32) / 2,
                                px as i32,
                                px as i32,
                                img,
                            );
                        } else {
                            text.draw_centered(
                                cv,
                                "•",
                                icon_x,
                                top,
                                16 * s,
                                rh,
                                FONT * s as u32,
                                icon_c,
                            );
                        }
                    }
                    Icon::None => {}
                }
                let label_x = x + 34 * s;
                let room = w - 34 * s - if it.opens_step() { 28 * s } else { 12 * s };
                let label = text.fit(&it.label, FONT * s as u32, room);
                text.draw(cv, &label, label_x, top, rh, FONT * s as u32, fg);
                if it.opens_step() {
                    text.draw_right(cv, "›", x + w - 10 * s, top, rh, FONT * s as u32, tail_c);
                }
            }
        }
        top += rh;
    }
}

// --- sctk handlers -----------------------------------------------------------

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        factor: i32,
    ) {
        if factor != self.scale {
            self.scale = factor.max(1);
            self.draw();
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.size = (cfg.new_size.0.max(1), cfg.new_size.1.max(1));
        if !self.configured {
            trace(&format!("configured {}x{}", self.size.0, self.size.1));
        }
        self.configured = true;
        if self.is_panel() {
            self.draw();
            return;
        }
        // Keep the main column on screen now that the size is known.
        let (sw, sh) = self.screen();
        if self.from_dock
            && let Some(c) = self.columns.first_mut()
        {
            (c.x, c.y) = beside_dock(&self.catalog.cfg.dock, (sw, sh), (c.w, c.h()));
        }
        if let Some(c) = self.columns.first_mut() {
            if let Some((x, y)) = self.want {
                (c.x, c.y) = (x, y);
            }
            c.x = c.x.min(sw - MARGIN - c.w).max(MARGIN);
            c.y = c.y.min(sh - MARGIN - c.h()).max(MARGIN);
        }
        // From a panel: open the row it was clicked on, once the real size
        // is known (a first configure can be small).
        if sw > 200
            && let Some((ri, context)) = self.pending.take()
            && self.columns[0].item(ri).is_some()
        {
            if context {
                let c = &self.columns[0];
                let at = (c.x + c.w - 24, c.y + c.row_top(ri) + ROW / 2);
                if let Some(a) = c.item(ri).and_then(|i| i.app()).cloned() {
                    self.open_context(a, at);
                }
            } else {
                self.select(0, Some(ri), true);
            }
        }
        self.draw();
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Keyboard && self.keyboard.is_none() {
            self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        cap: Capability,
    ) {
        if cap == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.release();
        }
        if cap == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for e in events {
            if &e.surface != self.layer.wl_surface() {
                continue;
            }
            let (x, y) = e.position;
            match e.kind {
                PointerEventKind::Enter { .. } => {
                    if !self.positioned {
                        // Open where the pointer is (the Super+right-click bind).
                        let (sw, sh) = self.screen();
                        if let Some(c) = self.columns.first_mut() {
                            c.x = (x as i32).min(sw - MARGIN - c.w).max(MARGIN);
                            c.y = (y as i32).min(sh - MARGIN - c.h()).max(MARGIN);
                        }
                        self.positioned = true;
                        self.draw();
                    } else {
                        self.motion(x, y);
                    }
                }
                PointerEventKind::Motion { .. } => self.motion(x, y),
                PointerEventKind::Press { button, .. }
                    if button == BTN_LEFT || button == BTN_RIGHT =>
                {
                    self.click(button, x, y)
                }
                PointerEventKind::Release { button, .. } if button == BTN_LEFT => self.release(),
                PointerEventKind::Leave { .. }
                    if self.is_panel()
                        && self.drag.is_none()
                        && self.columns[0].sel.take().is_some() =>
                {
                    self.draw()
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event.keysym);
    }
    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if matches!(
            event.keysym,
            Keysym::Up | Keysym::Down | Keysym::j | Keysym::k
        ) {
            self.key(event.keysym);
        }
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}
