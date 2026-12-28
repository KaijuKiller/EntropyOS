//! entropy-pad: controller shortcuts for the desktop (Settings › Controller).
//! Hold Guide and press another button: volume, workspaces, the on-screen
//! keyboard. Guide on its own does nothing here (it's Steam's and games').
//!
//! Runs as a user service. It steps aside while play_killer is open or the
//! shortcuts are off in Settings, closing
//! every controller so play_killer has them to itself, and comes back when
//! it closes. It lists connected controllers in `$XDG_RUNTIME_DIR/entropy/pads`
//! for Settings, and records a combination instead of running it when
//! Settings asks (see entropy_shell::controller).

use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use entropy_shell::ShellConfig;
use entropy_shell::controller::{
    Action, ControllerConfig, Layout, pads_file, record_file, recorded_file, runtime_dir,
};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad, GamepadType};
use sdl3::joystick::{ConnectionState, JoystickId, PowerLevel};

/// The stick counts as pushed past this, and as back once under the lower one.
const STICK_ON: i16 = 22000;
const STICK_OFF: i16 = 12000;
/// Holding a repeating shortcut (volume): first repeat, then every.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(120);

fn main() {
    if let Some(a) = std::env::args().nth(1) {
        eprintln!("usage: entropy-pad (a user service; settings in Settings › Controller) ({a}?)");
        std::process::exit(2);
    }
    let _ = std::fs::create_dir_all(runtime_dir());
    let mut cfg = Config::load();
    loop {
        // Off in Settings, or play_killer open: no controller is open here,
        // so each works exactly as it would without entropy-pad (a Steam
        // Controller's trackpad mouse included).
        if play_killer_open() || !cfg.c.enabled {
            write_pads(&[]);
            while play_killer_open() || !cfg.c.enabled {
                std::thread::sleep(Duration::from_secs(2));
                cfg.refresh();
            }
        }
        match Pads::new() {
            Ok(mut pads) => pads.run(&mut cfg),
            Err(e) => {
                eprintln!("entropy-pad: SDL: {e}");
                std::thread::sleep(Duration::from_secs(10));
            }
        }
    }
}

/// shell.toml's [controller], reloaded when the file changes.
struct Config {
    c: ControllerConfig,
    stamp: Option<SystemTime>,
}

impl Config {
    fn load() -> Self {
        Self {
            c: ShellConfig::load().controller,
            stamp: stamp(),
        }
    }

    fn refresh(&mut self) {
        let s = stamp();
        if s != self.stamp {
            *self = Self::load();
        }
    }
}

fn stamp() -> Option<SystemTime> {
    std::fs::metadata(entropy_shell::config::path())
        .and_then(|m| m.modified())
        .ok()
}

/// A process named play_killer is running (this user's or anyone's).
fn play_killer_open() -> bool {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return false;
    };
    dir.flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
            && std::fs::read_to_string(e.path().join("comm"))
                .is_ok_and(|c| c.trim_end() == "play_killer")
    })
}

fn fullscreen() -> bool {
    std::fs::read_to_string(runtime_dir().join("fullscreen")).is_ok_and(|s| s.trim() == "1")
}

fn layout_of(p: &Gamepad) -> Layout {
    let name = p.name().unwrap_or_default().to_lowercase();
    if name.contains("steam") || p.has_button(Button::LeftPaddle1) && p.touchpads_count() >= 2 {
        return Layout::Steam;
    }
    match p.real_type() {
        GamepadType::PS3 | GamepadType::PS4 | GamepadType::PS5 => Layout::PlayStation,
        _ => Layout::Other,
    }
}

/// The layout-neutral name of a button (entropy_shell::controller::BUTTONS).
fn button_name(b: Button) -> Option<&'static str> {
    Some(match b {
        Button::DPadUp => "up",
        Button::DPadDown => "down",
        Button::DPadLeft => "left",
        Button::DPadRight => "right",
        Button::South => "south",
        Button::East => "east",
        Button::West => "west",
        Button::North => "north",
        Button::LeftShoulder => "lb",
        Button::RightShoulder => "rb",
        Button::LeftStick => "l3",
        Button::RightStick => "r3",
        Button::Start => "start",
        Button::Back => "back",
        Button::Misc1 => "misc",
        Button::LeftPaddle1 => "l4",
        Button::RightPaddle1 => "r4",
        Button::LeftPaddle2 => "l5",
        Button::RightPaddle2 => "r5",
        // Dual-trackpad pads (Steam Controller, Deck) report the left pad's
        // click as Touchpad (as PlayStation pads do theirs) and the right
        // pad's as Misc2.
        Button::Touchpad => "touchpad",
        Button::Misc2 => "rpad",
        _ => return None,
    })
}

struct Pad {
    id: JoystickId,
    gp: Gamepad,
    layout: Layout,
    guide: bool,
    /// The left stick's direction while pushed: "up", "down", "left", "right".
    stick: Option<&'static str>,
    stick_x: i16,
    stick_y: i16,
    /// A repeating shortcut being held: its button, action and next run.
    held: Option<(&'static str, Action, Instant)>,
}

struct Pads {
    _sdl: sdl3::Sdl,
    sub: sdl3::GamepadSubsystem,
    pump: sdl3::EventPump,
    pads: Vec<Pad>,
}

impl Pads {
    fn new() -> Result<Self, String> {
        sdl3::hint::set("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
        sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
        // The Steam Controller's and Deck's back buttons come only through
        // SDL's own (HIDAPI) drivers.
        sdl3::hint::set("SDL_JOYSTICK_HIDAPI_STEAM", "1");
        sdl3::hint::set("SDL_JOYSTICK_HIDAPI_STEAMDECK", "1");
        let sdl = sdl3::init().map_err(|e| e.to_string())?;
        let sub = sdl.gamepad().map_err(|e| e.to_string())?;
        let pump = sdl.event_pump().map_err(|e| e.to_string())?;
        let mut me = Self {
            _sdl: sdl,
            sub,
            pump,
            pads: Vec::new(),
        };
        for id in me.sub.gamepads().unwrap_or_default() {
            me.add(id);
        }
        me.publish();
        Ok(me)
    }

    fn add(&mut self, id: JoystickId) {
        if self.pads.iter().any(|p| p.id == id) {
            return;
        }
        if let Ok(gp) = self.sub.open(id) {
            let layout = layout_of(&gp);
            eprintln!(
                "entropy-pad: {} ({})",
                gp.name().unwrap_or_default(),
                layout.id()
            );
            self.pads.push(Pad {
                id,
                gp,
                layout,
                guide: false,
                stick: None,
                stick_x: 0,
                stick_y: 0,
                held: None,
            });
        }
    }

    fn publish(&self) {
        let list: Vec<String> = self
            .pads
            .iter()
            .map(|p| {
                let conn = match p.gp.connection_state() {
                    Ok(ConnectionState::Wired) => "USB",
                    Ok(ConnectionState::Wireless) => "wireless",
                    _ => "",
                };
                let power = p.gp.power_info();
                let battery = match power.state {
                    PowerLevel::OnBattery | PowerLevel::Charging | PowerLevel::Charged
                        if power.percentage >= 0 =>
                    {
                        power.percentage.to_string()
                    }
                    _ => String::new(),
                };
                format!(
                    "{}\t{}\t{conn}\t{battery}",
                    p.gp.name().unwrap_or_default().replace(['\t', '\n'], " "),
                    p.layout.id()
                )
            })
            .collect();
        write_pads(&list);
    }

    /// Until play_killer opens.
    fn run(&mut self, cfg: &mut Config) {
        let mut last_check = Instant::now();
        let mut last_publish = Instant::now();
        loop {
            let wait = if self.pads.iter().any(|p| p.held.is_some()) {
                30
            } else {
                250
            };
            if let Some(ev) = self.pump.wait_event_timeout(Duration::from_millis(wait)) {
                self.event(ev, &cfg.c);
                let more: Vec<Event> = self.pump.poll_iter().collect();
                for ev in more {
                    self.event(ev, &cfg.c);
                }
            }
            let now = Instant::now();
            for p in &mut self.pads {
                if let Some((b, a, next)) = p.held
                    && now >= next
                {
                    run(a);
                    p.held = Some((b, a, now + REPEAT_EVERY));
                }
            }
            if now - last_check >= Duration::from_secs(2) {
                last_check = now;
                cfg.refresh();
                if !cfg.c.enabled {
                    eprintln!("entropy-pad: shortcuts turned off; letting go of the controllers");
                    return;
                }
                if play_killer_open() {
                    eprintln!("entropy-pad: play_killer is open; letting go of the controllers");
                    return;
                }
            }
            if now - last_publish >= Duration::from_secs(30) {
                last_publish = now;
                self.publish(); // battery
            }
        }
    }

    fn event(&mut self, ev: Event, cfg: &ControllerConfig) {
        match ev {
            Event::GamepadAdded { which, .. } => {
                self.add(which);
                self.publish();
            }
            Event::GamepadRemoved { which, .. } => {
                self.pads.retain(|p| p.id != which);
                self.publish();
            }
            Event::GamepadButtonDown { which, button, .. } => {
                let Some(p) = self.pads.iter_mut().find(|p| p.id == which) else {
                    return;
                };
                if button == Button::Guide {
                    p.guide = true;
                } else if p.guide
                    && let Some(name) = button_name(button)
                {
                    press(p, name, cfg);
                }
            }
            Event::GamepadButtonUp { which, button, .. } => {
                let Some(p) = self.pads.iter_mut().find(|p| p.id == which) else {
                    return;
                };
                if button == Button::Guide {
                    p.guide = false;
                    p.held = None;
                } else if let Some(name) = button_name(button) {
                    release(p, name);
                }
            }
            Event::GamepadAxisMotion {
                which, axis, value, ..
            } => {
                let Some(p) = self.pads.iter_mut().find(|p| p.id == which) else {
                    return;
                };
                match axis {
                    Axis::LeftX => p.stick_x = value,
                    Axis::LeftY => p.stick_y = value,
                    _ => return,
                }
                let dir = stick_dir(p.stick_x, p.stick_y, p.stick);
                if dir != p.stick {
                    if let Some(old) = p.stick {
                        release(p, old);
                    }
                    p.stick = dir;
                    if let Some(d) = dir
                        && p.guide
                    {
                        press(p, d, cfg);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The stick's direction, with some give so it doesn't flicker at the edge.
fn stick_dir(x: i16, y: i16, was: Option<&'static str>) -> Option<&'static str> {
    let (ax, ay) = (x.unsigned_abs(), y.unsigned_abs());
    let limit = |d| if was == Some(d) { STICK_OFF } else { STICK_ON } as u16;
    let (d, v) = if ay >= ax {
        (if y < 0 { "up" } else { "down" }, ay)
    } else {
        (if x < 0 { "left" } else { "right" }, ax)
    };
    (v >= limit(d)).then_some(d)
}

/// Guide + `name`: record it for Settings, or run its shortcut.
fn press(p: &mut Pad, name: &'static str, cfg: &ControllerConfig) {
    let record = record_file();
    if record.exists() {
        let _ = std::fs::write(recorded_file(), format!("{}\t{name}\n", p.layout.id()));
        let _ = std::fs::remove_file(record);
        let _ = p.gp.set_rumble(0x4000, 0x4000, 80);
        return;
    }
    if !cfg.enabled || (!cfg.in_fullscreen && fullscreen()) {
        return;
    }
    let Some(action) = cfg.action_for(p.layout, name) else {
        return;
    };
    run(action);
    if cfg.rumble {
        let _ = p.gp.set_rumble(0x3000, 0x3000, 60);
    }
    if action.repeats() {
        p.held = Some((name, action, Instant::now() + REPEAT_DELAY));
    }
}

fn release(p: &mut Pad, name: &str) {
    if p.held.is_some_and(|(b, _, _)| b == name) {
        p.held = None;
    }
}

fn run(a: Action) {
    let cmd = a.command();
    match Command::new(cmd[0]).args(&cmd[1..]).spawn() {
        // Reap it without waiting here.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("entropy-pad: {}: {e}", cmd[0]),
    }
}

fn write_pads(lines: &[String]) {
    let path = pads_file();
    let tmp = path.with_extension("tmp");
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick() {
        assert_eq!(stick_dir(0, -30000, None), Some("up"));
        assert_eq!(stick_dir(0, 30000, None), Some("down"));
        assert_eq!(stick_dir(-30000, 1000, None), Some("left"));
        // Between the two limits: stays pushed, but doesn't start.
        assert_eq!(stick_dir(0, 15000, Some("down")), Some("down"));
        assert_eq!(stick_dir(0, 15000, None), None);
        assert_eq!(stick_dir(0, 5000, Some("down")), None);
    }
}
