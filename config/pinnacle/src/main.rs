//! The Entropy_OS desktop, as a Pinnacle config client.
//!
//! Pinnacle starts this binary (see pinnacle.toml) and it sets up everything
//! over Pinnacle's gRPC API: binds, layouts, tags, decorations and input.
//! Background services (notifications, wallpaper, idle, polkit) are systemd
//! user units shared with the niri fallback session, not started from here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pinnacle_api::input::{self, Bind, Keysym, Mod, MouseButton};
use pinnacle_api::layout::generators::{
    Corner, Dwindle, Fair, Floating, MasterSide, MasterStack,
};
use pinnacle_api::layout::{self, LayoutGenerator, LayoutNode, LayoutResponse};
use pinnacle_api::output;
use pinnacle_api::pinnacle::{self, Backend};
use pinnacle_api::process::Command;
use pinnacle_api::signal::{OutputSignal, TagSignal, WindowSignal};
use pinnacle_api::snowcap::{BindOverlay, ConfigCrashedMessage, QuitPrompt};
use pinnacle_api::tag;
use pinnacle_api::util::{Axis, Batch, Direction};
use pinnacle_api::window;
use snowcap_api::widget::font::{Family, Font};

#[path = "../../../theme/generated/rust/palette.rs"]
mod palette;
mod frame;

use palette::{bg, red, ui};

/// The desktop's terminal: $ENTROPY_TERMINAL (entropy.terminal), else Ghostty.
fn terminal() -> String {
    std::env::var("ENTROPY_TERMINAL")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "ghostty".into())
}
/// Opens the step menu (entropy-stepmenu, through the entropy-menu wrapper).
const STEP_MENU: &str = "entropy-menu";
const LAUNCHER: &str = "fuzzel";
const LOCKER: &str = "swaylock";
/// Keys for workspaces 1–9, in order.
const TAG_KEYS: [char; 9] = ['1', '2', '3', '4', '5', '6', '7', '8', '9'];

/// Converts a palette color into a Snowcap widget color.
fn sc(c: palette::Color) -> snowcap_api::widget::Color {
    snowcap_api::widget::Color::rgba(c.r, c.g, c.b, c.a)
}

fn ui_font() -> Font {
    Font::new_with_family(Family::Name(ui::FONT_UI.into()))
}

fn spawn(cmd: &'static str) -> impl FnMut() + Send + 'static {
    move || {
        Command::new(cmd).spawn();
    }
}

fn shell(script: &'static str) -> impl FnMut() + Send + 'static {
    move || {
        Command::new("sh").args(["-c", script]).spawn();
    }
}

async fn config() {
    // Super on real hardware; Alt when nested in another compositor for testing.
    let mod_key = match pinnacle::backend() {
        Backend::Tty => Mod::SUPER,
        Backend::Window => Mod::ALT,
    };

    mouse_binds(mod_key);
    app_binds(mod_key);
    session_binds(mod_key);
    window_binds(mod_key);
    media_binds();
    workspaces(mod_key);
    input_devices();
    frame::start();
    focus_follows_mouse();
    publish_windows_on_change();

    if let Some(error) = pinnacle::take_last_error() {
        let mut msg = ConfigCrashedMessage::new(error);
        msg.background_color = sc(bg::SURFACE);
        msg.border_color = sc(red::BRIGHT);
        msg.border_thickness = ui::BORDER_WIDTH as f32;
        msg.border_radius = ui::CORNER_RADIUS as f32;
        msg.font = ui_font();
        msg.show();
    }
}

fn mouse_binds(mod_key: Mod) {
    // The step menu, opened where the pointer is.
    input::mousebind(mod_key, MouseButton::Right)
        .on_press(shell("entropy-menu --at-pointer"))
        .group("Mouse")
        .description("Open the step menu");

    input::mousebind(mod_key, MouseButton::Left)
        .on_press(|| window::begin_move(MouseButton::Left))
        .group("Mouse")
        .description("Move a window");

    input::mousebind(mod_key | Mod::SHIFT, MouseButton::Left)
        .on_press(|| window::begin_resize(MouseButton::Left))
        .group("Mouse")
        .description("Resize a window");
}

fn app_binds(mod_key: Mod) {
    input::keybind(mod_key, Keysym::space)
        .on_press(spawn(STEP_MENU))
        .group("Apps")
        .description("Open the step menu");

    input::keybind(mod_key, Keysym::Return)
        .on_press(|| {
            Command::new(terminal()).spawn();
        })
        .group("Apps")
        .description("Open a terminal");

    input::keybind(mod_key, 'd')
        .on_press(spawn(LAUNCHER))
        .group("Apps")
        .description("Open the app launcher");

    input::keybind(mod_key | Mod::CTRL, 'k')
        .on_press(shell("entropy-keyboard --toggle --desktop"))
        .group("Apps")
        .description("Show or hide the on-screen keyboard");

    input::keybind(Mod::empty(), Keysym::Print)
        .on_press(shell(r#"grim -g "$(slurp -d)" - | wl-copy --type image/png"#))
        .group("Apps")
        .description("Screenshot a region to the clipboard");

    input::keybind(Mod::SHIFT, Keysym::Print)
        .on_press(shell(
            r#"mkdir -p ~/Pictures/Screenshots && grim ~/Pictures/Screenshots/$(date +%F_%H-%M-%S).png"#,
        ))
        .group("Apps")
        .description("Screenshot the whole screen to ~/Pictures/Screenshots");
}

fn session_binds(mod_key: Mod) {
    input::keybind(mod_key, 's')
        .on_press(|| {
            let mut overlay = BindOverlay::new();
            overlay.background_color = sc(bg::SURFACE.with_alpha(0.95));
            overlay.border_color = sc(red::PRIMARY);
            overlay.border_thickness = ui::BORDER_WIDTH as f32;
            overlay.border_radius = ui::CORNER_RADIUS as f32;
            overlay.font = ui_font();
            overlay.show();
        })
        .group("Session")
        .description("Show all key bindings");

    input::keybind(mod_key, Keysym::Escape)
        .on_press(spawn(LOCKER))
        .group("Session")
        .description("Lock the screen");

    input::keybind(mod_key | Mod::SHIFT, 'q')
        .on_press(|| {
            // Asks first only when chosen in Settings › Step menu.
            if !compositor_setting("confirm_session").is_some_and(|v| v == "1") {
                pinnacle_api::pinnacle::quit();
                return;
            }
            let mut prompt = QuitPrompt::new();
            prompt.background_color = sc(bg::SURFACE.with_alpha(0.95));
            prompt.border_color = sc(red::PRIMARY);
            prompt.border_thickness = ui::BORDER_WIDTH as f32;
            prompt.border_radius = ui::CORNER_RADIUS as f32;
            prompt.font = ui_font();
            prompt.show();
        })
        .group("Session")
        .description("Log out");

    input::keybind(mod_key | Mod::CTRL | Mod::SHIFT, 'q')
        .set_as_quit()
        .group("Session")
        .description("Log out immediately");

    input::keybind(mod_key | Mod::CTRL, 'r')
        .set_as_reload_config()
        .group("Session")
        .description("Reload the desktop config");
}

fn window_binds(mod_key: Mod) {
    input::keybind(mod_key, 'q')
        .on_press(|| {
            if let Some(win) = window::get_focused() {
                win.close();
            }
        })
        .group("Window")
        .description("Close the focused window");

    input::keybind(mod_key, 'f')
        .on_press(|| {
            if let Some(win) = window::get_focused() {
                win.toggle_fullscreen();
                win.raise();
            }
        })
        .group("Window")
        .description("Toggle fullscreen");

    input::keybind(mod_key, 'm')
        .on_press(|| {
            if let Some(win) = window::get_focused() {
                win.toggle_maximized();
                win.raise();
            }
        })
        .group("Window")
        .description("Toggle maximized");

    input::keybind(mod_key | Mod::CTRL, Keysym::space)
        .on_press(|| {
            if let Some(win) = window::get_focused() {
                win.toggle_floating();
                win.raise();
            }
        })
        .group("Window")
        .description("Toggle floating");

    // Focus and swap by direction, with both vim keys and arrows.
    let directions = [
        ('h', Keysym::Left, Direction::Left, "left"),
        ('j', Keysym::Down, Direction::Down, "down"),
        ('k', Keysym::Up, Direction::Up, "up"),
        ('l', Keysym::Right, Direction::Right, "right"),
    ];
    for (letter, arrow, dir, name) in directions {
        for key in [Keysym::from_char(letter), arrow] {
            input::keybind(mod_key, key)
                .on_press(move || {
                    if let Some(target) = window::get_focused()
                        .and_then(|win| win.in_direction(dir).next())
                    {
                        target.set_focused(true);
                    }
                })
                .group("Window")
                .description(format!("Focus the window to the {name}"));

            input::keybind(mod_key | Mod::SHIFT, key)
                .on_press(move || {
                    if let Some(win) = window::get_focused()
                        && let Some(target) = win.in_direction(dir).next()
                    {
                        win.swap(&target);
                    }
                })
                .group("Window")
                .description(format!("Swap with the window to the {name}"));
        }
    }
}

/// Volume and brightness keys go through entropy-osd, which makes the
/// change and shows the Trinitron-style overlay.
fn media_binds() {
    let binds: [(Keysym, &'static str, &str); 10] = [
        (Keysym::XF86_AudioRaiseVolume, "entropy-osd volume up", "Volume up"),
        (Keysym::XF86_AudioLowerVolume, "entropy-osd volume down", "Volume down"),
        (Keysym::XF86_AudioMute, "entropy-osd volume mute", "Mute"),
        (Keysym::XF86_AudioMicMute, "entropy-osd mic mute", "Mute microphone"),
        (Keysym::XF86_AudioPlay, "playerctl play-pause", "Play / pause"),
        (Keysym::XF86_AudioStop, "playerctl stop", "Stop"),
        (Keysym::XF86_AudioNext, "playerctl next", "Next track"),
        (Keysym::XF86_AudioPrev, "playerctl previous", "Previous track"),
        (Keysym::XF86_MonBrightnessUp, "entropy-osd brightness up", "Brightness up"),
        (Keysym::XF86_MonBrightnessDown, "entropy-osd brightness down", "Brightness down"),
    ];
    for (key, script, desc) in binds {
        input::keybind(Mod::empty(), key)
            .on_press(shell(script))
            .allow_when_locked()
            .group("Media")
            .description(desc);
    }
}

/// The layouts, in the order Super+. cycles them, by the keys Settings and
/// the dock use (apps/shell/common/src/workspace.rs has the same list).
fn layout_list() -> Vec<(&'static str, &'static str, Box<dyn LayoutGenerator + Send>)> {
    fn boxed<T: LayoutGenerator + Send + 'static>(g: T) -> Box<dyn LayoutGenerator + Send> {
        Box::new(g)
    }
    let gaps = ui::GAPS;
    vec![
        ("master-left", "Master left", boxed(MasterStack {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        })),
        ("master-right", "Master right", boxed(MasterStack {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            master_side: MasterSide::Right,
            ..Default::default()
        })),
        ("dwindle", "Dwindle", boxed(Dwindle {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
        })),
        ("fair", "Fair", boxed(Fair {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        })),
        ("fair-rows", "Fair, rows", boxed(Fair {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            axis: Axis::Horizontal,
        })),
        ("corner", "Corner", boxed(Corner {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        })),
        ("floating", "Floating", boxed(Floating::default())),
    ]
}

/// Workspaces: each monitor has its own nine (tags), each with its own
/// layout. A workspace starts with the layout it had at the last logout, or
/// else its default from Settings.
struct Workspaces {
    layouts: Vec<(&'static str, &'static str, Box<dyn LayoutGenerator + Send>)>,
    /// Defaults from Settings, by workspace (0-based).
    defaults: Vec<usize>,
    /// Each tag's monitor and number (1-based).
    place: HashMap<tag::TagHandle, (String, usize)>,
    /// Each tag's layout, once set.
    current: HashMap<tag::TagHandle, usize>,
    /// Layouts by monitor and number, as remembered across logins.
    remembered: HashMap<(String, usize), usize>,
}

impl Workspaces {
    fn index(&self, key: &str) -> Option<usize> {
        self.layouts.iter().position(|l| l.0 == key)
    }

    fn layout_of(&mut self, tag: &tag::TagHandle) -> usize {
        if let Some(i) = self.current.get(tag) {
            return *i;
        }
        let i = match self.place.get(tag) {
            Some((out, n)) => self
                .remembered
                .get(&(out.clone(), *n))
                .or_else(|| self.defaults.get(n - 1))
                .copied()
                .unwrap_or(0),
            // Not placed yet: don't fix a layout for it.
            None => return 0,
        };
        self.current.insert(tag.clone(), i);
        i
    }

    fn cycle(&mut self, tag: &tag::TagHandle, forward: bool) -> &'static str {
        let n = self.layouts.len();
        let i = self.layout_of(tag);
        let i = if forward { (i + 1) % n } else { (i + n - 1) % n };
        self.current.insert(tag.clone(), i);
        if let Some(p) = self.place.get(tag) {
            self.remembered.insert(p.clone(), i);
        }
        self.remember();
        self.layouts[i].0
    }

    /// `$XDG_STATE_HOME/entropy/layouts`: `OUTPUT <TAB> N <TAB> KEY` lines.
    fn remembered_path() -> std::path::PathBuf {
        std::env::var_os("XDG_STATE_HOME")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".local/state"))
            .join("entropy/layouts")
    }

    fn load_remembered(&mut self) {
        let text = std::fs::read_to_string(Self::remembered_path()).unwrap_or_default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            if let [out, n, key] = f[..]
                && let (Ok(n), Some(i)) = (n.parse(), self.index(key))
            {
                self.remembered.insert((out.to_string(), n), i);
            }
        }
    }

    fn remember(&self) {
        let mut lines: Vec<String> = self
            .remembered
            .iter()
            .map(|((out, n), i)| format!("{out}\t{n}\t{}\n", self.layouts[*i].0))
            .collect();
        lines.sort();
        let path = Self::remembered_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, lines.concat());
    }
}

/// A `key=value` line of `~/.config/entropy/compositor`, which Settings
/// writes (read when needed, so a change applies at once).
fn compositor_setting(key: &str) -> Option<String> {
    let text = std::fs::read_to_string(compositor_file()).ok()?;
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().to_string())
}

fn home() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// `~/.config/entropy/compositor`, written by Settings.
fn compositor_file() -> std::path::PathBuf {
    config_dir().join("entropy/compositor")
}

/// `$XDG_CONFIG_HOME`, else `~/.config`.
fn config_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
}

/// Workspace names and default layouts from Settings
/// (`~/.config/entropy/workspaces`: `NAME <TAB> LAYOUT` lines, at most nine;
/// older files have names only), else 1–9.
fn workspace_settings() -> Vec<(String, String)> {
    let dir = config_dir();
    let mut list: Vec<(String, String)> = std::fs::read_to_string(dir.join("entropy/workspaces"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let name = f.next()?.trim().to_string();
            let layout = f.next().unwrap_or("").trim().to_string();
            (!name.is_empty()).then_some((name, layout))
        })
        .take(TAG_KEYS.len())
        .collect();
    list.dedup_by(|a, b| a.0 == b.0);
    if list.is_empty() {
        list = TAG_KEYS.iter().map(|k| (k.to_string(), String::new())).collect();
    }
    list
}

fn workspaces(mod_key: Mod) {
    let settings = workspace_settings();
    let names: Vec<String> = settings.iter().map(|s| s.0.clone()).collect();
    let mut ws = Workspaces {
        layouts: layout_list(),
        defaults: Vec::new(),
        place: HashMap::new(),
        current: HashMap::new(),
        remembered: HashMap::new(),
    };
    ws.defaults = settings.iter().map(|s| ws.index(&s.1).unwrap_or(0)).collect();
    ws.load_remembered();
    let ws = Arc::new(Mutex::new(ws));

    let requester = layout::manage({
        let ws = ws.clone();
        move |args| {
            let Some(tag) = args.tags.first() else {
                return LayoutResponse {
                    root_node: LayoutNode::new(),
                    tree_id: 0,
                };
            };
            let mut ws = ws.lock().unwrap();
            let i = ws.layout_of(tag);
            // A tree id per tag and layout, so Pinnacle animates a change.
            let tag_no = ws.place.get(tag).map(|p| p.1).unwrap_or(0) as u32;
            LayoutResponse {
                root_node: ws.layouts[i].2.layout(args.window_count),
                tree_id: 1 + (i as u32) + 16 * tag_no,
            }
        }
    });

    // Each monitor gets the nine; the first is shown.
    {
        let ws = ws.clone();
        let names = names.clone();
        let requester = requester.clone();
        output::for_each_output(move |output| {
            let out = output.name();
            let tags: Vec<tag::TagHandle> = tag::add(output, names.iter()).collect();
            {
                let mut ws = ws.lock().unwrap();
                for (n, t) in tags.iter().enumerate() {
                    ws.place.insert(t.clone(), (out.clone(), n + 1));
                    ws.current.remove(t);
                }
            }
            if let Some(first) = tags.first() {
                first.set_active(true);
            }
            requester.request_layout_on_output(output);
            publish_outputs(&ws);
        });
    }

    for (key, forward, desc) in [
        (Keysym::period, true, "Next layout"),
        (Keysym::comma, false, "Previous layout"),
    ] {
        let ws = ws.clone();
        let requester = requester.clone();
        input::keybind(mod_key, key)
            .on_press(move || {
                let Some(op) = output::get_focused() else { return };
                let Some(tag) = op
                    .tags()
                    .batch_find(|t| Box::pin(t.active_async()), |active| *active)
                else {
                    return;
                };
                let key = ws.lock().unwrap().cycle(&tag, forward);
                requester.request_layout_on_output(&op);
                // A moment's notice of which layout this is (entropy-notice).
                Command::new("entropy-notice").args(["--layout", key]).spawn();
                publish_outputs(&ws);
            })
            .group("Layout")
            .description(desc);
    }

    for (key, name) in TAG_KEYS.into_iter().zip(names) {
        let n = key; // the workspace's number, for the bind descriptions
        let go = name.clone();
        input::keybind(mod_key, key)
            .on_press(move || {
                // On the focused monitor: each has its own nine.
                if let Some(tag) = tag::get(&go) {
                    tag.switch_to();
                }
            })
            .group("Workspace")
            .description(format!("Go to workspace {n} ({name})"));

        let send = name.clone();
        input::keybind(mod_key | Mod::SHIFT, key)
            .on_press(move || {
                if let Some(tag) = tag::get(&send)
                    && let Some(win) = window::get_focused()
                {
                    win.move_to_tag(&tag);
                    publish_windows(None); // no signal for this one
                }
            })
            .group("Workspace")
            .description(format!("Move window to workspace {n}"));

        let also = name.clone();
        input::keybind(mod_key | Mod::CTRL, key)
            .on_press(move || {
                if let Some(tag) = tag::get(&also) {
                    tag.toggle_active();
                }
            })
            .group("Workspace")
            .description(format!("Also show workspace {n}"));
    }

    // Keep the outputs file current for the dock and the desktop.
    {
        let ws = ws.clone();
        tag::connect_signal(TagSignal::Active(Box::new(move |_, _| publish_outputs(&ws))));
    }
    {
        let ws = ws.clone();
        output::connect_signal(OutputSignal::PointerEnter(Box::new(move |output| {
            output.focus();
            publish_outputs(&ws);
        })));
    }
    {
        let ws = ws.clone();
        output::connect_signal(OutputSignal::Disconnect(Box::new(move |_| publish_outputs(&ws))));
    }
    publish_outputs(&ws);
}

/// Writes `$XDG_RUNTIME_DIR/entropy/outputs` in the background: per monitor
/// `NAME <TAB> FOCUSED <TAB> ACTIVE <TAB> LAYOUTS` (the format is described
/// in apps/shell/common/src/workspace.rs).
fn publish_outputs(ws: &Arc<Mutex<Workspaces>>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LATEST: AtomicU64 = AtomicU64::new(0);
    let generation = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    let ws = ws.clone();
    pinnacle_api::tokio::spawn(async move {
        let mut out = String::new();
        for op in output::get_all_async().await {
            let name = op.name();
            let focused = op.focused_async().await;
            let tags: Vec<tag::TagHandle> = op.tags_async().await.collect();
            let mut active = 0;
            for (i, t) in tags.iter().enumerate() {
                if t.active_async().await {
                    active = i + 1;
                    break;
                }
            }
            let keys: Vec<&str> = {
                let mut ws = ws.lock().unwrap();
                tags.iter()
                    .map(|t| {
                        let i = ws.layout_of(t);
                        ws.layouts[i].0
                    })
                    .collect()
            };
            out.push_str(&format!(
                "{}\t{}\t{active}\t{}\n",
                name.replace(['\t', '\n'], " "),
                focused as u8,
                keys.join(",")
            ));
        }
        if LATEST.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let dir = std::path::Path::new(&dir).join("entropy");
        let tmp = dir.join(format!("outputs.{generation}"));
        let ok = std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(&tmp, out).is_ok()
            && std::fs::rename(&tmp, dir.join("outputs")).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
        }
    });
}

fn input_devices() {
    input::set_xcursor_theme("Entropy");
    input::set_xcursor_size(24);
    input::set_repeat_rate(30, 300);

    input::libinput::for_each_device(|device| {
        if device.device_type().is_touchpad() {
            device.set_tap(true);
            device.set_natural_scroll(true);
            device.set_disable_while_typing(true);
        }
    });
}

/// Keeps `$XDG_RUNTIME_DIR/entropy/windows` up to date for the dock: one line
/// per window, `1<TAB>app id` when it is on a visible workspace, `0<TAB>app id`
/// when not. The dock fills the dots of the first and outlines the rest.
fn publish_windows_on_change() {
    window::connect_signal(WindowSignal::Created(Box::new(|_| publish_windows(None))));
    window::connect_signal(WindowSignal::Destroyed(Box::new(|win, _, _| {
        publish_windows(Some(win.clone()))
    })));
    window::connect_signal(WindowSignal::Focused(Box::new(|_| publish_windows(None))));
    tag::connect_signal(TagSignal::Active(Box::new(|_, _| publish_windows(None))));
    publish_windows(None);
    // Whether the focused window is full screen, for entropy-pad (controller
    // shortcuts can stay out of full-screen games).
    window::connect_signal(WindowSignal::Focused(Box::new(|_| publish_fullscreen())));
    window::connect_signal(WindowSignal::LayoutModeChanged(Box::new(|_, _| {
        publish_fullscreen()
    })));
    window::connect_signal(WindowSignal::Destroyed(Box::new(|_, _, _| publish_fullscreen())));
}

/// Writes `$XDG_RUNTIME_DIR/entropy/fullscreen`: 1 when the focused window
/// is full screen, else 0.
fn publish_fullscreen() {
    pinnacle_api::tokio::spawn(async move {
        let full = match window::get_focused_async().await {
            Some(w) => w.fullscreen_async().await,
            None => false,
        };
        let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let dir = std::path::Path::new(&dir).join("entropy");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("fullscreen"), if full { "1\n" } else { "0\n" });
    });
}

/// Writes the window list in the background. `gone` is a window that was
/// just closed and may still be listed.
fn publish_windows(gone: Option<window::WindowHandle>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LATEST: AtomicU64 = AtomicU64::new(0);
    let generation = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    pinnacle_api::tokio::spawn(async move {
        let mut out = String::new();
        for win in window::get_all_async().await {
            if gone.as_ref() == Some(&win) {
                continue;
            }
            let here = win.is_on_active_tag_async().await;
            let id = win.app_id_async().await.replace(['\t', '\n'], " ");
            out.push_str(&format!("{}\t{id}\n", here as u8));
        }
        // A newer list was asked for while this one was being made.
        if LATEST.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return };
        let dir = std::path::Path::new(&dir).join("entropy");
        let tmp = dir.join(format!("windows.{generation}"));
        let ok = std::fs::create_dir_all(&dir).is_ok()
            && std::fs::write(&tmp, out).is_ok()
            && std::fs::rename(&tmp, dir.join("windows")).is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
        }
    });
}

fn focus_follows_mouse() {
    window::connect_signal(WindowSignal::PointerEnter(Box::new(|win| {
        win.set_focused(true);
    })));
    // Monitors take focus as the pointer enters them (see workspaces()).
}

pinnacle_api::main!(config);
