//! entropy-keyboard: the Entropy_OS on-screen keyboard.
//!
//! A wlr-layer-shell panel that never takes keyboard focus, so whatever
//! window you were typing into keeps it. Key taps are sent through
//! zwp_virtual_keyboard_v1 with an xkb keymap built from the system layout
//! (XKB_DEFAULT_* environment, or the built-in defaults).
//!
//! Control a running instance:
//!   entropy-keyboard --toggle   show/hide (starts it if not running)
//!   entropy-keyboard --show     show (starts it if not running)
//! or send SIGUSR1 (toggle) / SIGUSR2 (show).
//!
//! On the desktop it's started with --desktop: whether hiding it leaves a
//! button in the corner then follows `[keyboard] button` in
//! ~/.config/entropy/shell.toml (off by default). `--sync` applies that
//! setting: it tells a running keyboard to re-read it (SIGHUP), or starts the
//! hidden button if the setting is on. The login screen starts it plainly,
//! so its button is always there.

mod layout;
mod render;

#[path = "../../../theme/generated/rust/palette.rs"]
mod palette;

use std::{
    collections::HashMap,
    io::Write,
    os::fd::AsFd,
    path::PathBuf,
    time::Instant,
};

use anyhow::{Context, bail};
use layout::{Action, KeyDef, Mod, Style};
use palette::{ansi, bg, fg, red};
use render::{Canvas, Rgb, Text};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop,
            signals::{Signal, Signals},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler},
        touch::TouchHandler,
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
    Connection, Proxy, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface, wl_touch},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use xkbcommon::xkb;

const NAMESPACE: &str = "entropy-keyboard";
/// Logical size of the button the keyboard collapses to.
const TAB: (u32, u32) = (40, 28);
/// Pointer events use this id in the press table; touch uses its own ids (≥ 0).
const POINTER_ID: i32 = -1;

struct Options {
    height: u32,
    hidden: bool,
    tab: bool,
    /// Take `tab` from shell.toml, re-read on every hide and on SIGHUP.
    desktop: bool,
    layer: Layer,
}

fn usage() -> ! {
    eprintln!(
        "usage: entropy-keyboard [--toggle | --show | --sync] [--shown] [--no-tab] [--desktop]\n\
         \x20                       [--height PX] [--layer top|overlay]\n\
         Starts collapsed to a small button in the bottom-right corner; tap it\n\
         to open the keyboard. --shown starts open; --no-tab hides the button;\n\
         --desktop takes the button setting from shell.toml ([keyboard] button);\n\
         --sync applies that setting to a running keyboard, or starts the button."
    );
    std::process::exit(2)
}

fn main() -> anyhow::Result<()> {
    let mut opts = Options { height: 312, hidden: true, tab: true, desktop: false, layer: Layer::Overlay };
    let mut control = None;
    let mut sync = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--toggle" => control = Some(rustix::process::Signal::USR1),
            "--show" => control = Some(rustix::process::Signal::USR2),
            "--shown" => opts.hidden = false,
            "--hidden" => opts.hidden = true, // the default; kept for old callers
            "--no-tab" => opts.tab = false,
            "--desktop" => opts.desktop = true,
            "--sync" => {
                sync = true;
                opts.desktop = true;
            }
            "--height" => {
                opts.height = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage())
            }
            "--layer" => {
                opts.layer = match args.next().as_deref() {
                    Some("top") => Layer::Top,
                    Some("overlay") => Layer::Overlay,
                    _ => usage(),
                }
            }
            "-h" | "--help" => usage(),
            _ => usage(),
        }
    }

    if opts.desktop {
        opts.tab = desktop_button();
    }
    let pidfile = pidfile();
    if sync {
        if let Some(pid) = running_instance(&pidfile) {
            rustix::process::kill_process(pid, rustix::process::Signal::HUP).context("signalling running keyboard")?;
            return Ok(());
        }
        if !opts.tab {
            return Ok(()); // nothing running and no button wanted
        }
        // Otherwise start, hidden, as the button.
    }
    if let Some(pid) = running_instance(&pidfile) {
        // Already running: --toggle/--show signal it; a bare start just shows it.
        let sig = control.unwrap_or(rustix::process::Signal::USR2);
        rustix::process::kill_process(pid, sig).context("signalling running keyboard")?;
        return Ok(());
    }
    // Not running: --toggle and --show both mean "start, visible".
    if control.is_some() {
        opts.hidden = false;
    }

    std::fs::write(&pidfile, std::process::id().to_string()).ok();
    let result = run(opts);
    std::fs::remove_file(&pidfile).ok();
    result
}

/// A small keyboard, drawn in whole pixels so it stays crisp: an outline
/// 24x14 (logical) with two rows of five keys and a space bar.
fn draw_keyboard_icon(cv: &mut Canvas, w: i32, h: i32, s: i32, c: Rgb) {
    let (iw, ih) = (24 * s, 14 * s);
    let (x0, y0) = ((w - iw) / 2, (h - ih) / 2);
    // Outline.
    cv.fill(x0, y0, iw, s, c);
    cv.fill(x0, y0 + ih - s, iw, s, c);
    cv.fill(x0, y0, s, ih, c);
    cv.fill(x0 + iw - s, y0, s, ih, c);
    // Keys: 2x2, 2 px apart, 2 px in from the outline.
    for row in 0..2 {
        for col in 0..5 {
            cv.fill(x0 + (3 + col * 4) * s, y0 + (3 + row * 3) * s, 2 * s, 2 * s, c);
        }
    }
    // Space bar.
    cv.fill(x0 + 8 * s, y0 + 9 * s, 8 * s, 2 * s, c);
}

/// `[keyboard] button` from ~/.config/entropy/shell.toml (default off). A
/// small line scan, so the keyboard needs no TOML parser; Settings writes
/// the file in this plain form.
fn desktop_button() -> bool {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let Some(text) = dir.and_then(|d| std::fs::read_to_string(d.join("entropy/shell.toml")).ok()) else {
        return false;
    };
    button_setting(&text)
}

fn button_setting(text: &str) -> bool {
    let mut in_keyboard = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_keyboard = line == "[keyboard]";
        } else if in_keyboard
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "button"
        {
            return v.trim() == "true";
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::button_setting;

    #[test]
    fn reads_the_button_setting() {
        assert!(!button_setting(""));
        assert!(button_setting("[menu]\nstatus = true\n\n[keyboard]\nbutton = true # on\n"));
        assert!(!button_setting("[keyboard]\nbutton = false\n"));
        // Only the [keyboard] table counts.
        assert!(!button_setting("[other]\nbutton = true\n[keyboard]\n"));
    }
}

fn pidfile() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into());
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let display = display.replace('/', "_");
    PathBuf::from(dir).join(format!("{NAMESPACE}-{display}.pid"))
}

fn running_instance(pidfile: &PathBuf) -> Option<rustix::process::Pid> {
    let raw: i32 = std::fs::read_to_string(pidfile).ok()?.trim().parse().ok()?;
    let comm = std::fs::read_to_string(format!("/proc/{raw}/comm")).ok()?;
    // comm is truncated to 15 bytes ("entropy-keyboar"); the Nix wrapper adds a leading dot.
    if !comm.trim_start_matches('.').starts_with("entropy-keyboa") || raw == std::process::id() as i32 {
        return None;
    }
    rustix::process::Pid::from_raw(raw)
}

fn load_font() -> anyhow::Result<Vec<u8>> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("ENTROPY_KEYBOARD_FONT") {
        candidates.push(p.into());
    }
    if let Some(p) = option_env!("ENTROPY_KEYBOARD_FONT") {
        candidates.push(p.into());
    }
    candidates.extend(
        [
            "/run/current-system/sw/share/fonts/truetype/TerminusTTF.ttf",
            "/usr/share/fonts/TTF/TerminusTTF.ttf",
            "/usr/share/fonts/truetype/terminus/TerminusTTF.ttf",
        ]
        .map(PathBuf::from),
    );
    for p in &candidates {
        if let Ok(b) = std::fs::read(p) {
            return Ok(b);
        }
    }
    bail!("Terminus TTF not found; set ENTROPY_KEYBOARD_FONT (tried {candidates:?})")
}

fn run(opts: Options) -> anyhow::Result<()> {
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;
    let vk_manager = globals
        .bind::<ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, VkData)
        .ok();
    if vk_manager.is_none() {
        eprintln!(
            "entropy-keyboard: the compositor has no zwp_virtual_keyboard_manager_v1; keys will not be sent"
        );
    }

    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    // Empty names: libxkbcommon fills them from XKB_DEFAULT_* or its defaults.
    let keymap = xkb::Keymap::new_from_names(&ctx, "", "", "", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .context("compiling the xkb keymap")?;

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        pool: SlotPool::new(1280 * 312 * 4, &shm)?,
        shm,
        layer: None,
        size: (0, 0),
        scale: 1,
        configured: false,
        shown: !opts.hidden,
        opts,
        vk_manager,
        vk: None,
        xkb_state: xkb::State::new(&keymap),
        label_state: xkb::State::new(&keymap),
        keymap,
        keymap_text: String::new(),
        seat_keyboard: None,
        rows: layout::rows(),
        rects: Vec::new(),
        presses: HashMap::new(),
        sticky: HashMap::new(),
        text: Text::new(&load_font()?)?,
        pointer: None,
        touch: None,
        qh: qh.clone(),
        start: Instant::now(),
        exit: false,
        waiting_for_output: false,
    };

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    let signals = Signals::new(&[Signal::SIGUSR1, Signal::SIGUSR2, Signal::SIGHUP, Signal::SIGTERM, Signal::SIGINT])?;
    event_loop
        .handle()
        .insert_source(signals, |ev, _, app| match ev.signal() {
            Signal::SIGUSR1 => app.set_shown(!app.shown),
            Signal::SIGUSR2 => app.set_shown(true),
            Signal::SIGHUP => app.reload_button(),
            _ => app.exit = true,
        })
        .map_err(|e| anyhow::anyhow!("signal source: {e}"))?;

    // Learn the seats, then create the virtual keyboard on the first one.
    event_loop.dispatch(std::time::Duration::from_millis(100), &mut app)?;
    conn.roundtrip()?;
    event_loop.dispatch(std::time::Duration::ZERO, &mut app)?;
    // The seat's keymap (requested when its keyboard capability arrived above)
    // usually lands in this roundtrip; if not, we switch when it does.
    conn.roundtrip()?;
    event_loop.dispatch(std::time::Duration::from_millis(50), &mut app)?;
    app.setup_virtual_keyboard()?;
    app.create_surface();

    while !app.exit {
        event_loop.dispatch(None, &mut app)?;
    }
    app.release_all();
    conn.flush().ok();
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sticky {
    Latched,
    Locked,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    row: usize,
    col: usize,
    /// The evdev code sent on press, released on lift. `None` for modifiers and Hide.
    code: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct KeyRect {
    row: usize,
    col: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,

    layer: Option<LayerSurface>,
    /// Logical size from the last configure.
    size: (u32, u32),
    scale: i32,
    configured: bool,
    shown: bool,
    opts: Options,

    vk_manager: Option<ZwpVirtualKeyboardManagerV1>,
    vk: Option<ZwpVirtualKeyboardV1>,
    keymap: xkb::Keymap,
    /// `keymap` as last uploaded to the compositor.
    keymap_text: String,
    seat_keyboard: Option<wl_keyboard::WlKeyboard>,
    /// Mirrors what the compositor sees, to compute the modifier masks we send.
    xkb_state: xkb::State,
    /// Shift and Caps only, for the labels (so Ctrl doesn't turn them into control codes).
    label_state: xkb::State,

    rows: Vec<Vec<KeyDef>>,
    rects: Vec<KeyRect>,
    presses: HashMap<i32, Press>,
    sticky: HashMap<Mod, Sticky>,
    text: Text,

    pointer: Option<wl_pointer::WlPointer>,
    touch: Option<wl_touch::WlTouch>,
    qh: QueueHandle<App>,
    start: Instant,
    exit: bool,
    /// The compositor closed our surface for lack of an output; make a new
    /// one when an output appears.
    waiting_for_output: bool,
}

impl App {
    fn setup_virtual_keyboard(&mut self) -> anyhow::Result<()> {
        let Some(manager) = &self.vk_manager else { return Ok(()) };
        let Some(seat) = self.seat_state.seats().next() else {
            eprintln!("entropy-keyboard: no wl_seat; keys will not be sent");
            return Ok(());
        };
        self.vk = Some(manager.create_virtual_keyboard(&seat, &self.qh, VkData));
        self.upload_keymap()
    }

    /// Listens for the seat's own keymap, so the keyboard types (and labels
    /// its keys) in whatever layout the user configured in the compositor.
    /// Some compositors (Smithay-based ones such as Pinnacle) interpret
    /// virtual-keyboard keys with the seat keymap anyway, so matching it is
    /// also what makes the keys come out right there.
    /// Called when the seat gains a keyboard (it may not have one until our
    /// virtual keyboard exists; asking earlier is a protocol error).
    fn watch_seat_keymap(&mut self, seat: &wl_seat::WlSeat) {
        if self.seat_keyboard.is_none() {
            self.seat_keyboard = Some(seat.get_keyboard(&self.qh, SeatKeymap));
        }
    }

    fn upload_keymap(&mut self) -> anyhow::Result<()> {
        let Some(vk) = &self.vk else { return Ok(()) };
        let text = self.keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        let mut bytes = text.clone().into_bytes();
        bytes.push(0);
        let fd = rustix::fs::memfd_create("entropy-keyboard-keymap", rustix::fs::MemfdFlags::CLOEXEC)?;
        let mut file = std::fs::File::from(fd);
        file.write_all(&bytes)?;
        vk.keymap(xkb::KEYMAP_FORMAT_TEXT_V1, file.as_fd(), bytes.len() as u32);
        self.keymap_text = text;
        Ok(())
    }

    /// A keymap arrived on the seat's wl_keyboard. Adopt it unless it is the
    /// one we uploaded ourselves (compositors echo that to every client).
    fn seat_keymap_changed(&mut self, text: &str) {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let Some(keymap) = xkb::Keymap::new_from_string(
            &ctx,
            text.trim_end_matches('\0').to_string(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        ) else {
            return;
        };
        let normalized = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        if normalized == self.keymap_text {
            return;
        }
        self.release_all();
        self.xkb_state = xkb::State::new(&keymap);
        self.label_state = xkb::State::new(&keymap);
        self.keymap = keymap;
        if let Err(e) = self.upload_keymap() {
            eprintln!("entropy-keyboard: uploading keymap: {e}");
        }
        self.draw();
    }

    fn time(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    fn send_key(&mut self, code: u32, down: bool) {
        let dir = if down { xkb::KeyDirection::Down } else { xkb::KeyDirection::Up };
        self.xkb_state.update_key(xkb::Keycode::new(code + 8), dir);
        let t = self.time();
        if let Some(vk) = &self.vk {
            vk.key(t, code, down as u32);
            vk.modifiers(
                self.xkb_state.serialize_mods(xkb::STATE_MODS_DEPRESSED),
                self.xkb_state.serialize_mods(xkb::STATE_MODS_LATCHED),
                self.xkb_state.serialize_mods(xkb::STATE_MODS_LOCKED),
                self.xkb_state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE),
            );
        }
        self.update_labels();
    }

    fn update_labels(&mut self) {
        let shift = 1u32 << self.keymap.mod_get_index(xkb::MOD_NAME_SHIFT);
        let caps = 1u32 << self.keymap.mod_get_index(xkb::MOD_NAME_CAPS);
        let dep = self.xkb_state.serialize_mods(xkb::STATE_MODS_DEPRESSED) & shift;
        let lock = self.xkb_state.serialize_mods(xkb::STATE_MODS_LOCKED) & (caps | shift);
        let layout = self.xkb_state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE);
        self.label_state.update_mask(dep, 0, lock, 0, 0, layout);
    }

    fn caps_on(&self) -> bool {
        self.xkb_state.mod_name_is_active(xkb::MOD_NAME_CAPS, xkb::STATE_MODS_LOCKED)
    }

    fn fn_active(&self) -> bool {
        self.sticky.contains_key(&Mod::Fn)
    }

    fn mod_code(m: Mod) -> Option<u32> {
        match m {
            Mod::Shift => Some(layout::KEY_LEFTSHIFT),
            Mod::Ctrl => Some(layout::KEY_LEFTCTRL),
            Mod::Alt => Some(layout::KEY_LEFTALT),
            Mod::Fn => None,
        }
    }

    /// Off → latched (next key) → locked → off.
    fn cycle_mod(&mut self, m: Mod) {
        match self.sticky.get(&m).copied() {
            None => {
                self.sticky.insert(m, Sticky::Latched);
                if let Some(c) = Self::mod_code(m) {
                    self.send_key(c, true);
                }
            }
            Some(Sticky::Latched) => {
                self.sticky.insert(m, Sticky::Locked);
            }
            Some(Sticky::Locked) => {
                self.sticky.remove(&m);
                if let Some(c) = Self::mod_code(m) {
                    self.send_key(c, false);
                }
            }
        }
    }

    fn release_latched(&mut self) {
        let latched: Vec<Mod> = self
            .sticky
            .iter()
            .filter(|(_, s)| **s == Sticky::Latched)
            .map(|(m, _)| *m)
            .collect();
        for m in latched {
            self.sticky.remove(&m);
            if let Some(c) = Self::mod_code(m) {
                self.send_key(c, false);
            }
        }
    }

    /// Lifts every key and modifier we hold, so nothing stays stuck on exit or hide.
    fn release_all(&mut self) {
        let held: Vec<u32> = self.presses.values().filter_map(|p| p.code).collect();
        self.presses.clear();
        for c in held {
            self.send_key(c, false);
        }
        let mods: Vec<Mod> = self.sticky.keys().copied().collect();
        self.sticky.clear();
        for m in mods {
            if let Some(c) = Self::mod_code(m) {
                self.send_key(c, false);
            }
        }
    }

    fn hit(&self, pos: (f64, f64)) -> Option<KeyRect> {
        let (x, y) = ((pos.0 * self.scale as f64) as i32, (pos.1 * self.scale as f64) as i32);
        self.rects
            .iter()
            .find(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
            .copied()
    }

    fn press(&mut self, id: i32, pos: (f64, f64)) {
        if !self.shown {
            self.set_shown(true);
            return;
        }
        let Some(r) = self.hit(pos) else { return };
        let key = self.rows[r.row][r.col];
        let code = match key.action {
            Action::Key { code, fn_code } => {
                let c = if self.fn_active() { fn_code.unwrap_or(code) } else { code };
                self.send_key(c, true);
                Some(c)
            }
            Action::Mod(m) => {
                self.cycle_mod(m);
                None
            }
            Action::Hide => None,
        };
        self.presses.insert(id, Press { row: r.row, col: r.col, code });
        self.draw();
    }

    fn release(&mut self, id: i32) {
        let Some(p) = self.presses.remove(&id) else { return };
        let key = self.rows[p.row][p.col];
        if let Some(c) = p.code {
            self.send_key(c, false);
            self.release_latched();
        }
        if key.action == Action::Hide {
            self.set_shown(false);
            return;
        }
        self.draw();
    }

    fn set_shown(&mut self, shown: bool) {
        if shown == self.shown && self.layer.is_some() {
            return;
        }
        if !shown {
            self.release_all();
            if self.opts.desktop {
                self.opts.tab = desktop_button();
            }
        }
        self.shown = shown;
        self.create_surface();
    }

    /// SIGHUP: the button setting may have changed (Settings saved).
    fn reload_button(&mut self) {
        if !self.opts.desktop {
            return;
        }
        let tab = desktop_button();
        if tab != self.opts.tab {
            self.opts.tab = tab;
            if !self.shown {
                self.create_surface();
            }
        }
    }

    /// (Re)creates the layer surface for the current mode: full panel, the
    /// small tab, or nothing (hidden with --no-tab).
    fn create_surface(&mut self) {
        self.layer = None; // dropping destroys the old surface
        self.configured = false;
        self.rects.clear();
        if !self.shown && !self.opts.tab {
            return;
        }
        let qh = self.qh.clone();
        let surface = self.compositor.create_surface(&qh);
        let layer = self.layer_shell.create_layer_surface(
            &qh,
            surface,
            self.opts.layer,
            Some(NAMESPACE),
            None,
        );
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        if self.shown {
            layer.set_anchor(Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
            layer.set_size(0, self.opts.height);
            layer.set_exclusive_zone(self.opts.height as i32);
        } else {
            layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
            layer.set_size(TAB.0, TAB.1);
            layer.set_margin(0, 6, 6, 0);
            layer.set_exclusive_zone(0);
        }
        layer.wl_surface().set_buffer_scale(self.scale);
        layer.commit();
        self.layer = Some(layer);
    }

    fn label_for(&self, key: &KeyDef) -> String {
        if let Action::Key { code, fn_code: Some(f) } = key.action {
            if self.fn_active() {
                return layout::fn_label(f).unwrap_or("?").to_string();
            }
            let _ = code;
        }
        if let Some(l) = key.label {
            return l.to_string();
        }
        if let Action::Key { code, .. } = key.action {
            let s = self.label_state.key_get_utf8(xkb::Keycode::new(code + 8));
            if !s.is_empty() && !s.chars().any(char::is_control) {
                return s;
            }
        }
        "?".into()
    }

    /// Key rectangles in buffer pixels for a panel of `w`×`h`.
    fn layout_rects(&self, w: i32, h: i32) -> Vec<KeyRect> {
        let s = self.scale;
        let (pad, gap, top) = (12 * s, 6 * s, 2 * s);
        let nrows = self.rows.len() as i32;
        let key_h = (h - top - 2 * pad - (nrows - 1) * gap) / nrows;
        let mut rects = Vec::new();
        for (ri, row) in self.rows.iter().enumerate() {
            let avail = (w - 2 * pad - (row.len() as i32 - 1) * gap) as f32;
            let y = top + pad + ri as i32 * (key_h + gap);
            let mut units = 0.0f32;
            for (ci, k) in row.iter().enumerate() {
                let x0 = (units / 15.0 * avail).round() as i32;
                units += k.width;
                let x1 = (units / 15.0 * avail).round() as i32;
                rects.push(KeyRect { row: ri, col: ci, x: pad + x0 + ci as i32 * gap, y, w: x1 - x0, h: key_h });
            }
        }
        rects
    }

    /// Fill, border, label color and label text for one key in its current state.
    fn key_look(&self, r: &KeyRect) -> (Rgb, Rgb, Rgb, String) {
        let key = self.rows[r.row][r.col];
        let pressed = self.presses.values().any(|p| p.row == r.row && p.col == r.col);
        let sticky = match key.action {
            Action::Mod(m) => self.sticky.get(&m).copied(),
            Action::Key { code: layout::KEY_CAPSLOCK, .. } if self.caps_on() => Some(Sticky::Locked),
            _ => None,
        };
        let (fill, border, label) = if pressed {
            (red::DEEP, red::PRIMARY, red::BRIGHT)
        } else if sticky == Some(Sticky::Locked) {
            (red::MID, red::BRIGHT, fg::PRIMARY)
        } else if sticky == Some(Sticky::Latched) {
            (red::DEEP, red::PRIMARY, fg::PRIMARY)
        } else {
            match key.style {
                Style::Char => (bg::RAISED, bg::LINE, fg::PRIMARY),
                Style::Mod => (ansi::BLACK, bg::LINE, fg::SECONDARY),
                Style::Enter => (red::MID, red::BRIGHT, fg::PRIMARY),
            }
        };
        (fill.into(), border.into(), label.into(), self.label_for(&key))
    }

    fn draw(&mut self) {
        if self.layer.is_none() || !self.configured {
            return;
        }
        let s = self.scale;
        let (w, h) = (self.size.0 as i32 * s, self.size.1 as i32 * s);
        if w <= 0 || h <= 0 {
            return;
        }
        let font_px = 16 * s as u32;

        // Work out everything first; the buffer borrows the pool mutably.
        let (rects, looks) = if self.shown {
            let rects = self.layout_rects(w, h);
            let looks: Vec<_> = rects.iter().map(|r| self.key_look(r)).collect();
            (rects, looks)
        } else {
            // The tab is one big target.
            (vec![KeyRect { row: 0, col: 0, x: 0, y: 0, w, h }], Vec::new())
        };

        let Ok((buffer, data)) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888) else {
            return;
        };
        let mut cv = Canvas { buf: data, width: w, height: h };
        if !self.shown {
            cv.boxed(0, 0, w, h, s, Rgb::from(bg::RAISED), Rgb::from(red::PRIMARY));
            draw_keyboard_icon(&mut cv, w, h, s, Rgb::from(fg::PRIMARY));
        } else {
            cv.clear(Rgb::from(bg::SURFACE));
            cv.fill(0, 0, w, 2 * s, Rgb::from(red::PRIMARY));
            for (r, (fill, border, label, text)) in rects.iter().zip(&looks) {
                cv.boxed(r.x, r.y, r.w, r.h, s, *fill, *border);
                self.text.draw_centered(&mut cv, text, r.x, r.y, r.w, r.h, font_px, *label);
            }
        }
        self.rects = rects;

        let surface = self.layer.as_ref().unwrap().wl_surface();
        surface.set_buffer_scale(s);
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }
}

// --- virtual keyboard protocol objects (no events) ------------------------

struct VkData;

impl Dispatch2<ZwpVirtualKeyboardManagerV1, App> for VkData {
    fn event(&self, _: &mut App, _: &ZwpVirtualKeyboardManagerV1, _: <ZwpVirtualKeyboardManagerV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

impl Dispatch2<ZwpVirtualKeyboardV1, App> for VkData {
    fn event(&self, _: &mut App, _: &ZwpVirtualKeyboardV1, _: <ZwpVirtualKeyboardV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<App>) {}
}

struct SeatKeymap;

impl Dispatch2<wl_keyboard::WlKeyboard, App> for SeatKeymap {
    fn event(&self, app: &mut App, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &Connection, _: &QueueHandle<App>) {
        if let wl_keyboard::Event::Keymap { format, fd, size } = event {
            if format != wayland_client::WEnum::Value(wl_keyboard::KeymapFormat::XkbV1) {
                return;
            }
            use std::os::unix::fs::FileExt;
            let file = std::fs::File::from(fd);
            let mut buf = vec![0u8; size as usize];
            if file.read_exact_at(&mut buf, 0).is_ok() {
                let text = String::from_utf8_lossy(&buf).into_owned();
                app.seat_keymap_changed(&text);
            }
        }
    }
}

// --- sctk handlers ---------------------------------------------------------

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, factor: i32) {
        if factor != self.scale {
            self.scale = factor.max(1);
            self.draw();
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        if self.waiting_for_output {
            self.waiting_for_output = false;
            self.create_surface();
        }
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // The output went away, or there never was one. Recreating at once
        // would loop if there is none left, so try again now only if some
        // output remains, and otherwise when the next one appears.
        self.layer = None;
        self.configured = false;
        self.rects.clear();
        if self.output_state.outputs().next().is_some() && !self.waiting_for_output {
            self.waiting_for_output = true; // one retry; a second close waits
            self.create_surface();
        } else {
            self.waiting_for_output = true;
        }
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        if self.layer.as_ref() != Some(layer) {
            return;
        }
        let (dw, dh) = if self.shown { (1280, self.opts.height) } else { TAB };
        self.size = (
            if cfg.new_size.0 == 0 { dw } else { cfg.new_size.0 },
            if cfg.new_size.1 == 0 { dh } else { cfg.new_size.1 },
        );
        self.configured = true;
        self.waiting_for_output = false;
        self.draw();
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Keyboard {
            self.watch_seat_keymap(&seat);
        }
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
        if cap == Capability::Touch && self.touch.is_none() {
            self.touch = self.seat_state.get_touch(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
        if cap == Capability::Keyboard {
            if let Some(k) = self.seat_keyboard.take() {
                k.release();
            }
        }
        if cap == Capability::Touch {
            if let Some(t) = self.touch.take() {
                t.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            if self.layer.as_ref().map(|l| l.wl_surface()) != Some(&e.surface) {
                continue;
            }
            match e.kind {
                PointerEventKind::Press { button: BTN_LEFT, .. } => self.press(POINTER_ID, e.position),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.release(POINTER_ID),
                PointerEventKind::Leave { .. } => self.release(POINTER_ID),
                _ => {}
            }
        }
    }
}

impl TouchHandler for App {
    fn down(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, surface: wl_surface::WlSurface, id: i32, pos: (f64, f64)) {
        if self.layer.as_ref().map(|l| l.wl_surface()) == Some(&surface) {
            self.press(id, pos);
        }
    }
    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: u32, id: i32) {
        self.release(id);
    }
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: u32, _: i32, _: (f64, f64)) {}
    fn shape(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64, _: f64) {}
    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch, _: i32, _: f64) {}
    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        let ids: Vec<i32> = self.presses.keys().copied().filter(|i| *i != POINTER_ID).collect();
        for id in ids {
            self.release(id);
        }
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(App);
