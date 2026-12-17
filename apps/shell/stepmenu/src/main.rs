//! entropy-stepmenu: the Entropy_OS step menu.
//!
//! A NeXTSTEP-style cascade of steps on a full-screen, see-through overlay
//! (so a click anywhere else closes it). Steps open on hover or click;
//! right-click an app for Favorites / Dock / main-menu actions. Keys: arrows
//! or hjkl, Enter, Esc, and the Menu key (or `m`) for the right-click menu.
//!
//!   entropy-stepmenu              open at the top-left (or close if open)
//!   entropy-stepmenu --at-pointer open where the pointer is
//!   entropy-stepmenu --from-dock  open beside the dock's corner block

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
const ROW: i32 = 26;
const BORDER: i32 = 2;
const HEAD: i32 = 24;
const SEP: i32 = 7;
const FONT: u32 = 16;
const HEAD_FONT: u32 = 14;
const MARGIN: i32 = 8;
/// The mark beside the first status line.
const MARK: i32 = 20;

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
}

impl Column {
    fn h(&self) -> i32 {
        2 * BORDER + self.rows.iter().map(row_height).sum::<i32>()
    }

    /// Top of row `i`, relative to the column.
    fn row_top(&self, i: usize) -> i32 {
        BORDER + self.rows[..i].iter().map(row_height).sum::<i32>()
    }

    fn hit(&self, x: f64, y: f64) -> Option<Option<usize>> {
        let (x, y) = (x as i32, y as i32);
        if x < self.x || x >= self.x + self.w || y < self.y || y >= self.y + self.h() {
            return None;
        }
        let mut top = self.y + BORDER;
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

fn main() -> anyhow::Result<()> {
    let mut at_pointer = false;
    let mut from_dock = false;
    let mut at: Option<(i32, i32)> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--at-pointer" => at_pointer = true,
            "--from-dock" => from_dock = true,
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
                at = Some((
                    x.trim().parse().context("--at X")?,
                    y.trim().parse().context("--at Y")?,
                ));
            }
            "-h" | "--help" => {
                eprintln!(
                    "usage: entropy-stepmenu [--at-pointer | --at X,Y | --from-dock | --launch APP]\nOpens the step menu, or closes it if it is open.\n--at X,Y opens it there (output coordinates).\n--launch APP opens APP.desktop as the menu would."
                );
                return Ok(());
            }
            _ => anyhow::bail!("unknown option {a}"),
        }
    }
    let pidfile = pidfile();
    if let Some(pid) = running_instance(&pidfile) {
        // Second press of the menu key closes it.
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
        return Ok(());
    }
    std::fs::write(&pidfile, std::process::id().to_string()).ok();
    let r = run(at_pointer && at.is_none(), from_dock, at);
    std::fs::remove_file(&pidfile).ok();
    r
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

fn run(at_pointer: bool, from_dock: bool, at: Option<(i32, i32)>) -> anyhow::Result<()> {
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;

    let surface = compositor.create_surface(&qh);
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some(NAMESPACE), None);
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();

    let catalog = Catalog::load();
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
        positioned: !at_pointer,
        want: at,
        from_dock,
        pointer_pos: None,
        pointer: None,
        keyboard: None,
        exit: false,
        catalog,
    };
    let main_rows = app.catalog.main(true);
    let w = app.width_for(&main_rows, 210);
    let (x, y) = at.unwrap_or((MARGIN, MARGIN));
    app.columns.push(Column {
        rows: main_rows,
        sel: None,
        x,
        y,
        w,
        from: None,
    });

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    if at_pointer {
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

    fn screen(&self) -> (i32, i32) {
        (self.size.0 as i32, self.size.1 as i32)
    }

    /// Places a new column beside `parent`'s row `row`, keeping it on screen.
    fn place(&mut self, rows: Vec<Row>, parent: usize, row: usize) -> Column {
        let p = &self.columns[parent];
        let (px, pw, row_y) = (p.x, p.w, p.y + p.row_top(row));
        let lead = rows
            .iter()
            .take_while(|r| matches!(r, Row::Head(_)))
            .map(row_height)
            .sum::<i32>();
        let w = self.width_for(&rows, 180);
        let mut col = Column {
            rows,
            sel: None,
            x: px + pw - BORDER,
            y: row_y - BORDER - lead,
            w,
            from: Some(row),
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
        let col = self.place(rows, ci, ri);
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
        self.exit = true;
    }

    // --- input ---------------------------------------------------------------

    fn motion(&mut self, x: f64, y: f64) {
        self.pointer_pos = Some((x, y));
        if let Some((ctx, _)) = &mut self.context {
            if let Some(hit) = ctx.hit(x, y) {
                ctx.sel = hit;
                self.draw();
            }
            return;
        }
        for ci in (0..self.columns.len()).rev() {
            if let Some(hit) = self.columns[ci].hit(x, y) {
                if hit.is_some() && (self.columns[ci].sel != hit || self.focus != ci) {
                    self.select(ci, hit, true);
                    self.draw();
                }
                return;
            }
        }
    }

    fn click(&mut self, button: u32, x: f64, y: f64) {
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
        self.configured = true;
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
