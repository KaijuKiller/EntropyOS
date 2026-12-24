//! Settings › Displays: resolution, refresh rate, scale, rotation and
//! arrangement through wlr-output-management (`wlr-randr`), which Pinnacle and
//! niri both speak. ^S applies; a popup then reverts unless you keep it
//! within 15 seconds. Kept settings go to ~/.config/entropy/displays.toml,
//! applied at each login by `entropy-settings --apply-displays`.

use super::{Act, Key, out};
use crate::pages::{Field, NightField, Row, Tone};
use entropy_shell::config::NightLight;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub name: String,
    pub desc: String,
    pub enabled: bool,
    /// (width, height, refresh Hz)
    pub modes: Vec<(u32, u32, f64)>,
    pub w: u32,
    pub h: u32,
    pub refresh: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: String,
}

impl Output {
    /// Size on the desktop, after scale and rotation.
    pub fn logical(&self) -> (i32, i32) {
        let (w, h) = (
            (self.w as f64 / self.scale).round() as i32,
            (self.h as f64 / self.scale).round() as i32,
        );
        if matches!(
            self.transform.as_str(),
            "90" | "270" | "flipped-90" | "flipped-270"
        ) {
            (h, w)
        } else {
            (w, h)
        }
    }

    /// The fields Settings changes, to tell edits from the live state.
    fn key(&self) -> (bool, u32, u32, i64, i32, i32, i64, &str) {
        let (w, h, r) = if self.enabled {
            (self.w, self.h, (self.refresh * 10.0).round() as i64)
        } else {
            (0, 0, 0)
        };
        (
            self.enabled,
            w,
            h,
            r,
            self.x,
            self.y,
            (self.scale * 100.0).round() as i64,
            &self.transform,
        )
    }

    pub fn wlr_randr_args(&self) -> Vec<String> {
        let mut a = vec!["--output".to_string(), self.name.clone()];
        if !self.enabled {
            a.push("--off".into());
            return a;
        }
        a.extend([
            "--on".into(),
            "--mode".into(),
            format!("{}x{}@{:.3}Hz", self.w, self.h, self.refresh),
            "--pos".into(),
            format!("{},{}", self.x, self.y),
            "--scale".into(),
            format!("{}", self.scale),
            "--transform".into(),
            self.transform.clone(),
        ]);
        a
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// False when wlr-randr can't read the outputs (no Wayland session).
    pub available: bool,
    pub live: Vec<Output>,
    /// What the page is editing; applied with ^S.
    pub edit: Vec<Output>,
    pub sel: usize,
    /// The outputs as they were before the last ^S, for the revert.
    pub before: Vec<Output>,
}

impl State {
    pub fn dirty(&self) -> bool {
        self.live.len() == self.edit.len()
            && self
                .live
                .iter()
                .zip(&self.edit)
                .any(|(a, b)| a.key() != b.key())
    }
}

pub fn probe() -> State {
    let Some(json) = out("wlr-randr", &["--json"]) else {
        return State::default();
    };
    let live = parse(&json);
    State {
        available: !live.is_empty(),
        edit: live.clone(),
        live,
        sel: 0,
        before: Vec::new(),
    }
}

pub fn parse(json: &str) -> Vec<Output> {
    let Ok(serde_json::Value::Array(list)) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    list.iter()
        .map(|o| {
            let s = |k: &str| o[k].as_str().unwrap_or_default().to_string();
            let mut out = Output {
                name: s("name"),
                desc: [s("make"), s("model")].join(" ").trim().to_string(),
                enabled: o["enabled"].as_bool().unwrap_or(false),
                x: o["position"]["x"].as_i64().unwrap_or(0) as i32,
                y: o["position"]["y"].as_i64().unwrap_or(0) as i32,
                scale: o["scale"].as_f64().unwrap_or(1.0),
                transform: o["transform"].as_str().unwrap_or("normal").to_string(),
                ..Default::default()
            };
            if out.desc.is_empty() {
                out.desc = s("description");
            }
            for m in o["modes"].as_array().into_iter().flatten() {
                let (w, h, r) = (
                    m["width"].as_u64().unwrap_or(0) as u32,
                    m["height"].as_u64().unwrap_or(0) as u32,
                    m["refresh"].as_f64().unwrap_or(0.0),
                );
                out.modes.push((w, h, r));
                if m["current"].as_bool() == Some(true)
                    || (out.w == 0 && m["preferred"].as_bool() == Some(true))
                {
                    (out.w, out.h, out.refresh) = (w, h, r);
                }
            }
            if out.w == 0
                && let Some(&(w, h, r)) = out.modes.first()
            {
                (out.w, out.h, out.refresh) = (w, h, r);
            }
            out
        })
        .collect()
}

pub const SCALES: &[f64] = &[0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
pub const ROTATIONS: &[(&str, &str)] = &[
    ("normal", "None"),
    ("90", "90°"),
    ("180", "180°"),
    ("270", "270°"),
];

/// Resolutions, largest first, without repeats.
fn sizes(o: &Output) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = Vec::new();
    for &(w, h, _) in &o.modes {
        if !v.contains(&(w, h)) {
            v.push((w, h));
        }
    }
    v.sort_by_key(|s| std::cmp::Reverse(s.0 * s.1));
    v
}

fn rates(o: &Output) -> Vec<f64> {
    let mut v: Vec<f64> = o
        .modes
        .iter()
        .filter(|m| m.0 == o.w && m.1 == o.h)
        .map(|m| m.2)
        .collect();
    v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    v
}

/// Where `o` sits next to the other enabled outputs, for the Position row.
fn placements(st: &State, i: usize) -> Vec<(String, i32, i32)> {
    let mut out = Vec::new();
    let me = &st.edit[i];
    let (w, h) = me.logical();
    for (j, other) in st.edit.iter().enumerate() {
        if j == i || !other.enabled {
            continue;
        }
        let (ow, oh) = other.logical();
        out.push((format!("Right of {}", other.name), other.x + ow, other.y));
        out.push((format!("Left of {}", other.name), other.x - w, other.y));
        out.push((format!("Below {}", other.name), other.x, other.y + oh));
        out.push((format!("Above {}", other.name), other.x, other.y - h));
    }
    out
}

/// Moves everything so the top-left output starts at 0,0.
fn normalise(list: &mut [Output]) {
    let on: Vec<&Output> = list.iter().filter(|o| o.enabled).collect();
    let (mx, my) = (
        on.iter().map(|o| o.x).min().unwrap_or(0),
        on.iter().map(|o| o.y).min().unwrap_or(0),
    );
    for o in list.iter_mut() {
        o.x -= mx;
        o.y -= my;
    }
}

/// The arrangement drawn in boxes, the chosen output in `accent`.
#[allow(clippy::needless_range_loop)]
pub fn diagram(list: &[Output], sel: usize, width: usize) -> Vec<Vec<(String, Tone)>> {
    let on: Vec<(usize, &Output)> = list.iter().enumerate().filter(|(_, o)| o.enabled).collect();
    if on.is_empty() {
        return vec![vec![("   No display is on.".into(), Tone::Muted)]];
    }
    let x0 = on.iter().map(|(_, o)| o.x).min().unwrap();
    let y0 = on.iter().map(|(_, o)| o.y).min().unwrap();
    let x1 = on.iter().map(|(_, o)| o.x + o.logical().0).max().unwrap();
    let y1 = on.iter().map(|(_, o)| o.y + o.logical().1).max().unwrap();
    let sx = width as f64 / (x1 - x0).max(1) as f64;
    // Terminal cells are about twice as tall as wide.
    let sy = (sx / 2.0).min(9.0 / (y1 - y0).max(1) as f64);
    let rows = (((y1 - y0) as f64 * sy).round() as usize).clamp(3, 9);
    let mut grid = vec![vec![(' ', None::<usize>); width + 1]; rows + 1];
    for &(i, o) in &on {
        let (w, h) = o.logical();
        let c0 = ((o.x - x0) as f64 * sx).round() as usize;
        let c1 = (((o.x - x0 + w) as f64 * sx).round() as usize)
            .saturating_sub(1)
            .max(c0 + 4)
            .min(width);
        let r0 = ((o.y - y0) as f64 * sy).round() as usize;
        let r1 = (((o.y - y0 + h) as f64 * sy).round() as usize)
            .saturating_sub(1)
            .max(r0 + 2)
            .min(rows);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let ch = match (r == r0, r == r1, c == c0, c == c1) {
                    (true, _, true, _) => '┌',
                    (true, _, _, true) => '┐',
                    (_, true, true, _) => '└',
                    (_, true, _, true) => '┘',
                    (true, _, _, _) | (_, true, _, _) => '─',
                    (_, _, true, _) | (_, _, _, true) => '│',
                    _ => ' ',
                };
                grid[r][c] = (ch, Some(i));
            }
        }
        let labels = [format!("{} {}", i + 1, o.name), format!("{}×{}", o.w, o.h)];
        for (k, text) in labels.iter().enumerate() {
            let r = r0 + 1 + k;
            if r >= r1 {
                break;
            }
            for (n, ch) in text.chars().enumerate() {
                let c = c0 + 2 + n;
                if c >= c1 {
                    break;
                }
                grid[r][c] = (ch, Some(i));
            }
        }
    }
    grid.into_iter()
        .map(|row| {
            let mut spans: Vec<(String, Tone)> = vec![("   ".into(), Tone::Text)];
            for (ch, owner) in row {
                let tone = match owner {
                    Some(i) if i == sel => Tone::Accent,
                    Some(_) if ch.is_alphanumeric() || ch == '×' => Tone::Dim,
                    Some(_) => Tone::Line,
                    None => Tone::Text,
                };
                match spans.last_mut() {
                    Some((s, t)) if *t == tone => s.push(ch),
                    _ => spans.push((ch.to_string(), tone)),
                }
            }
            spans
        })
        .collect()
}

fn hz(r: f64) -> String {
    if r < 1.0 {
        return "Automatic".into();
    }
    if (r - r.round()).abs() < 0.05 {
        format!("{} Hz", r.round())
    } else {
        format!("{r:.2} Hz")
    }
}

pub fn rows(st: &Option<State>, night: &NightLight) -> Vec<Row> {
    let mut rows = vec![Row::Blank];
    match st {
        None => rows.push(Row::Note("Reading the displays…".into())),
        Some(st) if !st.available => {
            rows.push(Row::Head("DISPLAYS".into(), String::new()));
            rows.push(Row::Blank);
            rows.push(Row::Note(
                "Can't read the displays: Settings has to run inside the desktop.".into(),
            ));
        }
        Some(st) => {
            rows.push(Row::Head("ARRANGEMENT".into(), String::new()));
            rows.push(Row::Blank);
            for line in diagram(&st.edit, st.sel, 56) {
                rows.push(Row::Art(line));
            }
            rows.push(Row::Blank);
            rows.push(Row::Head("OUTPUTS".into(), "Enter edits this one".into()));
            rows.push(Row::Blank);
            for (i, o) in st.edit.iter().enumerate() {
                rows.push(Row::Item {
                    glyph: (i + 1).to_string(),
                    name: o.name.clone(),
                    kind: if o.enabled {
                        String::new()
                    } else {
                        "off".into()
                    },
                    note: if i == st.sel {
                        format!("{} · editing", o.desc)
                    } else {
                        o.desc.clone()
                    },
                    field: Field::Sys(format!("out:{i}")),
                });
            }
            if let Some(o) = st.edit.get(st.sel) {
                rows.push(Row::Blank);
                rows.push(Row::Head(o.name.clone(), "←→ change · ^S apply".into()));
                rows.push(Row::Blank);
                rows.push(Row::Check {
                    label: "Enabled".into(),
                    on: o.enabled,
                    field: Field::Sys("en".into()),
                });
                if o.enabled {
                    rows.push(Row::Choice {
                        label: "Resolution".into(),
                        value: format!("{} × {}", o.w, o.h),
                        field: Field::Sys("res".into()),
                    });
                    rows.push(Row::Choice {
                        label: "Refresh rate".into(),
                        value: hz(o.refresh),
                        field: Field::Sys("hz".into()),
                    });
                    rows.push(Row::Choice {
                        label: "Scale".into(),
                        value: format!("{}%", (o.scale * 100.0).round()),
                        field: Field::Sys("scale".into()),
                    });
                    let rot = ROTATIONS
                        .iter()
                        .find(|r| r.0 == o.transform)
                        .map_or(o.transform.as_str(), |r| r.1);
                    rows.push(Row::Choice {
                        label: "Rotation".into(),
                        value: rot.into(),
                        field: Field::Sys("rot".into()),
                    });
                    let places = placements(st, st.sel);
                    if !places.is_empty() {
                        let here = places
                            .iter()
                            .find(|p| p.1 == o.x && p.2 == o.y)
                            .map(|p| p.0.clone());
                        rows.push(Row::Choice {
                            label: "Position".into(),
                            value: here.unwrap_or_else(|| format!("{}, {}", o.x, o.y)),
                            field: Field::Sys("pos".into()),
                        });
                    }
                }
                if o.enabled {
                    let (w, h) = entropy_shell::screen_edges::get(&o.name);
                    rows.push(Row::Choice {
                        label: "Screen edges".into(),
                        value: format!(
                            "{} · Enter adjusts",
                            entropy_shell::screen_edges::describe(w, h)
                        ),
                        field: Field::Sys("edges".into()),
                    });
                }
                rows.push(Row::Note(if st.dirty() {
                    "Not applied yet: ^S applies, then you have 15 s to keep it.".into()
                } else {
                    "^S applies; if the screen goes wrong, it comes back in 15 s.".into()
                }));
            }
        }
    }
    rows.push(Row::Blank);
    rows.push(Row::Head("NIGHT LIGHT".into(), "^S apply".into()));
    rows.push(Row::Blank);
    rows.push(Row::Check {
        label: "Warmer colours in the evening".into(),
        on: night.enabled,
        field: Field::Night(NightField::Enabled),
    });
    rows.push(Row::Choice {
        label: "From".into(),
        value: night.from.clone(),
        field: Field::Night(NightField::From),
    });
    rows.push(Row::Choice {
        label: "Until".into(),
        value: night.until.clone(),
        field: Field::Night(NightField::Until),
    });
    rows.push(Row::Choice {
        label: "Warmth".into(),
        value: format!("{} K", night.warmth),
        field: Field::Night(NightField::Warmth),
    });
    rows.push(Row::Note(
        "Lower is warmer. Daytime colours are untouched.".into(),
    ));
    rows
}

pub fn cycle_night(n: &mut NightLight, f: NightField, dir: i32) {
    fn step<T: PartialEq + Clone>(all: &[T], cur: &T, dir: i32) -> T {
        let i = all.iter().position(|x| x == cur).unwrap_or(0) as i32;
        all[(i + dir).clamp(0, all.len() as i32 - 1) as usize].clone()
    }
    let times = |from: u32, to: u32| {
        (from..=to)
            .flat_map(|h| [format!("{h:02}:00"), format!("{h:02}:30")])
            .collect::<Vec<_>>()
    };
    match f {
        NightField::Enabled => n.enabled = !n.enabled,
        NightField::From => n.from = step(&times(17, 23), &n.from, dir),
        NightField::Until => n.until = step(&times(4, 10), &n.until, dir),
        NightField::Warmth => {
            n.warmth = step(&[2500, 3000, 3500, 4000, 4500, 5000, 5500], &n.warmth, dir)
        }
    }
}

/// ←→ / Enter on a Displays row: changes the edit, applied with ^S.
pub fn key(st: &mut Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    let dir = match k {
        Key::Left => -1,
        Key::Right => 1,
        _ => 0,
    };
    if let Some(i) = field
        .strip_prefix("out:")
        .and_then(|i| i.parse::<usize>().ok())
    {
        if k == Key::Enter && i < st.edit.len() {
            st.sel = i;
        }
        return Act::None;
    }
    let sel = st.sel;
    let places = placements(st, sel);
    let Some(o) = st.edit.get_mut(sel) else {
        return Act::None;
    };
    match (field, k) {
        // The picture smaller, for screens that cut off its edges (TVs):
        // the adjust screen covers this display until Enter or Esc.
        ("edges", Key::Enter) => {
            return Act::Run(vec!["entropy-edges".into(), o.name.clone()]);
        }
        ("en", Key::Enter) => {
            let others_on = st
                .live
                .iter()
                .enumerate()
                .any(|(j, x)| j != sel && x.enabled);
            if o.enabled && !others_on {
                return Act::Msg("That's the only display on; it stays on.".into());
            }
            o.enabled = !o.enabled;
        }
        ("res", _) if dir != 0 => {
            let s = sizes(o);
            let i = s.iter().position(|x| *x == (o.w, o.h)).unwrap_or(0) as i32;
            let (w, h) = s[(i - dir).clamp(0, s.len() as i32 - 1) as usize];
            (o.w, o.h) = (w, h);
            o.refresh = rates(o).first().copied().unwrap_or(o.refresh);
        }
        ("hz", _) if dir != 0 => {
            let r = rates(o);
            let i = r
                .iter()
                .position(|x| (x - o.refresh).abs() < 0.01)
                .unwrap_or(0) as i32;
            o.refresh = r[(i - dir).clamp(0, r.len() as i32 - 1) as usize];
        }
        ("scale", _) if dir != 0 => {
            let i = SCALES
                .iter()
                .position(|x| (x - o.scale).abs() < 0.01)
                .unwrap_or(1) as i32;
            o.scale = SCALES[(i + dir).clamp(0, SCALES.len() as i32 - 1) as usize];
        }
        ("rot", _) if dir != 0 => {
            let i = ROTATIONS
                .iter()
                .position(|r| r.0 == o.transform)
                .unwrap_or(0) as i32;
            o.transform = ROTATIONS[(i + dir).rem_euclid(ROTATIONS.len() as i32) as usize]
                .0
                .into();
        }
        ("pos", _) if dir != 0 && !places.is_empty() => {
            let i = places
                .iter()
                .position(|p| p.1 == o.x && p.2 == o.y)
                .map_or(-1, |i| i as i32);
            let n = (i + dir).rem_euclid(places.len() as i32) as usize;
            (o.x, o.y) = (places[n].1, places[n].2);
            normalise(&mut st.edit);
        }
        _ => {}
    }
    Act::None
}

/// Applies a list of outputs with wlr-randr.
pub fn apply(list: &[Output]) -> Result<(), String> {
    let mut args: Vec<String> = Vec::new();
    for o in list {
        args.extend(o.wlr_randr_args());
    }
    let r = std::process::Command::new("wlr-randr")
        .args(&args)
        .output()
        .map_err(|e| e.to_string())?;
    if r.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&r.stderr).trim().to_string())
    }
}

/// What ~/.config/entropy/displays.toml holds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Saved {
    #[serde(default)]
    pub output: Vec<SavedOutput>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct SavedOutput {
    pub name: String,
    pub enabled: bool,
    pub mode: String,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: String,
}

pub fn saved_path() -> std::path::PathBuf {
    entropy_shell::config::config_dir().join("displays.toml")
}

pub fn save(list: &[Output]) -> anyhow::Result<()> {
    let saved = Saved {
        output: list
            .iter()
            .map(|o| SavedOutput {
                name: o.name.clone(),
                enabled: o.enabled,
                mode: format!("{}x{}@{:.3}", o.w, o.h, o.refresh),
                x: o.x,
                y: o.y,
                scale: o.scale,
                transform: o.transform.clone(),
            })
            .collect(),
    };
    std::fs::create_dir_all(entropy_shell::config::config_dir())?;
    let text = format!(
        "# Displays, written by Settings › Displays; applied at login.\n\n{}",
        toml::to_string_pretty(&saved)?
    );
    entropy_shell::config::write_atomic(&saved_path(), &text)?;
    Ok(())
}

/// `entropy-settings --apply-displays`: the saved layout, for the outputs
/// that are connected now.
pub fn apply_saved() -> anyhow::Result<()> {
    let Ok(text) = std::fs::read_to_string(saved_path()) else {
        return Ok(());
    };
    let saved: Saved = toml::from_str(&text)?;
    let live = parse(&out("wlr-randr", &["--json"]).unwrap_or_default());
    let list: Vec<Output> = live
        .into_iter()
        .filter_map(|mut o| {
            let s = saved.output.iter().find(|s| s.name == o.name)?;
            o.enabled = s.enabled;
            if let Some((wh, r)) = s.mode.split_once('@')
                && let Some((w, h)) = wh.split_once('x')
            {
                (o.w, o.h, o.refresh) = (
                    w.parse().unwrap_or(o.w),
                    h.parse().unwrap_or(o.h),
                    r.parse().unwrap_or(o.refresh),
                );
            }
            (o.x, o.y, o.scale, o.transform) = (s.x, s.y, s.scale, s.transform.clone());
            Some(o)
        })
        .collect();
    if list.is_empty() || !list.iter().any(|o| o.enabled) {
        return Ok(());
    }
    apply(&list).map_err(|e| anyhow::anyhow!(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"[
      {"name": "DP-1", "make": "Dell", "model": "U2720Q", "enabled": true, "position": {"x": 0, "y": 0}, "scale": 1.5, "transform": "normal",
       "modes": [{"width": 3840, "height": 2160, "refresh": 60.0, "preferred": true, "current": true},
                 {"width": 3840, "height": 2160, "refresh": 30.0}, {"width": 1920, "height": 1080, "refresh": 60.0}]},
      {"name": "HDMI-A-1", "description": "LG", "enabled": true, "position": {"x": 2560, "y": 0}, "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60.0, "current": true}]}
    ]"#;

    #[test]
    fn reads_and_edits() {
        let live = parse(JSON);
        assert_eq!(live.len(), 2);
        assert_eq!(live[0].desc, "Dell U2720Q");
        assert_eq!(live[0].logical(), (2560, 1440));
        let mut st = Some(State {
            available: true,
            edit: live.clone(),
            live,
            sel: 0,
            before: vec![],
        });
        assert!(!st.as_ref().unwrap().dirty());
        key(&mut st, "hz", Key::Left);
        assert_eq!(st.as_ref().unwrap().edit[0].refresh, 30.0);
        assert!(st.as_ref().unwrap().dirty());
        // Screen edges: Enter opens the adjust screen on that display.
        match key(&mut st, "edges", Key::Enter) {
            Act::Run(argv) => assert_eq!(argv, ["entropy-edges", "DP-1"]),
            _ => panic!("edges should run entropy-edges"),
        }
        let s = st.as_ref().unwrap();
        let places = placements(s, 1);
        assert_eq!(places[0], ("Right of DP-1".into(), 2560, 0));
        assert!(
            s.edit[0]
                .wlr_randr_args()
                .contains(&"3840x2160@30.000Hz".to_string())
        );
    }

    #[test]
    fn draws_boxes() {
        let live = parse(JSON);
        let d = diagram(&live, 0, 40);
        let text: String = d[0].iter().map(|s| s.0.as_str()).collect();
        assert!(text.contains('┌'));
        assert!(d.iter().any(|row| {
            row.iter()
                .any(|s| s.0.contains("1 DP-1") && s.1 == Tone::Accent)
        }));
    }
}
