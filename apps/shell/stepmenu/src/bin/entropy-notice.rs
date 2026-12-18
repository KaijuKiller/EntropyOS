//! entropy-notice: a moment's notice in the middle of the screen.
//!
//!   entropy-notice [--layout KEY] [TEXT]
//!
//! Pinnacle runs `entropy-notice --layout KEY` when Super+. or Super+,
//! changes a workspace's layout: the layout's drawing and name show for a
//! second. Clicks go through it, it takes no keys, and a new notice replaces
//! one still showing.

use std::time::Duration;

use anyhow::Context as _;
use entropy_shell::{
    Palette,
    render::{Canvas, Text},
    workspace,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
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
    shell::{
        WaylandSurface,
        wlr_layer::{
            KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_shm, wl_surface},
};

const SHOW: Duration = Duration::from_millis(1100);
const FONT: u32 = 16;
const PAD: i32 = 14;
/// The layout drawing: 48 × 30.
const PIC: (i32, i32) = (48, 30);

fn main() -> anyhow::Result<()> {
    let mut layout = None;
    let mut text = String::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--layout" => {
                let key = args.next().context("--layout takes a key")?;
                layout = Some(workspace::layout(&key).with_context(|| format!("no layout {key}"))?);
            }
            "-h" | "--help" => {
                eprintln!("usage: entropy-notice [--layout KEY] [TEXT]");
                return Ok(());
            }
            _ => text = a,
        }
    }
    if text.is_empty() {
        text = layout.map(|l| l.name.to_string()).unwrap_or_default();
    }
    if text.is_empty() {
        anyhow::bail!("nothing to show");
    }
    replace_previous();

    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;

    let mut font = Text::terminus()?;
    let text_w = font.width(&text, FONT);
    let pic_w = if layout.is_some() { PIC.0 + PAD } else { 0 };
    let size = (PAD * 2 + pic_w + text_w, PAD * 2 + PIC.1);

    let surface = compositor.create_surface(&qh);
    // Clicks pass through: an empty input region.
    if let Ok(region) = Region::new(&compositor) {
        surface.set_input_region(Some(region.wl_region()));
    }
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("entropy-notice"), None);
    // No anchors: the compositor centres it.
    layer.set_size(size.0 as u32, size.1 as u32);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    layer.set_exclusive_zone(-1);
    layer.commit();

    let pool = SlotPool::new((size.0 * size.1 * 4) as usize, &shm)?;
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        shm,
        pool,
        layer,
        font,
        text,
        layout,
        size,
        pal: Palette::load(),
        exit: false,
    };

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    event_loop
        .handle()
        .insert_source(Timer::from_duration(SHOW), |_, _, app| {
            app.exit = true;
            TimeoutAction::Drop
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    while !app.exit {
        event_loop.dispatch(Duration::from_millis(100), &mut app)?;
    }
    if let Some(p) = pidfile() {
        let mine = std::fs::read_to_string(&p).ok() == Some(std::process::id().to_string());
        if mine {
            std::fs::remove_file(p).ok();
        }
    }
    Ok(())
}

fn pidfile() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(std::path::PathBuf::from(dir).join("entropy-notice.pid"))
}

/// Ends a notice still showing, so the new one takes its place.
fn replace_previous() {
    let Some(p) = pidfile() else { return };
    if let Ok(raw) = std::fs::read_to_string(&p)
        && let Ok(raw) = raw.trim().parse::<i32>()
        && std::fs::read_to_string(format!("/proc/{raw}/comm"))
            .is_ok_and(|c| c.trim().starts_with("entropy-notice"))
        && let Some(pid) = rustix::process::Pid::from_raw(raw)
    {
        rustix::process::kill_process(pid, rustix::process::Signal::TERM).ok();
    }
    std::fs::write(&p, std::process::id().to_string()).ok();
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    shm: Shm,
    pool: SlotPool,
    layer: LayerSurface,
    font: Text,
    text: String,
    layout: Option<&'static workspace::Layout>,
    size: (i32, i32),
    pal: Palette,
    exit: bool,
}

impl App {
    fn draw(&mut self) {
        let (w, h) = self.size;
        let Ok((buffer, data)) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        let p = self.pal;
        let mut cv = Canvas {
            buf: data,
            width: w,
            height: h,
        };
        cv.boxed(0, 0, w, h, 2, p.surface, p.accent);
        let mut x = PAD;
        if let Some(l) = self.layout {
            draw_layout(&mut cv, l, x, PAD, PIC.0, PIC.1, &p);
            x += PIC.0 + PAD;
        }
        self.font.draw(&mut cv, &self.text, x, 0, h, FONT, p.text);
        let surface = self.layer.wl_surface();
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }
}

/// A layout's drawing: its windows as boxes, the first one red.
fn draw_layout(
    cv: &mut Canvas,
    l: &workspace::Layout,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    p: &Palette,
) {
    cv.boxed(x, y, w, h, 1, p.void, p.line);
    for (i, r) in l.rects.iter().enumerate() {
        let rx = x + 2 + (w - 4) * r.0 as i32 / 100;
        let ry = y + 2 + (h - 4) * r.1 as i32 / 100;
        let rw = ((w - 4) * r.2 as i32 / 100 - 1).max(2);
        let rh = ((h - 4) * r.3 as i32 / 100 - 1).max(2);
        let edge = if i == 0 { p.accent } else { p.mid };
        cv.boxed(rx, ry, rw, rh, 1, p.raised, edge);
    }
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
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.draw();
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
    registry_handlers![OutputState];
}
