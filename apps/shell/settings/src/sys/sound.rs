//! Settings › Sound: outputs, inputs and the apps playing, through PipeWire
//! (`pw-dump` to read, `wpctl` to change).

use super::{Act, Key, out};
use crate::pages::{Field, Row};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub id: u32,
    pub name: String,
    pub label: String,
    pub volume: u32,
    pub muted: bool,
    pub default: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// False when PipeWire isn't running or wpctl is missing.
    pub available: bool,
    pub outputs: Vec<Node>,
    pub inputs: Vec<Node>,
    pub apps: Vec<Node>,
}

pub fn probe() -> State {
    let Some(dump) = out("pw-dump", &[]) else {
        return State::default();
    };
    let mut st = parse(&dump);
    for n in st
        .outputs
        .iter_mut()
        .chain(st.inputs.iter_mut())
        .chain(st.apps.iter_mut())
    {
        if let Some(v) = out("wpctl", &["get-volume", &n.id.to_string()]) {
            (n.volume, n.muted) = parse_volume(&v);
        }
    }
    st
}

/// "Volume: 0.60 [MUTED]" → (60, true).
pub fn parse_volume(s: &str) -> (u32, bool) {
    let v = s
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0);
    ((v * 100.0).round() as u32, s.contains("[MUTED]"))
}

/// Reads `pw-dump`'s JSON: sinks, sources, playback streams and the defaults.
pub fn parse(dump: &str) -> State {
    let Ok(serde_json::Value::Array(objs)) = serde_json::from_str::<serde_json::Value>(dump) else {
        return State::default();
    };
    let mut default_sink = String::new();
    let mut default_source = String::new();
    for o in &objs {
        if o["type"] == "PipeWire:Interface:Metadata" && o["props"]["metadata.name"] == "default" {
            for m in o["metadata"].as_array().into_iter().flatten() {
                let name = m["value"]["name"].as_str().unwrap_or_default().to_string();
                match m["key"].as_str() {
                    Some("default.audio.sink") => default_sink = name,
                    Some("default.audio.source") => default_source = name,
                    _ => {}
                }
            }
        }
    }
    let mut st = State {
        available: true,
        ..Default::default()
    };
    for o in &objs {
        if o["type"] != "PipeWire:Interface:Node" {
            continue;
        }
        let p = &o["info"]["props"];
        let s = |k: &str| p[k].as_str().unwrap_or_default().to_string();
        let id = o["id"].as_u64().unwrap_or(0) as u32;
        let name = s("node.name");
        let mut node = Node {
            id,
            label: s("node.description"),
            name,
            ..Default::default()
        };
        if node.label.is_empty() {
            node.label = s("node.nick");
        }
        match p["media.class"].as_str() {
            Some("Audio/Sink") => {
                node.default = node.name == default_sink;
                st.outputs.push(node);
            }
            Some("Audio/Source") => {
                node.default = node.name == default_source;
                st.inputs.push(node);
            }
            Some("Stream/Output/Audio") => {
                node.label = [s("application.name"), s("media.name")]
                    .into_iter()
                    .find(|x| !x.is_empty())
                    .unwrap_or(node.label);
                st.apps.push(node);
            }
            _ => {}
        }
    }
    st
}

fn device_rows(rows: &mut Vec<Row>, nodes: &[Node], kind: &str, none: &str) {
    if nodes.is_empty() {
        rows.push(Row::Note(none.into()));
        return;
    }
    for n in nodes {
        rows.push(Row::Item {
            glyph: if n.default {
                "●".into()
            } else {
                String::new()
            },
            name: n.label.clone(),
            kind: String::new(),
            note: if n.default {
                "in use".into()
            } else {
                String::new()
            },
            field: Field::Sys(format!("{kind}:{}", n.id)),
        });
    }
    if let Some(d) = nodes.iter().find(|n| n.default) {
        rows.push(Row::Meter {
            label: "Volume".into(),
            pct: d.volume,
            muted: d.muted,
            field: Field::Sys(format!("vol:{}", d.id)),
        });
        rows.push(Row::Check {
            label: "Mute".into(),
            on: d.muted,
            field: Field::Sys(format!("mute:{}", d.id)),
        });
    }
}

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![Row::Blank];
    let Some(st) = st else {
        rows.push(Row::Note("Reading the sound devices…".into()));
        return rows;
    };
    if !st.available {
        rows.push(Row::Head("SOUND".into(), String::new()));
        rows.push(Row::Blank);
        rows.push(Row::Note(
            "PipeWire isn't running, so there is no sound to set.".into(),
        ));
        return rows;
    }
    rows.push(Row::Head(
        "OUTPUT".into(),
        "Enter makes it the default · ←→ volume".into(),
    ));
    rows.push(Row::Blank);
    device_rows(
        &mut rows,
        &st.outputs,
        "sink",
        "No speakers or headphones found.",
    );
    rows.push(Row::Blank);
    rows.push(Row::Head("INPUT".into(), String::new()));
    rows.push(Row::Blank);
    device_rows(&mut rows, &st.inputs, "source", "No microphone found.");
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "APPLICATIONS".into(),
        "playing now · ←→ volume · m mute".into(),
    ));
    rows.push(Row::Blank);
    if st.apps.is_empty() {
        rows.push(Row::Note("Nothing is playing.".into()));
    }
    for a in &st.apps {
        rows.push(Row::Meter {
            label: a.label.clone(),
            pct: a.volume,
            muted: a.muted,
            field: Field::Sys(format!("vol:{}", a.id)),
        });
    }
    rows.push(Row::Blank);
    rows.push(Row::Note("Changes take effect at once.".into()));
    rows
}

pub fn key(field: &str, k: Key) -> Act {
    let Some((kind, id)) = field.split_once(':') else {
        return Act::None;
    };
    match (kind, k) {
        ("sink" | "source", Key::Enter) => Act::run(&["wpctl", "set-default", id]),
        ("vol", Key::Left) => Act::run(&["wpctl", "set-volume", id, "5%-"]),
        ("vol", Key::Right) => Act::run(&["wpctl", "set-volume", "-l", "1.0", id, "5%+"]),
        ("vol", Key::Enter | Key::Char('m')) | ("mute", Key::Enter) => {
            Act::run(&["wpctl", "set-mute", id, "toggle"])
        }
        _ => Act::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"[
      {"id": 30, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"},
       "metadata": [{"subject": 0, "key": "default.audio.sink", "type": "Spa:String:JSON", "value": {"name": "alsa_output.speakers"}}]},
      {"id": 52, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "alsa_output.speakers", "node.description": "Speakers"}}},
      {"id": 53, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Sink", "node.name": "hdmi", "node.description": "HDMI"}}},
      {"id": 60, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Audio/Source", "node.name": "mic", "node.description": "Built-in microphone"}}},
      {"id": 77, "type": "PipeWire:Interface:Node", "info": {"props": {"media.class": "Stream/Output/Audio", "node.name": "ff", "application.name": "Firefox"}}}
    ]"#;

    #[test]
    fn reads_pw_dump() {
        let st = parse(DUMP);
        assert!(st.available);
        assert_eq!(st.outputs.len(), 2);
        assert!(st.outputs[0].default && !st.outputs[1].default);
        assert_eq!(st.inputs[0].label, "Built-in microphone");
        assert_eq!(st.apps[0].label, "Firefox");
    }

    #[test]
    fn volume() {
        assert_eq!(parse_volume("Volume: 0.60 [MUTED]\n"), (60, true));
        assert_eq!(parse_volume("Volume: 1.00\n"), (100, false));
    }
}
