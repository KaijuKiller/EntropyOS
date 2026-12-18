//! Under niri: follows niri's IPC event stream and keeps the window list
//! that the Pinnacle config writes under Pinnacle
//! (`$XDG_RUNTIME_DIR/entropy/windows`, `1<TAB>app id` for a window on a
//! workspace shown on its output, `0<TAB>app id` otherwise), and the
//! outputs file (`entropy/outputs`, see `entropy_shell::workspace`): each
//! monitor, whether it has focus, and its active workspace. niri has no
//! layouts, so that column stays empty.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// What niri has told us so far.
#[derive(Default, Debug)]
pub struct State {
    /// Window id → (app id, workspace id).
    windows: BTreeMap<u64, (String, Option<u64>)>,
    /// Workspace id → where it is and whether it shows.
    workspaces: BTreeMap<u64, Ws>,
}

#[derive(Default, Debug, Clone)]
struct Ws {
    output: Option<String>,
    /// Its place on its output, from 1.
    idx: usize,
    /// Shown on its output.
    active: bool,
    /// The focused workspace (one across all outputs).
    focused: bool,
}

impl State {
    /// Applies one event; false if it changes nothing we show.
    pub fn apply(&mut self, event: &Value) -> bool {
        let Some((kind, body)) = event.as_object().and_then(|o| o.iter().next()) else {
            return false;
        };
        match kind.as_str() {
            "WindowsChanged" => {
                self.windows = body["windows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(window)
                    .collect();
            }
            "WindowOpenedOrChanged" => {
                let Some((id, w)) = window(&body["window"]) else { return false };
                self.windows.insert(id, w);
            }
            "WindowClosed" => {
                let Some(id) = body["id"].as_u64() else { return false };
                self.windows.remove(&id);
            }
            "WorkspacesChanged" => {
                self.workspaces = body["workspaces"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|w| {
                        let id = w["id"].as_u64()?;
                        Some((
                            id,
                            Ws {
                                output: w["output"].as_str().map(String::from),
                                idx: w["idx"].as_u64().unwrap_or(0) as usize,
                                active: w["is_active"].as_bool().unwrap_or(false),
                                focused: w["is_focused"].as_bool().unwrap_or(false),
                            },
                        ))
                    })
                    .collect();
            }
            "WorkspaceActivated" => {
                let Some(id) = body["id"].as_u64() else { return false };
                let focused = body["focused"].as_bool().unwrap_or(false);
                let Some(output) = self.workspaces.get(&id).map(|w| w.output.clone()) else {
                    return false;
                };
                for (wid, w) in self.workspaces.iter_mut() {
                    if w.output == output {
                        w.active = *wid == id;
                    }
                    if focused {
                        w.focused = *wid == id;
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// The window list in the file's format.
    pub fn text(&self) -> String {
        self.windows
            .values()
            .map(|(app_id, ws)| {
                let here = ws
                    .and_then(|ws| self.workspaces.get(&ws))
                    .is_some_and(|w| w.active);
                format!("{}\t{}\n", here as u8, app_id.replace(['\t', '\n'], " "))
            })
            .collect()
    }
}

impl State {
    /// The outputs file: per monitor, focus and active workspace.
    pub fn outputs(&self) -> Vec<entropy_shell::workspace::OutputState> {
        let mut out: BTreeMap<&str, entropy_shell::workspace::OutputState> = BTreeMap::new();
        for w in self.workspaces.values() {
            let Some(name) = w.output.as_deref() else { continue };
            let o = out.entry(name).or_insert_with(|| entropy_shell::workspace::OutputState {
                name: name.to_string(),
                ..Default::default()
            });
            o.focused |= w.focused;
            if w.active {
                o.active = w.idx;
            }
        }
        out.into_values().collect()
    }
}

fn window(w: &Value) -> Option<(u64, (String, Option<u64>))> {
    let id = w["id"].as_u64()?;
    let app_id = w["app_id"].as_str().unwrap_or("").to_string();
    Some((id, (app_id, w["workspace_id"].as_u64())))
}

/// Starts following niri in the background, if this is a niri session.
pub fn spawn(path: PathBuf) {
    let Some(socket) = std::env::var_os("NIRI_SOCKET") else { return };
    let outputs = path.with_file_name("outputs");
    // Lists left by a Pinnacle session would be wrong here.
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&outputs);
    std::thread::spawn(move || {
        if let Err(e) = follow(Path::new(&socket), &path) {
            eprintln!("entropy-dock: niri event stream: {e}; all dots filled");
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&outputs);
    });
}

fn follow(socket: &Path, path: &Path) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    stream.write_all(b"\"EventStream\"\n")?;
    let mut lines = BufReader::new(stream).lines();
    // First the reply to the request, then one event per line.
    let reply = lines.next().transpose()?.unwrap_or_default();
    if !reply.contains("Ok") {
        return Err(std::io::Error::other(format!("niri said {reply}")));
    }
    let mut state = State::default();
    let mut written = None;
    let mut outputs_written = None;
    for line in lines {
        let Ok(event) = serde_json::from_str::<Value>(&line?) else { continue };
        if !state.apply(&event) {
            continue;
        }
        let text = state.text();
        if written.as_ref() != Some(&text) {
            write(path, &text)?;
            written = Some(text);
        }
        let outputs = state.outputs();
        if outputs_written.as_ref() != Some(&outputs) {
            entropy_shell::workspace::write(&outputs)?;
            outputs_written = Some(outputs);
        }
    }
    Ok(())
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("niri");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn follows_windows_and_workspaces() {
        let mut s = State::default();
        s.apply(&ev(r#"{"WorkspacesChanged":{"workspaces":[
            {"id":1,"idx":1,"output":"A","is_active":true,"is_focused":true},
            {"id":2,"idx":2,"output":"A","is_active":false,"is_focused":false},
            {"id":3,"idx":1,"output":"B","is_active":true,"is_focused":false}]}}"#));
        s.apply(&ev(r#"{"WindowsChanged":{"windows":[
            {"id":10,"app_id":"com.mitchellh.ghostty","workspace_id":1},
            {"id":11,"app_id":"firefox","workspace_id":2},
            {"id":12,"app_id":"foot","workspace_id":3}]}}"#));
        assert_eq!(s.text(), "1\tcom.mitchellh.ghostty\n0\tfirefox\n1\tfoot\n");

        // Switching on output A leaves B alone.
        s.apply(&ev(r#"{"WorkspaceActivated":{"id":2,"focused":true}}"#));
        assert_eq!(s.text(), "0\tcom.mitchellh.ghostty\n1\tfirefox\n1\tfoot\n");

        s.apply(&ev(r#"{"WindowOpenedOrChanged":{"window":{"id":13,"app_id":"os.entropy.app_killer","workspace_id":2}}}"#));
        s.apply(&ev(r#"{"WindowClosed":{"id":11}}"#));
        assert_eq!(s.text(), "0\tcom.mitchellh.ghostty\n1\tfoot\n1\tos.entropy.app_killer\n");

        assert!(!s.apply(&ev(r#"{"KeyboardLayoutsChanged":{}}"#)));

        // Outputs: A shows its second workspace and has focus; B its first.
        let o = s.outputs();
        assert_eq!(o.len(), 2);
        assert_eq!((o[0].name.as_str(), o[0].focused, o[0].active), ("A", true, 2));
        assert_eq!((o[1].name.as_str(), o[1].focused, o[1].active), ("B", false, 1));
        assert!(o[0].layouts.is_empty());
    }
}
