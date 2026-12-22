//! Window frames: a thin border and, unless turned off in Settings, a
//! titlebar with square maximise and close buttons.
//!
//! Pinnacle's own `FocusBorder` draws round buttons, so the frame is drawn
//! here as a Snowcap decoration. Its look comes from `titlebar*` lines in
//! `~/.config/entropy/compositor`, which Settings writes with the colours of
//! the chosen preset in the current theme; without them it is the Dark
//! preset in Entropy red. A change to the file restyles every open window
//! within a second.

use std::sync::{Arc, Mutex, OnceLock};

use pinnacle_api::signal::WindowSignal;
use pinnacle_api::window::{self, DecorationMode, WindowHandle};
use snowcap_api::decoration::{Bounds, DecorationHandle};
use snowcap_api::widget::{
    Alignment, Border, Color, Length, Padding, Program, Radius, WidgetDef,
    button::{self, Button, Styles},
    column::Column,
    container::{self, Container},
    image::{Filter, Handle, Image},
    input_region::InputRegion,
    row::Row,
    text::{self, Text},
};

use crate::palette::{bg, fg, red, ui};

const TITLEBAR_HEIGHT: u32 = 18;
/// Button glyphs are drawn at this size and shown at 10 px, so they stay
/// sharp at 2× scale.
const GLYPH: usize = 20;

/// Colours of one state of the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Colours {
    bar: Color,
    text: Color,
    edge: Color,
}

/// How frames look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    titlebar: bool,
    focused: Colours,
    unfocused: Colours,
    /// The close button's fill on the focused window, and on hover.
    close: Color,
    close_hover: Color,
    /// Fill of a hovered button.
    hover: Color,
}

fn sc(c: crate::palette::Color) -> Color {
    Color::rgba(c.r, c.g, c.b, c.a)
}

fn hex(s: &str) -> Option<Color> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    let c = |shift: u32| ((v >> shift) & 0xff) as f32 / 255.0;
    Some(Color::rgb(c(16), c(8), c(0)))
}

impl Default for Look {
    /// The Dark preset in Entropy red.
    fn default() -> Self {
        Self {
            titlebar: true,
            focused: Colours {
                bar: sc(bg::SURFACE),
                text: sc(fg::PRIMARY),
                edge: sc(red::PRIMARY),
            },
            unfocused: Colours {
                bar: sc(bg::BASE),
                text: sc(fg::MUTED),
                edge: sc(red::DIM),
            },
            close: sc(red::PRIMARY),
            close_hover: sc(red::BRIGHT),
            hover: sc(bg::RAISED),
        }
    }
}

impl Look {
    /// Reads the `titlebar*` lines of the compositor settings text; missing
    /// or unreadable values keep the default.
    pub fn parse(text: &str) -> Self {
        let mut look = Self::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let (k, v) = (k.trim(), v.trim());
            if k == "titlebar" {
                look.titlebar = v != "off";
                continue;
            }
            let Some(c) = hex(v) else { continue };
            match k {
                "titlebar_focused_bar" => look.focused.bar = c,
                "titlebar_focused_text" => look.focused.text = c,
                "titlebar_focused_edge" => look.focused.edge = c,
                "titlebar_unfocused_bar" => look.unfocused.bar = c,
                "titlebar_unfocused_text" => look.unfocused.text = c,
                "titlebar_unfocused_edge" => look.unfocused.edge = c,
                "titlebar_close" => look.close = c,
                "titlebar_close_hover" => look.close_hover = c,
                "titlebar_hover" => look.hover = c,
                _ => {}
            }
        }
        look
    }

    fn load() -> Self {
        Self::parse(&std::fs::read_to_string(crate::compositor_file()).unwrap_or_default())
    }

    fn bounds(&self) -> Bounds {
        let t = ui::BORDER_WIDTH;
        Bounds {
            left: t,
            right: t,
            top: if self.titlebar { t * 2 + TITLEBAR_HEIGHT } else { t },
            bottom: t,
        }
    }
}

#[derive(Clone)]
pub enum FrameMsg {
    Focused(bool),
    Title(String),
    Restyle(Look),
    Maximize,
    Close,
}

struct Frame {
    window: WindowHandle,
    focused: bool,
    title: String,
    look: Look,
}

/// A square glyph, `GLYPH` pixels across, in `colour` on clear.
fn glyph(colour: Color, on: impl Fn(usize, usize) -> bool) -> Handle {
    let px = |v: f32| (v * 255.0).round() as u8;
    let mut bytes = Vec::with_capacity(GLYPH * GLYPH * 4);
    for y in 0..GLYPH {
        for x in 0..GLYPH {
            if on(x, y) {
                bytes.extend([px(colour.red), px(colour.green), px(colour.blue), 255]);
            } else {
                bytes.extend([0, 0, 0, 0]);
            }
        }
    }
    Handle::Rgba {
        width: GLYPH as u32,
        height: GLYPH as u32,
        bytes,
    }
}

/// A square outline, three pixels thick, heavier along the top.
fn maximize_glyph(colour: Color) -> Handle {
    glyph(colour, |x, y| {
        let (lo, hi) = (2, GLYPH - 3);
        (lo..=hi).contains(&x)
            && (lo..=hi).contains(&y)
            && (x < lo + 3 || x > hi - 3 || y < lo + 5 || y > hi - 3)
    })
}

/// A cross, three pixels thick.
fn close_glyph(colour: Color) -> Handle {
    glyph(colour, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let (lo, hi) = (3, GLYPH as i32 - 4);
        (lo..=hi).contains(&x)
            && (lo..=hi).contains(&y)
            && ((x - y).abs() <= 1 || (x + y - (GLYPH as i32 - 1)).abs() <= 1)
    })
}

fn square(c: Color) -> button::Style {
    button::Style::new().background_color(c).border(Border {
        color: None,
        width: None,
        radius: Some(Radius::default()),
    })
}

impl Program for Frame {
    type Message = FrameMsg;

    fn update(&mut self, msg: FrameMsg) {
        match msg {
            FrameMsg::Focused(f) => self.focused = f,
            FrameMsg::Title(t) => self.title = t,
            FrameMsg::Restyle(look) => self.look = look,
            FrameMsg::Maximize => self.window.toggle_maximized(),
            FrameMsg::Close => self.window.close(),
        }
    }

    fn view(&self) -> WidgetDef<FrameMsg> {
        let look = &self.look;
        let c = if self.focused { look.focused } else { look.unfocused };
        let t = ui::BORDER_WIDTH as f32;
        let h = TITLEBAR_HEIGHT as f32;
        let mut column = Column::new();

        if look.titlebar {
            let button = |icon: Handle, rest: Color, hover: Color, msg: FrameMsg| {
                Button::new(
                    Image::new(icon)
                        .filter(Filter::Linear)
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .width(Length::Fixed(h))
                .height(Length::Fixed(h))
                .padding(Padding::from(4.0))
                .style(Styles {
                    active: Some(square(rest)),
                    hovered: Some(square(hover)),
                    pressed: Some(square(hover)),
                    disabled: None,
                })
                .on_press(msg)
            };
            let (close_rest, close_icon) = if self.focused {
                (look.close, Color::rgb(1.0, 1.0, 1.0))
            } else {
                (c.bar, c.text)
            };
            let titlebar = Container::new(
                Row::new_with_children([
                    Text::new(&self.title)
                        .style(text::Style {
                            color: Some(c.text),
                            pixels: Some(12.0),
                            font: Some(crate::ui_font()),
                        })
                        .vertical_alignment(Alignment::Center)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                    button(maximize_glyph(c.text), c.bar, look.hover, FrameMsg::Maximize).into(),
                    button(close_glyph(close_icon), close_rest, look.close_hover, FrameMsg::Close)
                        .into(),
                ])
                .item_alignment(Alignment::Center)
                .padding(Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 6.0,
                })
                .width(Length::Fill)
                .height(Length::Fixed(h)),
            )
            .width(Length::Fill)
            .height(Length::Fixed(h))
            .style(container::Style::new().background_color(c.bar));
            // The line between the titlebar and the window.
            let line = Container::new(Row::new())
                .width(Length::Fill)
                .height(Length::Fixed(t))
                .style(container::Style::new().background_color(c.edge));
            column = column.push(titlebar).push(line);
        }

        // The window itself shows through; clicks go to it.
        column = column.push(
            InputRegion::new(false, Row::new())
                .width(Length::Fill)
                .height(Length::Fill),
        );

        Container::new(column.width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from(t))
            .style(
                container::Style::new()
                    .background_color(Color::rgba(0.0, 0.0, 0.0, 0.0))
                    .border(Border {
                        color: Some(c.edge),
                        width: Some(t),
                        radius: Some(Radius::default()),
                    }),
            )
            .into()
    }
}

type Frames = Arc<Mutex<Vec<(WindowHandle, DecorationHandle<FrameMsg>)>>>;

fn frames() -> &'static Frames {
    static FRAMES: OnceLock<Frames> = OnceLock::new();
    FRAMES.get_or_init(Default::default)
}

fn current() -> &'static Mutex<Look> {
    static LOOK: OnceLock<Mutex<Look>> = OnceLock::new();
    LOOK.get_or_init(|| Mutex::new(Look::load()))
}

fn decorate(win: &WindowHandle) {
    win.set_decoration_mode(DecorationMode::ServerSide);
    let look = *current().lock().unwrap();
    let frame = Frame {
        window: win.clone(),
        focused: win.focused(),
        title: win.title(),
        look,
    };
    let id = win.foreign_toplevel_list_identifier().unwrap_or_default();
    match snowcap_api::decoration::new_widget(frame, id, look.bounds(), look.bounds(), 20) {
        Ok(handle) => frames().lock().unwrap().push((win.clone(), handle)),
        Err(e) => eprintln!("entropy: could not frame a window: {e:?}"),
    }
}

/// Frames every window, now and as they open, and keeps the frames in step
/// with focus, titles and Settings.
pub fn start() {
    for win in window::get_all() {
        decorate(&win);
    }
    window::add_window_rule(|win| decorate(&win));

    window::connect_signal(WindowSignal::Focused(Box::new(|focused| {
        for (win, handle) in frames().lock().unwrap().iter() {
            handle.send_message(FrameMsg::Focused(win == focused));
        }
    })));
    window::connect_signal(WindowSignal::TitleChanged(Box::new(|win, title| {
        for (w, handle) in frames().lock().unwrap().iter() {
            if w == win {
                handle.send_message(FrameMsg::Title(title.to_string()));
            }
        }
    })));
    window::connect_signal(WindowSignal::Destroyed(Box::new(|win, _, _| {
        frames().lock().unwrap().retain(|(w, _)| w != win);
    })));

    // Settings writes the file; restyle open windows when it changes.
    let runtime = pinnacle_api::tokio::runtime::Handle::current();
    std::thread::spawn(move || {
        let stamp = || {
            std::fs::metadata(crate::compositor_file())
                .and_then(|m| m.modified())
                .ok()
        };
        let mut last = stamp();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = stamp();
            if now == last {
                continue;
            }
            last = now;
            let look = Look::load();
            let old = std::mem::replace(&mut *current().lock().unwrap(), look);
            if old == look {
                continue;
            }
            runtime.spawn(async move {
                let list: Vec<_> = frames()
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(_, h)| h.clone())
                    .collect();
                for handle in list {
                    if old.titlebar != look.titlebar {
                        handle.set_bounds(look.bounds());
                        handle.set_extents(look.bounds());
                    }
                    handle.send_message(FrameMsg::Restyle(look));
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_settings() {
        let look = Look::parse(
            "confirm_session=0\ntitlebar=off\ntitlebar_focused_bar=#ff0000\ntitlebar_close=nope\n",
        );
        assert!(!look.titlebar);
        assert_eq!(look.focused.bar, Color::rgb(1.0, 0.0, 0.0));
        assert_eq!(look.close, Look::default().close);
        assert!(Look::parse("").titlebar);
        assert_eq!(look.bounds().top, ui::BORDER_WIDTH);
        assert_eq!(
            Look::default().bounds().top,
            ui::BORDER_WIDTH * 2 + TITLEBAR_HEIGHT
        );
    }

    #[test]
    fn glyphs_are_square_and_filled() {
        let white = Color::rgb(1.0, 1.0, 1.0);
        for h in [maximize_glyph(white), close_glyph(white)] {
            let Handle::Rgba { width, height, bytes } = h else {
                panic!()
            };
            assert_eq!((width, height, bytes.len()), (20, 20, 20 * 20 * 4));
            assert!(bytes.chunks(4).filter(|p| p[3] == 255).count() > 40);
        }
    }
}
