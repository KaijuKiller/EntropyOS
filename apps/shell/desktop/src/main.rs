//! entropy-desktop: the Entropy_OS desktop background.
//!
//! One background-layer surface per output: the wallpaper (`[desktop]` in
//! shell.toml: an image and how it fits) over the theme's void colour. Windows sit above it, so a click lands here only on empty
//! desktop: a right-click there opens the step menu at the pointer
//! (`[menu] right_click` in shell.toml, on by default).
//!
//! Follows changes: the palette, shell.toml and the image file are re-read
//! when they change.

mod wallpaper;

use std::{path::PathBuf, time::Duration};

use anyhow::Context as _;
use entropy_shell::{Palette, ShellConfig, desktop};
use wallpaper::Wallpaper;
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
        pointer::{BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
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

    let mut app = App {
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

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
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
    [entropy_shell::config::path(), entropy_shell::palette::user_path(), PathBuf::from("/etc/entropy/shell.toml")]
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
}

struct App {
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
        let layer = self.layer_shell.create_layer_surface(qh, surface, Layer::Background, Some(NAMESPACE), Some(&output));
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        // Fill the whole output, under panels and the dock too.
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();
        self.backgrounds.push(Background { output, layer, size: (0, 0), scale: 1, configured: false });
    }

    /// Loads the configured wallpaper, unless it is already loaded and unchanged.
    /// Returns whether anything changed.
    fn load_wallpaper(&mut self) -> bool {
        let want = self.cfg.desktop.wallpaper_path();
        let modified = want.as_ref().and_then(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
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
        if redraw {
            for i in 0..self.backgrounds.len() {
                self.draw(i);
            }
        }
    }

    fn draw(&mut self, i: usize) {
        let bg = &self.backgrounds[i];
        if !bg.configured || bg.size.0 == 0 || bg.size.1 == 0 {
            return;
        }
        let s = bg.scale;
        let (w, h) = (bg.size.0 as i32 * s, bg.size.1 as i32 * s);
        let c = self.pal.void;
        let pixels = self.wallpaper.as_ref().map(|wp| wp.compose(w as u32, h as u32, self.cfg.desktop.fit, c));
        let Ok((buffer, data)) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Xrgb8888) else { return };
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
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if let Some(i) = self.backgrounds.iter().position(|b| b.layer.wl_surface() == surface) {
            self.backgrounds[i].scale = factor.max(1);
            self.draw(i);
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
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add(qh, output);
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.backgrounds.retain(|b| b.output != output);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.backgrounds.retain(|b| &b.layer != layer);
    }

    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        let Some(i) = self.backgrounds.iter().position(|b| &b.layer == layer) else { return };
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
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer
            && let Some(p) = self.pointer.take()
        {
            p.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            if !self.backgrounds.iter().any(|b| b.layer.wl_surface() == &e.surface) {
                continue;
            }
            if let PointerEventKind::Press { button: BTN_RIGHT, .. } = e.kind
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
