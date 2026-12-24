//! entropy-edges: the screen edges adjust screen (Settings ▸ Display ▸
//! Screen edges). Covers one screen in black with red corners at its edges;
//! the arrows make the whole picture narrower or shorter (Pinnacle draws it
//! smaller, centred), so the corners move in until all four can be seen.
//!
//!   entropy-edges OUTPUT          adjust, e.g. entropy-edges HDMI-A-1
//!   entropy-edges OUTPUT --reset  back to the full screen
//!
//! Every change is written straight away, so the screen shows it. Enter
//! keeps it; Esc, or 15 seconds without a key (when nothing can be seen),
//! puts back what was there before.

use std::time::{Duration, Instant};

use anyhow::Context as _;
use entropy_shell::{
    Palette,
    render::{Canvas, Text},
    screen_edges::{self, MIN, STEP, pct},
};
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
    protocol::{wl_keyboard, wl_output, wl_seat, wl_shm, wl_surface},
};

/// Without a key for this long, what was there before comes back.
const REVERT: Duration = Duration::from_secs(15);

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (output, reset) = match args.as_slice() {
        [o] => (o.clone(), false),
        [o, r] if r == "--reset" => (o.clone(), true),
        _ => {
            eprintln!("usage: entropy-edges OUTPUT [--reset]");
            std::process::exit(2);
        }
    };
    if reset {
        return screen_edges::set(&output, 1000, 1000).context("writing the screen edges");
    }
    run(output)
}

/// What the arrows do to (width, height), per mille.
fn step(size: (u32, u32), key: Keysym) -> (u32, u32) {
    let (w, h) = size;
    let less = |v: u32| v.saturating_sub(STEP).max(MIN);
    let more = |v: u32| (v + STEP).min(1000);
    match key {
        Keysym::Left | Keysym::h => (less(w), h),
        Keysym::Right | Keysym::l => (more(w), h),
        Keysym::Up | Keysym::k => (w, less(h)),
        Keysym::Down | Keysym::j => (w, more(h)),
        _ => size,
    }
}

fn run(output_name: String) -> anyhow::Result<()> {
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, mut event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;

    let before = screen_edges::get(&output_name);
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        shm,
        pool: None,
        layer: None,
        keyboard: None,
        text: Text::terminus().ok(),
        pal: Palette::load(),
        output: output_name.clone(),
        before,
        size: before,
        screen: (0, 0),
        last_key: Instant::now(),
        done: None,
    };
    // Learn the outputs' names, then open on the one asked for.
    event_queue.roundtrip(&mut app)?;
    event_queue.roundtrip(&mut app)?;
    let wl_output = app
        .output_state
        .outputs()
        .find(|o| {
            app.output_state
                .info(o)
                .is_some_and(|i| i.name.as_deref() == Some(output_name.as_str()))
        })
        .with_context(|| format!("no screen called {output_name}"))?;

    let surface = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(
        &qh,
        surface,
        Layer::Overlay,
        Some("entropy-edges"),
        Some(&wl_output),
    );
    layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer.set_size(0, 0);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    layer.commit();
    app.layer = Some(layer);

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    // Once a second: the countdown, and going back when it runs out.
    event_loop
        .handle()
        .insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, app| {
            if app.last_key.elapsed() >= REVERT {
                app.done = Some(false);
            } else {
                app.draw();
            }
            TimeoutAction::ToDuration(Duration::from_secs(1))
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;

    let keep = loop {
        if let Some(keep) = app.done {
            break keep;
        }
        event_loop.dispatch(Duration::from_millis(200), &mut app)?;
    };
    if !keep {
        screen_edges::set(&app.output, app.before.0, app.before.1)?;
    }
    Ok(())
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    pool: Option<SlotPool>,
    layer: Option<LayerSurface>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    text: Option<Text>,
    pal: Palette,
    output: String,
    /// The size when it opened, put back by Esc.
    before: (u32, u32),
    size: (u32, u32),
    /// The surface size, from the compositor.
    screen: (i32, i32),
    last_key: Instant,
    /// Some(true): keep; Some(false): put back.
    done: Option<bool>,
}

impl App {
    fn key(&mut self, k: Keysym) {
        self.last_key = Instant::now();
        match k {
            Keysym::Return | Keysym::KP_Enter | Keysym::space => self.done = Some(true),
            Keysym::Escape | Keysym::q => self.done = Some(false),
            Keysym::r | Keysym::BackSpace => self.change((1000, 1000)),
            k => self.change(step(self.size, k)),
        }
        self.draw();
    }

    fn change(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            if let Err(e) = screen_edges::set(&self.output, size.0, size.1) {
                eprintln!("entropy-edges: {e}");
            }
        }
    }

    fn draw(&mut self) {
        let (w, h) = self.screen;
        let Some(layer) = &self.layer else { return };
        if w <= 0 || h <= 0 {
            return;
        }
        let pool = match &mut self.pool {
            Some(p) => p,
            None => match SlotPool::new((w * h * 4) as usize, &self.shm) {
                Ok(p) => self.pool.insert(p),
                Err(_) => return,
            },
        };
        let Ok((buffer, data)) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888) else {
            return;
        };
        let p = self.pal;
        let mut cv = Canvas {
            buf: data,
            width: w,
            height: h,
        };
        cv.clear(p.void);
        // The corners, at the very edges of the picture.
        let t = (h / 120).max(4);
        let len = (h / 10).max(40);
        for (x, y, dx, dy) in [(0, 0, 1, 1), (w, 0, -1, 1), (0, h, 1, -1), (w, h, -1, -1)] {
            let x0 = if dx > 0 { x } else { x - len };
            let y0 = if dy > 0 { y } else { y - t };
            cv.fill(x0, y0, len, t, p.bright);
            let x1 = if dx > 0 { x } else { x - t };
            let y1 = if dy > 0 { y } else { y - len };
            cv.fill(x1, y1, t, len, p.bright);
        }
        if let Some(text) = &mut self.text {
            let big = ((h / 22) as u32).clamp(20, 64);
            let small = ((h / 45) as u32).clamp(14, 32);
            let line = small as i32 * 2;
            let mid = h / 2 - line * 2;
            text.draw_centered(&mut cv, "SCREEN EDGES", 0, mid - line, w, big as i32, big, p.bright);
            text.draw_centered(
                &mut cv,
                "Move the red corners in until you can see all four.",
                0,
                mid + line,
                w,
                line,
                small,
                p.text,
            );
            let size = format!(
                "{}  ·  Width {}  ·  Height {}",
                self.output,
                pct(self.size.0),
                pct(self.size.1)
            );
            text.draw_centered(&mut cv, &size, 0, mid + line * 2, w, line, small, p.text);
            let left = REVERT.saturating_sub(self.last_key.elapsed()).as_secs() + 1;
            if left <= 10 {
                text.draw_centered(
                    &mut cv,
                    &format!("Going back in {left} s unless a key is pressed"),
                    0,
                    mid + line * 3,
                    w,
                    line,
                    small,
                    p.bright,
                );
            }
            text.draw_centered(
                &mut cv,
                "←→ width · ↑↓ height · R full screen · Enter keep · Esc cancel",
                0,
                h - len - line * 2,
                w,
                line,
                small,
                p.muted,
            );
        }
        let surface = layer.wl_surface();
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.done = Some(false);
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        c: LayerSurfaceConfigure,
        _: u32,
    ) {
        let (w, h) = (c.new_size.0 as i32, c.new_size.1 as i32);
        if (w, h) != self.screen {
            self.screen = (w, h);
            self.pool = None;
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
        if cap == Capability::Keyboard
            && let Some(k) = self.keyboard.take()
        {
            k.release();
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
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
            Keysym::Left | Keysym::Right | Keysym::Up | Keysym::Down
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

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_stay_in_range() {
        assert_eq!(step((1000, 1000), Keysym::Right), (1000, 1000));
        assert_eq!(step((1000, 1000), Keysym::Left), (995, 1000));
        assert_eq!(step((1000, 1000), Keysym::Up), (1000, 995));
        assert_eq!(step((MIN, MIN), Keysym::Left), (MIN, MIN));
        assert_eq!(step((960, 970), Keysym::Down), (960, 975));
        assert_eq!(pct(975), "97.5%");
    }
}
