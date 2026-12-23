//! entropy-dock: the Entropy_OS dock.
//!
//! Square blocks on layer-shell surfaces. In a corner it is an L: the long
//! arm along the horizontal edge starts with the step-menu block in the
//! corner, and the short arm climbs the side edge. On an edge it is one row
//! or column. Under windows by default (the bottom layer).
//!
//! Settings are in shell.toml ([dock]); the dock reloads it, and the
//! palette, when either file changes.
//!
//! Running apps come from wlr-foreign-toplevel-management, workspaces from
//! ext-workspace-v1; without them the dock still works, minus the dots and
//! the workspace grid.

mod niri;

use std::{collections::HashMap, path::PathBuf, time::Duration};

use anyhow::Context as _;
use entropy_shell::{
    Palette, Rgb, ShellConfig,
    config::{DockConfig, DockLayer, Placement},
    desktop::{self, App as DesktopApp},
    render::{Canvas, Icons, Text},
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    dispatch2::Dispatch2,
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
        pointer::{
            BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
        },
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
    backend::ObjectId,
    globals::registry_queue_init,
    protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

const NAMESPACE: &str = "entropy-dock";
const GAP: i32 = 4;

fn main() -> anyhow::Result<()> {
    if let Some(a) = std::env::args().nth(1) {
        eprintln!(
            "usage: entropy-dock\nSettings live in ~/.config/entropy/shell.toml [dock]. ({a}?)"
        );
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;
    let toplevel_mgr = globals
        .bind::<ZwlrForeignToplevelManagerV1, _, _>(&qh, 1..=3, TlData)
        .ok();
    let ws_mgr = globals
        .bind::<ExtWorkspaceManagerV1, _, _>(&qh, 1..=1, WsData)
        .ok();
    let pool = SlotPool::new(64 * 64 * 4 * 16, &shm)?;

    let mut app = App {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        shm,
        pool,
        qh: qh.clone(),
        cfg: ShellConfig::load(),
        stamp: stamp(),
        pal: Palette::load(),
        text: Text::terminus()?,
        icons: Icons::default(),
        marks: HashMap::new(),
        arms: Vec::new(),
        toplevels: HashMap::new(),
        _toplevel_mgr: toplevel_mgr,
        ws_mgr,
        workspaces: Vec::new(),
        groups: Vec::new(),
        outputs: Vec::new(),
        seat: None,
        pointer: None,
        hover: None,
        clock: String::new(),
        here: None,
        waiting_for_output: false,
    };
    app.rebuild();

    if let Some(path) = here_path() {
        niri::spawn(path);
    }

    let mut event_loop: EventLoop<App> = EventLoop::try_new()?;
    WaylandSource::new(conn.clone(), event_queue)
        .insert(event_loop.handle())
        .map_err(|e| anyhow::anyhow!("wayland source: {e}"))?;
    // Every two seconds: reload changed settings, and tick the clock.
    event_loop
        .handle()
        .insert_source(Timer::immediate(), |_, _, app| {
            app.tick();
            TimeoutAction::ToDuration(Duration::from_secs(2))
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    // Which windows are on the visible workspace (written by the Pinnacle
    // config): cheap to check, so often, for the running dots.
    event_loop
        .handle()
        .insert_source(Timer::immediate(), |_, _, app| {
            app.check_here();
            TimeoutAction::ToDuration(Duration::from_millis(250))
        })
        .map_err(|e| anyhow::anyhow!("timer: {e}"))?;
    loop {
        event_loop.dispatch(None, &mut app)?;
    }
}

/// Modification times of the files the dock follows.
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

#[derive(Clone, Debug)]
enum Kind {
    Menu,
    Clock,
    Workspaces,
    /// An app, or a built-in (terminal/browser/files) resolved to one when possible.
    App {
        app: Option<DesktopApp>,
        builtin: Option<String>,
    },
}

#[derive(Clone, Debug)]
struct Block {
    kind: Kind,
    label: String,
}

struct Arm {
    layer: LayerSurface,
    blocks: Vec<Block>,
    vertical: bool,
    /// Draw from the far end, so the block nearest the corner comes first.
    reversed: bool,
    size: (u32, u32),
    scale: i32,
    configured: bool,
}

impl Arm {
    /// Block index under a surface-local point.
    fn hit(&self, b: i32, x: f64, y: f64) -> Option<usize> {
        let along = if self.vertical { y } else { x } as i32;
        let i = along / (b + GAP);
        if along - i * (b + GAP) >= b || i < 0 || i as usize >= self.blocks.len() {
            return None;
        }
        let i = i as usize;
        Some(if self.reversed {
            self.blocks.len() - 1 - i
        } else {
            i
        })
    }
}

struct Toplevel {
    handle: ZwlrForeignToplevelHandleV1,
    app_id: String,
    activated: bool,
}

struct Workspace {
    handle: ExtWorkspaceHandleV1,
    name: String,
    coords: Vec<u32>,
    active: bool,
    urgent: bool,
    /// Whether the compositor takes `deactivate` for it (Pinnacle does).
    can_deactivate: bool,
}

/// A rendered mark: its id, size in pixels and colour.
type MarkKey = (String, u32, (u8, u8, u8));

struct App {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    shm: Shm,
    pool: SlotPool,
    qh: QueueHandle<App>,

    cfg: ShellConfig,
    stamp: Vec<Option<std::time::SystemTime>>,
    pal: Palette,
    text: Text,
    icons: Icons,
    /// Rendered marks for the corner block: (id, size, colour) → RGBA.
    marks: HashMap<MarkKey, Option<Vec<u8>>>,
    arms: Vec<Arm>,

    toplevels: HashMap<ObjectId, Toplevel>,
    _toplevel_mgr: Option<ZwlrForeignToplevelManagerV1>,
    ws_mgr: Option<ExtWorkspaceManagerV1>,
    workspaces: Vec<Workspace>,
    /// Workspace groups (one per output on Pinnacle) and their workspaces.
    groups: Vec<Group>,
    /// Each monitor's workspaces and layouts, from `$XDG_RUNTIME_DIR/entropy/outputs`
    /// (written by the Pinnacle config, or by `niri.rs` on niri).
    outputs: Vec<entropy_shell::workspace::OutputState>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    hover: Option<(usize, usize)>,
    clock: String,
    /// App ids of the windows on the visible workspace(s), one per window,
    /// from `$XDG_RUNTIME_DIR/entropy/windows`. None when nothing publishes
    /// it (niri): then every window's dot is filled.
    here: Option<Vec<String>>,
    waiting_for_output: bool,
}

/// A workspace group: one per monitor on Pinnacle.
struct Group {
    handle: ExtWorkspaceGroupHandleV1,
    ids: Vec<ObjectId>,
    output: Option<wl_output::WlOutput>,
}

fn block_for(id: &str, cfg: &ShellConfig) -> Option<Block> {
    let (kind, label) = match id {
        "clock" => (Kind::Clock, String::new()),
        "workspaces" => (Kind::Workspaces, String::new()),
        "menu" => (Kind::Menu, "Entropy".into()),
        "terminal" | "browser" | "files" => {
            let app = match id {
                "browser" => desktop::default_for("x-scheme-handler/https"),
                "files" => desktop::default_for("inode/directory"),
                _ => {
                    let term = cfg
                        .apps
                        .terminal
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_string();
                    desktop::all_apps().into_values().find(|a| {
                        a.exec
                            .split_whitespace()
                            .next()
                            .and_then(|e| e.rsplit('/').next())
                            == Some(term.as_str())
                    })
                }
            };
            let label = match id {
                "terminal" => "Terminal",
                "browser" => app.as_ref().map(|a| a.name.as_str()).unwrap_or("Browser"),
                _ => "Files",
            }
            .to_string();
            (
                Kind::App {
                    app,
                    builtin: Some(id.to_string()),
                },
                label,
            )
        }
        other => {
            let app = desktop::find(other)?;
            let label = app.name.clone();
            (
                Kind::App {
                    app: Some(app),
                    builtin: None,
                },
                label,
            )
        }
    };
    Some(Block { kind, label })
}

impl App {
    fn dock(&self) -> &DockConfig {
        &self.cfg.dock
    }

    /// (Re)creates every surface from the current settings.
    fn rebuild(&mut self) {
        self.arms.clear(); // dropping a LayerSurface destroys it
        self.hover = None;
        let d = self.dock().clone();
        if !d.enabled {
            return;
        }
        let side: Vec<Block> = d
            .side
            .iter()
            .filter_map(|id| block_for(id, &self.cfg))
            .collect();
        let long: Vec<Block> = d
            .blocks
            .iter()
            .filter_map(|id| block_for(id, &self.cfg))
            .collect();
        let menu = block_for("menu", &self.cfg).unwrap();
        let (b, m) = (d.block as i32, d.margin as i32);
        let layer = match d.layer {
            DockLayer::Under => Layer::Bottom,
            DockLayer::Above => Layer::Top,
        };
        use Placement::*;
        match d.placement {
            TopLeft | TopRight | BottomLeft | BottomRight => {
                let top = matches!(d.placement, TopLeft | TopRight);
                let left = matches!(d.placement, TopLeft | BottomLeft);
                let v = if top { Anchor::TOP } else { Anchor::BOTTOM };
                let h = if left { Anchor::LEFT } else { Anchor::RIGHT };
                // Long arm: the corner block, then the rest, running away from the corner.
                let mut blocks = vec![menu];
                blocks.extend(long);
                self.add_arm(blocks, false, !left, v | h, layer, (m, m), b);
                if !side.is_empty() {
                    // Short arm: just past the corner block, running away from it.
                    self.add_arm(side, true, !top, v | h, layer, (m + b + GAP, m), b);
                }
            }
            Top | Bottom | Left | Right => {
                let vertical = matches!(d.placement, Left | Right);
                let anchor = match d.placement {
                    Top => Anchor::TOP,
                    Bottom => Anchor::BOTTOM,
                    Left => Anchor::LEFT,
                    _ => Anchor::RIGHT,
                };
                let mut blocks = vec![menu];
                blocks.extend(side);
                blocks.extend(long);
                self.add_arm(blocks, vertical, false, anchor, layer, (m, 0), b);
            }
        }
    }

    /// `margins` is (from the edge the arm lies along, from the other anchored edge).
    #[allow(clippy::too_many_arguments)]
    fn add_arm(
        &mut self,
        blocks: Vec<Block>,
        vertical: bool,
        reversed: bool,
        anchor: Anchor,
        layer: Layer,
        margins: (i32, i32),
        b: i32,
    ) {
        let n = blocks.len() as i32;
        let long = n * b + (n - 1).max(0) * GAP;
        let size = if vertical {
            (b as u32, long as u32)
        } else {
            (long as u32, b as u32)
        };
        let surface = self.compositor.create_surface(&self.qh);
        let ls =
            self.layer_shell
                .create_layer_surface(&self.qh, surface, layer, Some(NAMESPACE), None);
        ls.set_anchor(anchor);
        ls.set_size(size.0, size.1);
        ls.set_exclusive_zone(0);
        ls.set_keyboard_interactivity(KeyboardInteractivity::None);
        // Margins: top, right, bottom, left.
        let (along, other) = margins;
        let (mut t, mut r, mut bo, mut l) = (0, 0, 0, 0);
        let set = |edge: Anchor, v: i32, t: &mut i32, r: &mut i32, bo: &mut i32, l: &mut i32| {
            if edge == Anchor::TOP {
                *t = v
            } else if edge == Anchor::BOTTOM {
                *bo = v
            } else if edge == Anchor::LEFT {
                *l = v
            } else {
                *r = v
            }
        };
        let vert_edge = if anchor.contains(Anchor::TOP) {
            Anchor::TOP
        } else {
            Anchor::BOTTOM
        };
        let horiz_edge = if anchor.contains(Anchor::LEFT) {
            Anchor::LEFT
        } else {
            Anchor::RIGHT
        };
        let corner = anchor.contains(vert_edge)
            && anchor.contains(horiz_edge)
            && anchor.bits().count_ones() == 2;
        if corner {
            if vertical {
                // Side arm: `along` is its offset along the side edge (past the corner block).
                set(vert_edge, along, &mut t, &mut r, &mut bo, &mut l);
                set(horiz_edge, other, &mut t, &mut r, &mut bo, &mut l);
            } else {
                set(vert_edge, along, &mut t, &mut r, &mut bo, &mut l);
                set(horiz_edge, other, &mut t, &mut r, &mut bo, &mut l);
            }
        } else {
            set(anchor, along, &mut t, &mut r, &mut bo, &mut l);
        }
        ls.set_margin(t, r, bo, l);
        ls.commit();
        self.arms.push(Arm {
            layer: ls,
            blocks,
            vertical,
            reversed,
            size,
            scale: 1,
            configured: false,
        });
    }

    fn tick(&mut self) {
        let now = stamp();
        if now != self.stamp {
            self.stamp = now;
            let cfg = ShellConfig::load();
            let pal = Palette::load();
            if pal != self.pal {
                // A new theme can mean a new icon colour (style guide OS10).
                self.icons = Icons::default();
            }
            self.pal = pal;
            let layout_changed = cfg.dock != self.cfg.dock || cfg.apps != self.cfg.apps;
            self.cfg = cfg;
            if layout_changed {
                self.rebuild();
            } else {
                self.draw_all();
            }
        }
        let (time, _) = entropy_shell::status::clock();
        if time != self.clock {
            self.clock = time;
            self.draw_all();
        }
    }

    fn check_here(&mut self) {
        // Compared by content: two writes close together can share an mtime.
        let here = here_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|text| parse_here(&text));
        let outputs = entropy_shell::workspace::read();
        if here != self.here || outputs != self.outputs {
            self.here = here;
            self.outputs = outputs;
            self.draw_all();
        }
    }

    /// (windows on the visible workspace, windows elsewhere) for an app.
    fn running_split(&self, app: &Option<DesktopApp>) -> (usize, usize) {
        let total = self.running(app).len();
        let Some(app) = app else { return (0, 0) };
        let here = match &self.here {
            Some(ids) => ids.iter().filter(|id| app.matches_app_id(id)).count().min(total),
            None => total,
        };
        (here, total - here)
    }

    fn running(&self, app: &Option<DesktopApp>) -> Vec<&Toplevel> {
        let Some(app) = app else { return Vec::new() };
        self.toplevels
            .values()
            .filter(|t| app.matches_app_id(&t.app_id))
            .collect()
    }

    /// The monitor the grid follows: the focused one (the one under the
    /// pointer, as focus follows the mouse between monitors).
    fn focused_output(&self) -> Option<&entropy_shell::workspace::OutputState> {
        self.outputs.iter().find(|o| o.focused).or(self.outputs.first())
    }

    /// Workspaces of the focused monitor's group (else the first group), in order.
    fn visible_workspaces(&self) -> Vec<&Workspace> {
        let focused = self.focused_output().map(|o| o.name.clone());
        let group = focused
            .and_then(|name| {
                self.groups.iter().find(|g| {
                    g.output
                        .as_ref()
                        .and_then(|o| self.output_state.info(o))
                        .and_then(|i| i.name)
                        .is_some_and(|n| n == name)
                })
            })
            .or(self.groups.first());
        let ids: Option<&Vec<ObjectId>> = group.map(|g| &g.ids);
        let mut list: Vec<&Workspace> = self
            .workspaces
            .iter()
            .filter(|w| ids.is_none_or(|ids| ids.contains(&w.handle.id())))
            .collect();
        list.sort_by(|a, b| {
            a.coords
                .cmp(&b.coords)
                .then_with(|| natural(&a.name).cmp(&natural(&b.name)))
        });
        list
    }

    fn click(&mut self, arm: usize, button: u32, pos: (f64, f64)) {
        let b = self.dock().block as i32;
        let Some(i) = self.arms[arm].hit(b, pos.0, pos.1) else {
            return;
        };
        let block = self.arms[arm].blocks[i].clone();
        match (&block.kind, button) {
            (Kind::Menu, _) => desktop::spawn("entropy-stepmenu --from-dock"),
            (_, BTN_RIGHT) => desktop::open_settings("dock"),
            (Kind::Clock, _) => {}
            (Kind::Workspaces, _) => {
                // Which cell of the grid was clicked.
                let (ox, oy) = self.block_origin(arm, i);
                let (lx, ly) = (pos.0 as i32 - ox, pos.1 as i32 - oy);
                let ws = self.visible_workspaces();
                if let Some(k) = grid_cell(b, ws.len(), lx, ly)
                    && let Some(w) = ws.get(k)
                {
                    // Switch, not add: Pinnacle keeps other workspaces shown
                    // on activate (tags), so hide the ones that are.
                    for other in &ws {
                        if other.active && other.can_deactivate && other.handle != w.handle {
                            other.handle.deactivate();
                        }
                    }
                    w.handle.activate();
                    if let Some(m) = &self.ws_mgr {
                        m.commit();
                    }
                }
            }
            (Kind::App { app, builtin }, button) => {
                let running = self.running(app);
                if button == BTN_LEFT
                    && let (Some(t), Some(seat)) = (running.first(), &self.seat)
                {
                    // Raise it; if it already has focus, cycle to its next window.
                    let next = running
                        .iter()
                        .position(|t| t.activated)
                        .map(|p| (p + 1) % running.len())
                        .unwrap_or(0);
                    let _ = t;
                    running[next].handle.activate(seat);
                    return;
                }
                if button == BTN_LEFT || button == BTN_MIDDLE {
                    if let Some(cmd) = builtin.as_deref().and_then(desktop::builtin_command) {
                        desktop::spawn(&cmd);
                    } else if let Some(a) = app {
                        desktop::launch(a);
                    }
                }
            }
        }
    }

    /// Surface-local top-left of block `i` in `arm`.
    fn block_origin(&self, arm: usize, i: usize) -> (i32, i32) {
        let a = &self.arms[arm];
        let b = self.dock().block as i32;
        let slot = if a.reversed {
            a.blocks.len() - 1 - i
        } else {
            i
        } as i32;
        let off = slot * (b + GAP);
        if a.vertical { (0, off) } else { (off, 0) }
    }

    fn draw_all(&mut self) {
        for i in 0..self.arms.len() {
            self.draw(i);
        }
    }

    fn draw(&mut self, ai: usize) {
        let arm = &self.arms[ai];
        if !arm.configured {
            return;
        }
        let s = arm.scale;
        let (w, h) = (arm.size.0 as i32 * s, arm.size.1 as i32 * s);
        // Draw into our own buffer first: drawing needs `self`, the pool borrows it.
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let mut cv = Canvas {
            buf: &mut pixels,
            width: w,
            height: h,
        };
        let b = self.cfg.dock.block as i32;
        let blocks = arm.blocks.clone();
        let reversed = arm.reversed;
        let vertical = arm.vertical;
        for (i, block) in blocks.iter().enumerate() {
            let slot = if reversed { blocks.len() - 1 - i } else { i } as i32;
            let off = slot * (b + GAP) * s;
            let (x, y) = if vertical { (0, off) } else { (off, 0) };
            let hover = self.hover == Some((ai, i));
            self.draw_block(&mut cv, block, x, y, b * s, s, hover);
        }
        let Ok((buffer, data)) = self
            .pool
            .create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
        else {
            return;
        };
        data.copy_from_slice(&pixels);
        let surface = self.arms[ai].layer.wl_surface();
        surface.set_buffer_scale(s);
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }

    /// Draws the mark chosen in Settings › Appearance on the corner block, in
    /// the theme's red, at the size Origin is drawn at (the diamond spans 80
    /// of the 120-unit box). False for the official mark, which `draw_block`
    /// draws by hand, or if the chosen one can't be found.
    fn draw_chosen_mark(&mut self, cv: &mut Canvas, x: i32, y: i32, size: i32, s: i32) -> bool {
        let id = &self.cfg.appearance.mark;
        if id == entropy_shell::config::OFFICIAL_MARK {
            return false;
        }
        let c = self.pal.bright;
        let px = (size * 6 / 25 * 3) as u32;
        let img = self
            .marks
            .entry((id.clone(), px, (c.0, c.1, c.2)))
            .or_insert_with(|| entropy_shell::render::render_mark(id, px, c));
        let Some(img) = img else { return false };
        let (cx, cy) = (x + size / 2, y + size / 2 - 5 * s);
        let h = px as i32 / 2;
        cv.image(cx - h, cy - h, px as i32, px as i32, img);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_block(
        &mut self,
        cv: &mut Canvas,
        block: &Block,
        x: i32,
        y: i32,
        size: i32,
        s: i32,
        hover: bool,
    ) {
        let p = self.pal;
        let label_px = (12 * s) as u32;
        let corner = matches!(block.kind, Kind::Menu);
        let (fill, border, t) = if corner {
            (p.deep, p.accent, 2 * s)
        } else if hover {
            (p.raised, p.accent, s)
        } else {
            (p.surface, p.line, s)
        };
        cv.boxed(x, y, size, size, t, fill, border);
        let inner = size - 2 * t;
        let label = |this: &mut Self, cv: &mut Canvas, text: &str, c: Rgb| {
            let fitted = this.text.fit(text, label_px, inner - 4 * s);
            this.text
                .draw_centered(cv, &fitted, x, y + size - 21 * s, size, 14 * s, label_px, c);
        };
        match &block.kind {
            Kind::Menu if self.draw_chosen_mark(cv, x, y, size, s) => {
                label(self, cv, &block.label, p.muted)
            }
            Kind::Menu => {
                // The Origin mark (theme/brand/origin.svg): a diamond outline
                // with a dot at its centre, drawn row by row so it stays crisp
                // at any size. In the SVG the diamond's half-width is 40, the
                // stroke 4 and the dot's radius 7; at 1x the stroke and dot
                // get a 2 px minimum so the outline doesn't read as a dotted line.
                let r = size * 6 / 25;
                let (cx, cy) = (x + size / 2, y + size / 2 - 5 * s);
                // A stroke of width w across a 45° edge spans w·√2 horizontally.
                let edge = ((r * 4 * 1414 / 40) / 1000).max(2 * s);
                for dy in -r..=r {
                    let half = r - dy.abs();
                    let inner = half - edge;
                    if inner < 0 {
                        cv.fill(cx - half, cy + dy, 2 * half + 1, 1, p.bright);
                    } else {
                        cv.fill(cx - half, cy + dy, half - inner, 1, p.bright);
                        cv.fill(cx + inner + 1, cy + dy, half - inner, 1, p.bright);
                    }
                }
                let dot = (r * 7 / 40).max(2 * s);
                for dy in -dot..=dot {
                    let w = (((dot * dot - dy * dy) as f64).sqrt()).round() as i32;
                    cv.fill(cx - w, cy + dy, 2 * w + 1, 1, p.bright);
                }
                label(self, cv, &block.label, p.muted);
            }
            Kind::Clock => {
                let (time, date) = entropy_shell::status::clock();
                let big = (16 * s) as u32;
                self.text
                    .draw_centered(cv, &time, x, y + 6 * s, size, size / 2, big, p.text);
                let day: String = date
                    .split_whitespace()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ");
                label(self, cv, &day, p.muted);
                // An update is waiting: a small red square in the corner.
                if entropy_shell::status::update_waiting().is_some() {
                    let m = 6 * s;
                    cv.fill(x + size - m - 3 * s, y + 3 * s, m, m, p.bright);
                }
            }
            Kind::Workspaces => {
                let ws: Vec<(bool, bool)> = self
                    .visible_workspaces()
                    .iter()
                    .map(|w| (w.active, w.urgent))
                    .collect();
                let n = ws.len().max(1);
                let cells = grid_rects(size / s, n);
                for (k, (cx, cy, cw)) in cells.iter().enumerate() {
                    let (active, urgent) = ws.get(k).copied().unwrap_or((false, false));
                    let (cx, cy, cw) = (x + cx * s, y + cy * s, cw * s);
                    if active {
                        cv.fill(cx, cy, cw, cw, p.accent);
                    } else if urgent {
                        cv.boxed(cx, cy, cw, cw, s, p.deep, p.bright);
                    } else {
                        cv.outline(cx, cy, cw, cw, s, p.line);
                    }
                }
                let active = self.visible_workspaces().iter().position(|w| w.active);
                let text = match (active, ws.len()) {
                    (_, 0) => "—".to_string(),
                    (Some(a), n) => format!("{} · {n}", a + 1),
                    (None, n) => format!("{n}"),
                };
                // The active workspace's layout, drawn small in the corner:
                // the main window's outline in the accent, the rest muted.
                // The label is centred in the space left of it.
                let glyph = self.focused_output().and_then(|o| o.layout()).map(|l| l.rects);
                let (gw, gh) = (12 * s, 8 * s);
                if glyph.is_some() {
                    let room = size - gw - 6 * s;
                    let fitted = self.text.fit(&text, label_px, room - 2 * s);
                    self.text.draw_centered(
                        cv, &fitted, x + 2 * s, y + size - 21 * s, room, 14 * s, label_px, p.muted,
                    );
                } else {
                    label(self, cv, &text, p.muted);
                }
                if let Some(rects) = glyph {
                    let (gx, gy) = (x + size - t - gw - 3 * s, y + size - t - gh - 3 * s);
                    for (k, &(rx, ry, rw, rh)) in rects.iter().enumerate().rev() {
                        let px = gx + gw * rx as i32 / 100;
                        let py = gy + gh * ry as i32 / 100;
                        let pw = (gw * rw as i32 / 100).max(2 * s);
                        let ph = (gh * rh as i32 / 100).max(2 * s);
                        let c = if k == 0 { p.accent } else { p.muted };
                        cv.outline(px, py, pw, ph, s, c);
                    }
                }
            }
            Kind::App { app, .. } => {
                let icon_px = (size / 2) as u32;
                let icon = app.as_ref().and_then(|a| a.icon.clone());
                let drawn = match icon {
                    Some(name) => match self.icons.get(&name, icon_px) {
                        Some(img) => {
                            let img = img.to_vec();
                            cv.image(
                                x + (size - icon_px as i32) / 2,
                                y + 6 * s,
                                icon_px as i32,
                                icon_px as i32,
                                &img,
                            );
                            true
                        }
                        None => false,
                    },
                    None => false,
                };
                if !drawn {
                    let initials: String = block.label.chars().take(2).collect();
                    self.text.draw_centered(
                        cv,
                        &initials,
                        x,
                        y + 6 * s,
                        size,
                        icon_px as i32,
                        (16 * s) as u32,
                        p.text,
                    );
                }
                label(self, cv, &block.label, p.muted);
                let dots = dots(self.running_split(app));
                if !dots.is_empty() {
                    // One dot per window, up to three, along the bottom edge:
                    // filled for this workspace, outlined for the others.
                    let n = dots.len() as i32;
                    let (d, gap) = (5 * s, 3 * s);
                    let total = n * d + (n - 1) * gap;
                    for (k, filled) in dots.into_iter().enumerate() {
                        let dx = x + (size - total) / 2 + k as i32 * (d + gap);
                        let dy = y + size - t - d - s;
                        if filled {
                            cv.fill(dx, dy, d, d, p.accent);
                        } else {
                            cv.fill(dx, dy, d, s, p.accent);
                            cv.fill(dx, dy + d - s, d, s, p.accent);
                            cv.fill(dx, dy, s, d, p.accent);
                            cv.fill(dx + d - s, dy, s, d, p.accent);
                        }
                    }
                }
            }
        }
    }
}

/// The window list: written by the Pinnacle config, or under niri by
/// [`niri::spawn`] in this process.
fn here_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("entropy/windows"))
}

/// The app ids of the lines marked `1` (on a visible workspace).
fn parse_here(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(here, _)| *here == "1")
        .map(|(_, id)| id.to_string())
        .collect()
}

/// The dots for (here, elsewhere) windows, filled first, three at most.
fn dots((here, away): (usize, usize)) -> Vec<bool> {
    std::iter::repeat_n(true, here)
        .chain(std::iter::repeat_n(false, away))
        .take(3)
        .collect()
}

/// Cells for `n` workspaces in a block of logical size `b`: up to 3 per row,
/// in the upper part of the block. Returns (x, y, size) in logical pixels.
fn grid_rects(b: i32, n: usize) -> Vec<(i32, i32, i32)> {
    let cols = n.clamp(1, 3) as i32;
    let rows = n.div_ceil(3).clamp(1, 3) as i32;
    let area = b - 26; // leave room for the label
    let cell = ((area - 6) / rows.max(cols)).clamp(4, 12);
    let gap = 2;
    let gw = cols * cell + (cols - 1) * gap;
    let gh = rows * cell + (rows - 1) * gap;
    let (x0, y0) = ((b - gw) / 2, 4 + (area - gh) / 2);
    (0..n.min(9))
        .map(|k| {
            let (r, c) = ((k / 3) as i32, (k % 3) as i32);
            (x0 + c * (cell + gap), y0 + r * (cell + gap), cell)
        })
        .collect()
}

fn grid_cell(b: i32, n: usize, x: i32, y: i32) -> Option<usize> {
    grid_rects(b, n.max(1))
        .iter()
        .position(|(cx, cy, c)| x >= *cx - 1 && x <= cx + c && y >= *cy - 1 && y <= cy + c)
}

/// Sort key that puts "2" before "10".
fn natural(s: &str) -> (u64, String) {
    (s.parse().unwrap_or(u64::MAX), s.to_string())
}

// --- foreign toplevels -------------------------------------------------------

struct TlData;

impl Dispatch2<ZwlrForeignToplevelManagerV1, App> for TlData {
    fn event(
        &self,
        app: &mut App,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            app.toplevels.insert(
                toplevel.id(),
                Toplevel {
                    handle: toplevel,
                    app_id: String::new(),
                    activated: false,
                },
            );
        }
    }

    fn event_created_child(
        opcode: u16,
        qh: &QueueHandle<App>,
    ) -> std::sync::Arc<dyn wayland_client::backend::ObjectData> {
        assert_eq!(
            opcode,
            zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE
        );
        qh.make_data::<ZwlrForeignToplevelHandleV1, _>(TlData)
    }
}

impl Dispatch2<ZwlrForeignToplevelHandleV1, App> for TlData {
    fn event(
        &self,
        app: &mut App,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event;
        let id = handle.id();
        match event {
            Event::AppId { app_id } => {
                if let Some(t) = app.toplevels.get_mut(&id) {
                    t.app_id = app_id;
                }
            }
            Event::State { state } => {
                let activated = state.chunks_exact(4).any(|c| {
                    u32::from_ne_bytes([c[0], c[1], c[2], c[3]])
                        == zwlr_foreign_toplevel_handle_v1::State::Activated as u32
                });
                if let Some(t) = app.toplevels.get_mut(&id) {
                    t.activated = activated;
                }
            }
            Event::Done => app.draw_all(),
            Event::Closed => {
                if let Some(t) = app.toplevels.remove(&id) {
                    t.handle.destroy();
                }
                app.draw_all();
            }
            _ => {}
        }
    }
}

// --- workspaces --------------------------------------------------------------

struct WsData;

impl Dispatch2<ExtWorkspaceManagerV1, App> for WsData {
    fn event(
        &self,
        app: &mut App,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        use ext_workspace_manager_v1::Event;
        match event {
            Event::WorkspaceGroup { workspace_group } => {
                app.groups.push(Group {
                    handle: workspace_group,
                    ids: Vec::new(),
                    output: None,
                })
            }
            Event::Workspace { workspace } => app.workspaces.push(Workspace {
                handle: workspace,
                name: String::new(),
                coords: Vec::new(),
                active: false,
                urgent: false,
                can_deactivate: false,
            }),
            Event::Done => app.draw_all(),
            Event::Finished => app.ws_mgr = None,
            _ => {}
        }
    }

    fn event_created_child(
        opcode: u16,
        qh: &QueueHandle<App>,
    ) -> std::sync::Arc<dyn wayland_client::backend::ObjectData> {
        match opcode {
            ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => {
                qh.make_data::<ExtWorkspaceGroupHandleV1, _>(WsData)
            }
            ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => {
                qh.make_data::<ExtWorkspaceHandleV1, _>(WsData)
            }
            _ => panic!("ext-workspace: unexpected child opcode {opcode}"),
        }
    }
}

impl Dispatch2<ExtWorkspaceGroupHandleV1, App> for WsData {
    fn event(
        &self,
        app: &mut App,
        group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        use ext_workspace_group_handle_v1::Event;
        let Some(g) = app.groups.iter_mut().find(|g| &g.handle == group) else {
            return;
        };
        match event {
            Event::WorkspaceEnter { workspace } => g.ids.push(workspace.id()),
            Event::WorkspaceLeave { workspace } => g.ids.retain(|w| *w != workspace.id()),
            Event::OutputEnter { output } => g.output = Some(output),
            Event::OutputLeave { output } => {
                if g.output.as_ref() == Some(&output) {
                    g.output = None;
                }
            }
            Event::Removed => {
                group.destroy();
                app.groups.retain(|g| &g.handle != group);
            }
            _ => {}
        }
    }
}

impl Dispatch2<ExtWorkspaceHandleV1, App> for WsData {
    fn event(
        &self,
        app: &mut App,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        use ext_workspace_handle_v1::Event;
        let Some(w) = app.workspaces.iter_mut().find(|w| &w.handle == handle) else {
            return;
        };
        match event {
            Event::Name { name } => w.name = name,
            Event::Coordinates { coordinates } => {
                w.coords = coordinates
                    .chunks_exact(4)
                    .map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]))
                    .collect()
            }
            Event::State { state } => {
                let bits = match state {
                    wayland_client::WEnum::Value(v) => v.bits(),
                    wayland_client::WEnum::Unknown(u) => u,
                };
                w.active = bits & ext_workspace_handle_v1::State::Active.bits() != 0;
                w.urgent = bits & ext_workspace_handle_v1::State::Urgent.bits() != 0;
            }
            Event::Capabilities { capabilities } => {
                let bits = match capabilities {
                    wayland_client::WEnum::Value(v) => v.bits(),
                    wayland_client::WEnum::Unknown(u) => u,
                };
                w.can_deactivate = bits
                    & ext_workspace_handle_v1::WorkspaceCapabilities::Deactivate.bits()
                    != 0;
            }
            Event::Removed => {
                handle.destroy();
                app.workspaces.retain(|w| &w.handle != handle);
            }
            _ => {}
        }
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
            .arms
            .iter()
            .position(|a| a.layer.wl_surface() == surface)
        {
            self.arms[i].scale = factor.max(1);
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
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        if self.waiting_for_output {
            self.waiting_for_output = false;
            self.rebuild();
        }
    }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        // Output gone: rebuild now if another remains, else when one appears.
        self.arms.clear();
        if self.output_state.outputs().next().is_some() && !self.waiting_for_output {
            self.waiting_for_output = true;
            self.rebuild();
        } else {
            self.waiting_for_output = true;
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        cfg: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(i) = self.arms.iter().position(|a| &a.layer == layer) else {
            return;
        };
        let a = &mut self.arms[i];
        if cfg.new_size.0 > 0 && cfg.new_size.1 > 0 {
            a.size = cfg.new_size;
        }
        a.configured = true;
        self.waiting_for_output = false;
        self.draw(i);
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: wl_seat::WlSeat) {
        self.seat.get_or_insert(seat);
    }
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        cap: Capability,
    ) {
        self.seat.get_or_insert(seat.clone());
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
            let Some(ai) = self
                .arms
                .iter()
                .position(|a| a.layer.wl_surface() == &e.surface)
            else {
                continue;
            };
            let b = self.dock().block as i32;
            match e.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let h = self.arms[ai]
                        .hit(b, e.position.0, e.position.1)
                        .map(|i| (ai, i));
                    if h != self.hover {
                        let old = self.hover.map(|h| h.0);
                        self.hover = h;
                        self.draw(ai);
                        if let Some(o) = old.filter(|o| *o != ai) {
                            self.draw(o);
                        }
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if self.hover.take().is_some() {
                        self.draw(ai);
                    }
                }
                PointerEventKind::Press { button, .. } => self.click(ai, button, e.position),
                _ => {}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn here_list() {
        let ids = parse_here("1\tfoot\n0\tfirefox\n1\tos.entropy.app_killer\nbad line\n");
        assert_eq!(ids, ["foot", "os.entropy.app_killer"]);
    }

    #[test]
    fn dots_fill_first_and_stop_at_three() {
        assert_eq!(dots((0, 0)), Vec::<bool>::new());
        assert_eq!(dots((1, 1)), [true, false]);
        assert_eq!(dots((0, 2)), [false, false]);
        assert_eq!(dots((2, 5)), [true, true, false]);
    }
}
