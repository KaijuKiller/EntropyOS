//! The Entropy_OS desktop, as a Pinnacle config client.
//!
//! Pinnacle starts this binary (see pinnacle.toml) and it sets up everything
//! over Pinnacle's gRPC API: binds, layouts, tags, decorations and input.
//! Background services (notifications, wallpaper, idle, polkit) are systemd
//! user units shared with the niri fallback session, not started from here.

use std::sync::{Arc, Mutex};

use pinnacle_api::input::{self, Bind, Keysym, Mod, MouseButton};
use pinnacle_api::layout::generators::{
    Corner, Cycle, Dwindle, Fair, Floating, MasterSide, MasterStack,
};
use pinnacle_api::layout::{self, LayoutGenerator, LayoutNode, LayoutResponse};
use pinnacle_api::output;
use pinnacle_api::pinnacle::{self, Backend};
use pinnacle_api::process::Command;
use pinnacle_api::signal::{OutputSignal, TagSignal, WindowSignal};
use pinnacle_api::snowcap::{BindOverlay, ConfigCrashedMessage, FocusBorder, QuitPrompt};
use pinnacle_api::tag;
use pinnacle_api::util::{Axis, Batch, Direction};
use pinnacle_api::window::{self, DecorationMode};
use snowcap_api::widget::font::{Family, Font};

#[path = "../../../theme/generated/rust/palette.rs"]
mod palette;

use palette::{bg, red, ui};

const TERMINAL: &str = "ghostty";
/// Opens the step menu (entropy-stepmenu, through the entropy-menu wrapper).
const STEP_MENU: &str = "entropy-menu";
const LAUNCHER: &str = "fuzzel";
const LOCKER: &str = "swaylock";
const TITLEBAR_HEIGHT: u32 = 18;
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
    layouts(mod_key);
    tags(mod_key);
    input_devices();
    decorations();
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
        .on_press(spawn(TERMINAL))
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
            let mut prompt = QuitPrompt::new();
            prompt.background_color = sc(bg::SURFACE.with_alpha(0.95));
            prompt.border_color = sc(red::PRIMARY);
            prompt.border_thickness = ui::BORDER_WIDTH as f32;
            prompt.border_radius = ui::CORNER_RADIUS as f32;
            prompt.font = ui_font();
            prompt.show();
        })
        .group("Session")
        .description("Log out (asks first)");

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

fn media_binds() {
    let binds: [(Keysym, &'static str, &str); 10] = [
        (Keysym::XF86_AudioRaiseVolume, "wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+", "Volume up"),
        (Keysym::XF86_AudioLowerVolume, "wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-", "Volume down"),
        (Keysym::XF86_AudioMute, "wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle", "Mute"),
        (Keysym::XF86_AudioMicMute, "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle", "Mute microphone"),
        (Keysym::XF86_AudioPlay, "playerctl play-pause", "Play / pause"),
        (Keysym::XF86_AudioStop, "playerctl stop", "Stop"),
        (Keysym::XF86_AudioNext, "playerctl next", "Next track"),
        (Keysym::XF86_AudioPrev, "playerctl previous", "Previous track"),
        (Keysym::XF86_MonBrightnessUp, "brightnessctl --class=backlight set +10%", "Brightness up"),
        (Keysym::XF86_MonBrightnessDown, "brightnessctl --class=backlight set 10%-", "Brightness down"),
    ];
    for (key, script, desc) in binds {
        input::keybind(Mod::empty(), key)
            .on_press(shell(script))
            .allow_when_locked()
            .group("Media")
            .description(desc);
    }
}

fn layouts(mod_key: Mod) {
    fn boxed<'a, T: LayoutGenerator + Send + 'a>(g: T) -> Box<dyn LayoutGenerator + Send + 'a> {
        Box::new(g)
    }

    let gaps = ui::GAPS;
    let cycler = Arc::new(Mutex::new(Cycle::new([
        boxed(MasterStack {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        }),
        boxed(MasterStack {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            master_side: MasterSide::Right,
            ..Default::default()
        }),
        boxed(Dwindle {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        }),
        boxed(Fair {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        }),
        boxed(Fair {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            axis: Axis::Horizontal,
            ..Default::default()
        }),
        boxed(Corner {
            outer_gaps: gaps.into(),
            inner_gaps: gaps.into(),
            ..Default::default()
        }),
        boxed(Floating::default()),
    ])));

    let requester = layout::manage({
        let cycler = cycler.clone();
        move |args| {
            let Some(tag) = args.tags.first() else {
                return LayoutResponse {
                    root_node: LayoutNode::new(),
                    tree_id: 0,
                };
            };
            let mut cycler = cycler.lock().unwrap();
            cycler.set_current_tag(tag.clone());
            LayoutResponse {
                root_node: cycler.layout(args.window_count),
                tree_id: cycler.current_tree_id(),
            }
        }
    });

    for (key, forward, desc) in [
        (Keysym::period, true, "Next layout"),
        (Keysym::comma, false, "Previous layout"),
    ] {
        let cycler = cycler.clone();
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
                let mut cycler = cycler.lock().unwrap();
                if forward {
                    cycler.cycle_layout_forward(&tag);
                } else {
                    cycler.cycle_layout_backward(&tag);
                }
                drop(cycler);
                requester.request_layout_on_output(&op);
            })
            .group("Layout")
            .description(desc);
    }
}

/// Workspace names from Settings (`~/.config/entropy/workspaces`, one per
/// line, at most nine), else 1–9.
fn workspace_names() -> Vec<String> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    let mut names: Vec<String> = std::fs::read_to_string(dir.join("entropy/workspaces"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .take(TAG_KEYS.len())
        .collect();
    names.dedup();
    if names.is_empty() {
        names = TAG_KEYS.iter().map(|k| k.to_string()).collect();
    }
    names
}

fn tags(mod_key: Mod) {
    let names = workspace_names();
    let for_outputs = names.clone();
    output::for_each_output(move |output| {
        let mut tags = tag::add(output, for_outputs.iter());
        tags.next().unwrap().set_active(true);
    });

    for (key, name) in TAG_KEYS.into_iter().zip(names) {
        let n = key; // the workspace's number, for the bind descriptions
        let go = name.clone();
        input::keybind(mod_key, key)
            .on_press(move || {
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

/// NeXT-style frames: a thin border plus a titlebar, red when focused.
fn decorations() {
    fn decorate(win: &window::WindowHandle) {
        win.set_decoration_mode(DecorationMode::ServerSide);
        let mut border = FocusBorder::new_with_titlebar(win);
        border.thickness = ui::BORDER_WIDTH;
        border.titlebar_height = TITLEBAR_HEIGHT;
        border.focused_color = sc(red::PRIMARY);
        border.unfocused_color = sc(bg::LINE);
        let _ = border.decorate();
    }

    for win in window::get_all() {
        decorate(&win);
    }
    window::add_window_rule(|win| decorate(&win));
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
    output::connect_signal(OutputSignal::PointerEnter(Box::new(|output| {
        output.focus();
    })));
}

pinnacle_api::main!(config);
