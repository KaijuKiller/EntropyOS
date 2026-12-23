//! entropy-osd: the volume and brightness overlay, in the style of an old
//! Trinitron TV: big pixel letters and a row of thin bars at the bottom of
//! the screen, no box, gone after two seconds.
//!
//!   entropy-osd volume up|down|mute
//!   entropy-osd mic mute
//!   entropy-osd brightness up|down
//!   entropy-osd show volume|mic|brightness     (only show, change nothing)
//!
//! The volume keys run it in both sessions: it makes the change (wpctl,
//! brightnessctl), then shows the new level. The title sits above the bars on
//! the left, the sound device's name on the right. Colours follow the theme:
//! lit bars and letters in the bright accent, unlit bars in the dim one, with
//! a dark edge so they read on any window. Clicks go through it, and a new
//! overlay replaces one still showing.

use std::{process::Command, time::Duration};

use anyhow::Context as _;
use entropy_shell::{Palette, palette::Rgb, render::Canvas};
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
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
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

/// How long it shows; ENTROPY_OSD_SHOW_MS changes it (the VM test, whose
/// screenshots can't be that quick).
fn show_for() -> Duration {
    std::env::var("ENTROPY_OSD_SHOW_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(Duration::from_secs(2), Duration::from_millis)
}
/// One pixel of the pixel font, in screen pixels.
const U: i32 = 4;
/// The dark edge round every lit pixel.
const EDGE: i32 = 2;
const BARS: i32 = 40;
/// A bar is one unit wide, with two units between bars.
const BAR_STEP: i32 = 3 * U;
const GLYPH_W: i32 = 6 * U; // 5 wide + 1 gap
const GLYPH_H: i32 = 7 * U;
const ROW_GAP: i32 = 3 * U;
/// Room after the bars for "100" or "MUTE".
const NUMBER_CHARS: i32 = 4;
const MARGIN_BOTTOM: i32 = 72;

/// What the overlay shows.
#[derive(Debug, Clone, PartialEq)]
struct Level {
    title: &'static str,
    /// The device, upper case, shortened to fit (may be empty).
    name: String,
    /// 0–100.
    percent: u32,
    muted: bool,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let what = match args.as_slice() {
        ["show", what] => *what,
        [what, action] => {
            act(what, action)?;
            *what
        }
        _ => {
            eprintln!(
                "usage: entropy-osd volume up|down|mute | mic mute | brightness up|down | show WHAT"
            );
            std::process::exit(2);
        }
    };
    let level = read(what)?;
    show(level)
}

fn run(cmd: &str, args: &[&str]) -> anyhow::Result<String> {
    let out = Command::new(cmd)
        .args(args)
        .output()
        .with_context(|| format!("running {cmd}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Makes the change the key asks for.
fn act(what: &str, action: &str) -> anyhow::Result<()> {
    const SINK: &str = "@DEFAULT_AUDIO_SINK@";
    const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
    match (what, action) {
        ("volume", "up") => {
            run("wpctl", &["set-mute", SINK, "0"])?;
            run("wpctl", &["set-volume", "-l", "1.0", SINK, "5%+"])?
        }
        ("volume", "down") => run("wpctl", &["set-volume", SINK, "5%-"])?,
        ("volume", "mute") => run("wpctl", &["set-mute", SINK, "toggle"])?,
        ("mic", "mute") => run("wpctl", &["set-mute", SOURCE, "toggle"])?,
        ("brightness", "up") => run("brightnessctl", &["--class=backlight", "set", "+10%"])?,
        ("brightness", "down") => run("brightnessctl", &["--class=backlight", "set", "10%-"])?,
        _ => anyhow::bail!("unknown: {what} {action}"),
    };
    Ok(())
}

/// Reads the level to show.
fn read(what: &str) -> anyhow::Result<Level> {
    match what {
        "volume" | "mic" => {
            let node = if what == "volume" {
                "@DEFAULT_AUDIO_SINK@"
            } else {
                "@DEFAULT_AUDIO_SOURCE@"
            };
            let (percent, muted) =
                parse_volume(&run("wpctl", &["get-volume", node])?).context("no sound device")?;
            let name = parse_description(&run("wpctl", &["inspect", node])?).unwrap_or_default();
            Ok(Level {
                title: if what == "volume" { "VOLUME" } else { "MIC" },
                name: shorten(&name),
                percent,
                muted,
            })
        }
        "brightness" => {
            let percent = parse_brightness(&run("brightnessctl", &["--class=backlight", "-m"])?)
                .context("no backlight")?;
            Ok(Level {
                title: "BRIGHT",
                name: String::new(),
                percent,
                muted: false,
            })
        }
        _ => anyhow::bail!("unknown: {what}"),
    }
}

/// `Volume: 0.45 [MUTED]` → (45, true)
fn parse_volume(s: &str) -> Option<(u32, bool)> {
    let v: f64 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some((((v * 100.0).round() as u32).min(100), s.contains("[MUTED]")))
}

/// `  * node.description = "Built-in Audio Analog Stereo"` → its value.
fn parse_description(s: &str) -> Option<String> {
    let line = s.lines().find(|l| {
        l.trim_start_matches([' ', '*'])
            .starts_with("node.description")
    })?;
    let v = line.split_once('=')?.1.trim();
    Some(v.trim_matches('"').to_string())
}

/// `intel_backlight,backlight,48000,50%,96000` → 50
fn parse_brightness(s: &str) -> Option<u32> {
    s.lines()
        .next()?
        .split(',')
        .nth(3)?
        .trim_end_matches('%')
        .parse()
        .ok()
}

/// The device name as the TV would print it: upper case, without the
/// "Analog Stereo" kind of tail, short enough for the row.
fn shorten(name: &str) -> String {
    let mut n = name.to_string();
    for tail in [
        " Analog Stereo",
        " Digital Stereo",
        " Analog Surround",
        " Stereo",
        " Mono",
    ] {
        if let Some(i) = n.find(tail) {
            n.truncate(i);
        }
    }
    let n: String = n
        .to_uppercase()
        .chars()
        .map(|c| if glyph(c).is_some() { c } else { ' ' })
        .collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let max = ((width() - EDGE * 2 + U) / GLYPH_W - 7) as usize; // the row less "VOLUME "
    n.chars().take(max).collect::<String>().trim_end().to_string()
}

fn width() -> i32 {
    EDGE * 2 + BARS * BAR_STEP + U + NUMBER_CHARS * GLYPH_W
}

fn height() -> i32 {
    EDGE * 2 + GLYPH_H * 2 + ROW_GAP
}

/// A 5×7 pixel font: the letters, digits and a little punctuation.
fn glyph(c: char) -> Option<[&'static str; 7]> {
    Some(match c {
        'A' => ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
        'B' => ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
        'C' => ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
        'D' => ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
        'E' => ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
        'F' => ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
        'G' => ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
        'H' => ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
        'I' => ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
        'J' => ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
        'K' => ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
        'L' => ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
        'M' => ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
        'N' => ["10001", "10001", "11001", "10101", "10011", "10001", "10001"],
        'O' => ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
        'P' => ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
        'Q' => ["01110", "10001", "10001", "10001", "10101", "10010", "01101"],
        'R' => ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
        'S' => ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
        'T' => ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
        'U' => ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
        'V' => ["10001", "10001", "10001", "10001", "10001", "01010", "00100"],
        'W' => ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
        'X' => ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
        'Y' => ["10001", "10001", "10001", "01010", "00100", "00100", "00100"],
        'Z' => ["11111", "00001", "00010", "00100", "01000", "10000", "11111"],
        '0' => ["01110", "10001", "10011", "10101", "11001", "10001", "01110"],
        '1' => ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
        '2' => ["01110", "10001", "00001", "00010", "00100", "01000", "11111"],
        '3' => ["11111", "00010", "00100", "00010", "00001", "10001", "01110"],
        '4' => ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
        '5' => ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
        '6' => ["00110", "01000", "10000", "11110", "10001", "10001", "01110"],
        '7' => ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
        '8' => ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
        '9' => ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
        ' ' => ["00000"; 7],
        '-' => ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
        '.' => ["00000", "00000", "00000", "00000", "00000", "01100", "01100"],
        '/' => ["00000", "00001", "00010", "00100", "01000", "10000", "00000"],
        '+' => ["00000", "00100", "00100", "11111", "00100", "00100", "00000"],
        '(' => ["00010", "00100", "01000", "01000", "01000", "00100", "00010"],
        ')' => ["01000", "00100", "00010", "00010", "00010", "00100", "01000"],
        ':' => ["00000", "01100", "01100", "00000", "01100", "01100", "00000"],
        _ => return None,
    })
}

/// The lit squares of the overlay, in units of `U` from the top left of the
/// drawing (inside the edge), each with whether it is lit or a dim bar.
fn cells(l: &Level) -> Vec<(i32, i32, i32, i32, bool)> {
    let mut out = Vec::new();
    let mut text = |s: &str, x0: i32, y0: i32| {
        for (i, c) in s.chars().enumerate() {
            let Some(g) = glyph(c) else { continue };
            for (r, row) in g.iter().enumerate() {
                for (k, b) in row.bytes().enumerate() {
                    if b == b'1' {
                        out.push((x0 + i as i32 * GLYPH_W + k as i32 * U, y0 + r as i32 * U, U, U, true));
                    }
                }
            }
        }
    };
    let inner = width() - EDGE * 2;
    text(l.title, 0, 0);
    let name_w = l.name.chars().count() as i32 * GLYPH_W - U;
    text(&l.name, inner - name_w, 0);
    let y = GLYPH_H + ROW_GAP;
    let number = if l.muted {
        "MUTE".to_string()
    } else {
        l.percent.to_string()
    };
    let num_w = number.chars().count() as i32 * GLYPH_W - U;
    text(&number, inner - num_w, y);
    let lit = if l.muted {
        0
    } else {
        ((l.percent as i32 * BARS) + 50) / 100
    };
    for i in 0..BARS {
        out.push((i * BAR_STEP, y, U, GLYPH_H, i < lit));
    }
    out
}

fn show(level: Level) -> anyhow::Result<()> {
    replace_previous();

    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).context("wl_compositor missing")?;
    let layer_shell = LayerShell::bind(&globals, &qh).context("wlr-layer-shell missing")?;
    let shm = Shm::bind(&globals, &qh).context("wl_shm missing")?;

    let size = (width(), height());
    let surface = compositor.create_surface(&qh);
    if let Ok(region) = Region::new(&compositor) {
        surface.set_input_region(Some(region.wl_region()));
    }
    let layer =
        layer_shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("entropy-osd"), None);
    layer.set_anchor(Anchor::BOTTOM);
    layer.set_margin(0, 0, MARGIN_BOTTOM, 0);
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
        level,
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
        .insert_source(Timer::from_duration(show_for()), |_, _, app| {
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
    Some(std::path::PathBuf::from(dir).join("entropy-osd.pid"))
}

/// Ends an overlay still showing, so the new one takes its place.
fn replace_previous() {
    let Some(p) = pidfile() else { return };
    if let Ok(raw) = std::fs::read_to_string(&p)
        && let Ok(raw) = raw.trim().parse::<i32>()
        && std::fs::read_to_string(format!("/proc/{raw}/comm"))
            .is_ok_and(|c| c.trim().starts_with("entropy-osd"))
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
    level: Level,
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
        cv.clear_transparent();
        let cells = cells(&self.level);
        // The dark edge first, then the pixels on top.
        for &(x, y, cw, ch, _) in &cells {
            cv.fill(x, y, cw + EDGE * 2, ch + EDGE * 2, edge_colour(&p));
        }
        for &(x, y, cw, ch, lit) in &cells {
            cv.fill(x + EDGE, y + EDGE, cw, ch, if lit { p.bright } else { p.dim });
        }
        let surface = self.layer.wl_surface();
        surface.damage_buffer(0, 0, w, h);
        buffer.attach_to(surface).ok();
        surface.commit();
    }
}

fn edge_colour(p: &Palette) -> Rgb {
    p.void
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wpctl_and_brightnessctl() {
        assert_eq!(parse_volume("Volume: 0.45\n"), Some((45, false)));
        assert_eq!(parse_volume("Volume: 1.00 [MUTED]\n"), Some((100, true)));
        let inspect = "id 52, type PipeWire:Interface:Node\n    media.class = \"Audio/Sink\"\n  * node.description = \"Built-in Audio Analog Stereo\"\n  * node.name = \"alsa_output.pci\"\n";
        assert_eq!(
            parse_description(inspect).as_deref(),
            Some("Built-in Audio Analog Stereo")
        );
        assert_eq!(parse_brightness("intel_backlight,backlight,48000,50%,96000\n"), Some(50));
    }

    #[test]
    fn names_fit_the_row() {
        assert_eq!(shorten("Built-in Audio Analog Stereo"), "BUILT-IN AUDIO");
        let long = shorten("Raptor Lake-P/U/H cAVS Speaker + Headphones");
        assert!(long.chars().count() as i32 <= width() / GLYPH_W - 7, "{long}");
        assert!(shorten("Kopfhörer").starts_with("KOPFH"));
    }

    #[test]
    fn everything_stays_inside() {
        for (percent, muted) in [(0, false), (18, false), (100, false), (40, true)] {
            let l = Level {
                title: "VOLUME",
                name: shorten("Built-in Audio Analog Stereo"),
                percent,
                muted,
            };
            let lit = cells(&l).iter().filter(|c| c.2 == U && c.3 == GLYPH_H && c.4).count();
            assert_eq!(lit as u32, if muted { 0 } else { (percent * BARS as u32 + 50) / 100 });
            for (x, y, w, h, _) in cells(&l) {
                assert!(x >= 0 && y >= 0, "{x},{y}");
                assert!(x + w + EDGE * 2 <= width() && y + h + EDGE * 2 <= height());
            }
        }
    }
}
