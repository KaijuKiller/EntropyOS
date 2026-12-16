//! entropy-desktop: the Entropy_OS desktop background.
//!
//! One background-layer surface per output: the wallpaper (`[desktop]` in
//! shell.toml: an image and how it fits) over the theme's void colour. Windows sit above it, so a click lands here only on empty
//! desktop: a right-click there opens the step menu at the pointer
//! (`[menu] right_click` in shell.toml, on by default).
//!
//! Follows changes: the palette, shell.toml and the image file are re-read
//! when they change.
//!
//! Live wallpapers (see `live`) move when `[desktop] motion` is on. Frames
//! are paced by the compositor's frame callbacks, which stop when the
//! desktop isn't being drawn, and capped at the motion's frame rate. The
//! motion holds still on battery and while the screen is locked.

mod live;
mod wallpaper;

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::Context as _;
use entropy_shell::{Palette, ShellConfig, desktop};
use live::Live;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        pointer::{BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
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
use wallpaper::Wallpaper;
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};

const NAMESPACE: &str = "entropy-desktop";

fn main() -> anyhow::Result<()> {
    if let Some(a) = std::env::args().nth(1) {
        eprintln!(
            "usage: entropy-desktop\nThe desktop background; right-click it to open the step menu \
             ([menu] right_click in ~/.config/entropy/shell.toml). ({a}?)"
        );
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;
    let pool = SlotPool::new(256 * 256 * 4, &shm)?;
    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;

    let mut app = App {
        qh: qh.clone(),
        handle: event_loop.handle(),
        clock: Clock::new(),
        hold: false,
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        pool,
        cfg: ShellConfig::load(),
        pal: Palette::load(),
        stamp: stamp(),
        backgrounds: Vec::new(),
        pointer: None,
        wallpaper: None,
        failed: None,
    };
    app.load_wallpaper();
    app.hold = app.should_hold();
    app.clock.set_running(!app.hold);
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    // Every two seconds: follow changes to the theme and settings.
    event_loop
        .handle()
        .insert_source(Timer::from_duration(Duration::from_secs(2)), |_, _, app| {
            app.tick();
            TimeoutAction::ToDuration(Duration::from_secs(2))
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    loop {
        event_loop.dispatch(None, &mut app)?;
    }
}

/// Modification times of the files we follow.
fn stamp() -> Vec<Option<std::time::SystemTime>> {
    [
        entropy_shell::config::path(),
        entropy_shell::palette::user_path(),
        PathBuf::from("/etc/entropy/shell.toml"),
    ]
    .iter()
    .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    .collect()
}

struct Background {
    output: wl_output::WlOutput,
    layer: LayerSurface,
    size: (u32, u32),
    scale: i32,
    configured: bool,
    /// The live wallpaper at this output's size, if it has one and motion
    /// is on.
    live: Option<Live>,
    /// When the last frame was drawn, and whether a frame callback or timer
    /// is already waiting to draw the next.
    last_frame: Option<Instant>,
    pending: bool,
}

/// Animation time: seconds spent running, so motion picks up where it
/// stopped rather than jumping.
struct Clock {
    run: Duration,
    since: Option<Instant>,
}

impl Clock {
    fn new() -> Self {
        Self {
            run: Duration::ZERO,
            since: None,
        }
    }
    fn set_running(&mut self, on: bool) {
        match (on, self.since) {
            (true, None) => self.since = Some(Instant::now()),
            (false, Some(t)) => {
                self.run += t.elapsed();
                self.since = None;
            }
            _ => {}
        }
    }
    fn now(&self) -> f64 {
        (self.run + self.since.map_or(Duration::ZERO, |t| t.elapsed())).as_secs_f64()
    }
}

struct App {
    qh: QueueHandle<App>,
    handle: LoopHandle<'static, App>,
    clock: Clock,
    /// Motion is held still (off in settings, on battery, or locked).
    hold: bool,
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    cfg: ShellConfig,
    pal: Palette,
    stamp: Vec<Option<std::time::SystemTime>>,
    backgrounds: Vec<Background>,
    pointer: Option<wl_pointer::WlPointer>,
    wallpaper: Option<Wallpaper>,
    /// The wallpaper that would not load, and its file's time then: not
    /// retried until either changes.
    failed: Option<(PathBuf, Option<std::time::SystemTime>)>,
}

impl App {
    fn add(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.backgrounds.iter().any(|b| b.output == output) {
            return;
        }
        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Background,
            Some(NAMESPACE),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        // Fill the whole output, under panels and the dock too.
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.backgrounds.push(Background {
            output,
            layer,
            size: (0, 0),
            scale: 1,
            configured: false,
            live: None,
            last_frame: None,
            pending: false,
        });
    }

    /// Loads the configured wallpaper, unless it is already loaded and unchanged.
    /// Returns whether anything changed.
    fn load_wallpaper(&mut self) -> bool {
        let want = self.cfg.desktop.wallpaper_path();
        let modified = want
            .as_ref()
            .and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        if let (Some(w), Some(p)) = (&self.wallpaper, &want)
            && &w.path == p
            && w.modified == modified
        {
            return false;
        }
        if let (Some(p), Some(f)) = (&want, &self.failed)
            && (p, &modified) == (&f.0, &f.1)
        {
            return false;
        }
        self.failed = None;
        let had = self.wallpaper.is_some();
        self.wallpaper = match want {
            None => None,
            Some(p) => match Wallpaper::load(&p) {
                Ok(w) => {
                    eprintln!("wallpaper {}", p.display());
                    Some(w)
                }
                Err(e) => {
                    eprintln!("entropy-desktop: {e:#}; showing the background colour");
                    self.failed = Some((p, modified));
                    None
                }
            },
        };
        had || self.wallpaper.is_some()
    }

    fn tick(&mut self) {
        let now = stamp();
        let mut redraw = false;
        if now != self.stamp {
            self.stamp = now;
            let cfg = ShellConfig::load();
            redraw |= cfg.desktop != self.cfg.desktop;
            self.cfg = cfg;
            let pal = Palette::load();
            redraw |= pal != self.pal;
            self.pal = pal;
        }
        // Also catches the image file itself being replaced.
        redraw |= self.load_wallpaper();
        let hold = self.should_hold();
        let resumed = self.hold && !hold;
        if hold != self.hold {
            eprintln!("motion {}", if hold { "held" } else { "running" });
            self.hold = hold;
            self.clock.set_running(!hold);
        }
        for i in 0..self.backgrounds.len() {
            if redraw {
                self.draw(i);
            } else if resumed {
                self.animate(i);
            }
        }
    }

    fn should_hold(&self) -> bool {
        !self.cfg.desktop.motion || live::on_battery() || live::locked()
    }

    /// Draws the next frame of a live wallpaper, or arranges to: on the
    /// next frame callback, no sooner than the frame rate allows.
    fn animate(&mut self, i: usize) {
        let b = &mut self.backgrounds[i];
        let Some(live) = &b.live else { return };
        if self.hold || b.pending {
            return;
        }
        let gap = Duration::from_secs_f64(1.0 / live.motion_fps() as f64);
        let wait = b
            .last_frame
            .map_or(Duration::ZERO, |t| gap.saturating_sub(t.elapsed()));
        if wait.is_zero() {
            self.present(i);
            return;
        }
        b.pending = true;
        let layer = b.layer.clone();
        let _ =
            self.handle
                .insert_source(Timer::from_duration(wait), move |_, _, app: &mut App| {
                    if let Some(i) = app.backgrounds.iter().position(|b| b.layer == layer) {
                        app.backgrounds[i].pending = false;
                        app.animate(i);
                    }
                    TimeoutAction::Drop
                });
    }

    /// Draws the live frame for now and asks for a frame callback.
    fn present(&mut self, i: usize) {
        let t = self.clock.now();
        let b = &self.backgrounds[i];
        let Some(live) = &b.live else { return };
        let (w, h) = live.size();
        let Ok((buffer, data)) =
            self.pool
                .create_buffer(w as i32, h as i32, w as i32 * 4, wl_shm::Format::Xrgb8888)
        else {
            return;
        };
        live.draw(t, data);
        let surface = b.layer.wl_surface();
        surface.set_buffer_scale(b.scale);
        surface.damage_buffer(0, 0, w as i32, h as i32);
        buffer.attach_to(surface).ok();
        if !self.hold {
            surface.frame(
                &self.qh,
                smithay_client_toolkit::compositor::FrameCallbackData(surface.clone()),
            );
        }
        surface.commit();
        let b = &mut self.backgrounds[i];
        b.last_frame = Some(Instant::now());
        b.pending = !self.hold;
    }

    fn draw(&mut self, i: usize) {
        let bg = &self.backgrounds[i];
        if !bg.configured || bg.size.0 == 0 || bg.size.1 == 0 {
            return;
        }
        let s = bg.scale;
        let (w, h) = (bg.size.0 as i32 * s, bg.size.1 as i32 * s);
        let c = self.pal.void;
        // A live wallpaper: (re)build it for this size, then draw a frame.
        let motion = self
            .wallpaper
            .as_ref()
            .and_then(|wp| wp.motion)
            .filter(|_| self.cfg.desktop.motion);
        if let (Some(m), Some(wp)) = (motion, &self.wallpaper) {
            self.backgrounds[i].live = Some(Live::new(wp, m, w as u32, h as u32, c));
            // A frame callback may already be waiting; it will draw the
            // new one. Otherwise draw now.
            if !self.backgrounds[i].pending || self.hold {
                self.backgrounds[i].pending = false;
                self.present(i);
            }
            return;
        }
        self.backgrounds[i].live = None;
        let pixels = self
            .wallpaper
            .as_ref()
            .map(|wp| wp.compose(w as u32, h as u32, self.cfg.desktop.fit, c));
        let Ok((buffer, data)) = self
            .pool
            .create_buffer(w, h, w * 4, wl_shm::Format::Xrgb8888)
        else {
            return;
        };
        match pixels {
            Some(p) => data.copy_from_slice(&p),
            // Little-endian XRGB: blue, green, red, unused.
            None => {
                for px in data.chunks_exact_mut(4) {
                    px.copy_from_slice(&[c.2, c.1, c.0, 0xff]);
                }
            }
        }
        let surface = self.backgrounds[i].layer.wl_surface();
        surface.set_buffer_scale(s);
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }
}

// --- sctk handlers -----------------------------------------------------------

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        if let Some(i) = self
            .backgrounds
            .iter()
            .position(|b| b.layer.wl_surface() == surface)
        {
            self.backgrounds[i].scale = factor.max(1);
            self.draw(i);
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
    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if let Some(i) = self
            .backgrounds
            .iter()
            .position(|b| b.layer.wl_surface() == surface)
        {
            self.backgrounds[i].pending = false;
            self.animate(i);
        }
    }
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
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add(qh, output);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.backgrounds.retain(|b| b.output != output);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.backgrounds.retain(|b| &b.layer != layer);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(i) = self.backgrounds.iter().position(|b| &b.layer == layer) else {
            return;
        };
        let b = &mut self.backgrounds[i];
        if cfg.new_size.0 > 0 && cfg.new_size.1 > 0 {
            b.size = cfg.new_size;
        }
        b.configured = true;
        eprintln!("background {}x{}", b.size.0, b.size.1);
        self.draw(i);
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
            if !self
                .backgrounds
                .iter()
                .any(|b| b.layer.wl_surface() == &e.surface)
            {
                continue;
            }
            if let PointerEventKind::Press {
                button: BTN_RIGHT, ..
            } = e.kind
                && self.cfg.menu.right_click
            {
                // The background fills its output, so this is output-local.
                let (x, y) = (e.position.0.round() as i32, e.position.1.round() as i32);
                eprintln!("right-click at {x},{y}: opening the step menu");
                desktop::spawn(&format!("entropy-stepmenu --at {x},{y}"));
            }
        }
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
