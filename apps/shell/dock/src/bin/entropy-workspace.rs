//! entropy-workspace next|previous: switches the focused monitor to its next
//! or previous workspace (wrapping round), for controller shortcuts and
//! scripts. On Pinnacle it uses the ext-workspace protocol, as the dock does;
//! on niri, `niri msg`.

use std::process::{Command, ExitCode};

use anyhow::{Context, bail};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output, wl_registry},
};
use wayland_protocols::ext::workspace::v1::client::{
    ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
    ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
    ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
};

fn main() -> ExitCode {
    let step = match std::env::args().nth(1).as_deref() {
        Some("next") => 1,
        Some("previous" | "prev") => -1,
        _ => {
            eprintln!("usage: entropy-workspace next|previous");
            return ExitCode::from(2);
        }
    };
    match run(step) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("entropy-workspace: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(step: i32) -> anyhow::Result<()> {
    if std::env::var("ENTROPY_SESSION").as_deref() == Ok("niri") {
        let action = if step > 0 {
            "focus-workspace-down"
        } else {
            "focus-workspace-up"
        };
        let ok = Command::new("niri")
            .args(["msg", "action", action])
            .status()?
            .success();
        return if ok { Ok(()) } else { bail!("niri msg failed") };
    }

    let conn = Connection::connect_to_env().context("no Wayland display")?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn)?;
    let qh = queue.handle();
    let mut st = State::default();
    // The monitors first: a workspace group names its monitor (output_enter)
    // only for wl_outputs this client has already bound.
    for g in globals.contents().clone_list() {
        if g.interface == wl_output::WlOutput::interface().name && g.version >= 4 {
            let o: wl_output::WlOutput = globals.registry().bind(g.name, 4, &qh, ());
            st.outputs.push((o, String::new()));
        }
    }
    queue.roundtrip(&mut st)?;
    let mgr: ExtWorkspaceManagerV1 = globals
        .bind(&qh, 1..=1, ())
        .context("the compositor has no ext-workspace")?;
    // Two round trips: the objects, then their properties.
    queue.roundtrip(&mut st)?;
    queue.roundtrip(&mut st)?;

    // The focused monitor, as the Pinnacle config publishes it.
    let focused = entropy_shell::workspace::read()
        .into_iter()
        .find(|o| o.focused)
        .map(|o| o.name);
    let group = st
        .groups
        .iter()
        .find(|g| {
            let name = g.output.as_ref().and_then(|o| {
                st.outputs
                    .iter()
                    .find(|(p, _)| p == o)
                    .map(|(_, n)| n.clone())
            });
            focused.is_none() || name == focused || st.groups.len() == 1
        })
        .context("no workspaces on the focused monitor")?;
    let mut list: Vec<&Ws> = st
        .workspaces
        .iter()
        .filter(|w| group.ids.contains(&w.handle.id()))
        .collect();
    list.sort_by(|a, b| {
        a.coords
            .cmp(&b.coords)
            .then_with(|| natural(&a.name).cmp(&natural(&b.name)))
    });
    if list.len() < 2 {
        return Ok(());
    }
    let here = list.iter().position(|w| w.active).unwrap_or(0) as i32;
    let n = list.len() as i32;
    let target = list[((here + step).rem_euclid(n)) as usize];
    // Switch, not add: Pinnacle keeps other workspaces shown on activate.
    for w in &list {
        if w.active && w.can_deactivate && w.handle != target.handle {
            w.handle.deactivate();
        }
    }
    target.handle.activate();
    mgr.commit();
    queue.roundtrip(&mut st)?;
    Ok(())
}

/// Sort key that puts "2" before "10".
fn natural(s: &str) -> (u64, String) {
    (s.parse().unwrap_or(u64::MAX), s.to_string())
}

#[derive(Default)]
struct State {
    outputs: Vec<(wl_output::WlOutput, String)>,
    groups: Vec<Group>,
    workspaces: Vec<Ws>,
}

struct Group {
    handle: ExtWorkspaceGroupHandleV1,
    ids: Vec<wayland_client::backend::ObjectId>,
    output: Option<wl_output::WlOutput>,
}

struct Ws {
    handle: ExtWorkspaceHandleV1,
    name: String,
    coords: Vec<u32>,
    active: bool,
    can_deactivate: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        st: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(o) = st.outputs.iter_mut().find(|(o, _)| o == output)
        {
            o.1 = name;
        }
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for State {
    fn event(
        st: &mut Self,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_manager_v1::Event;
        match event {
            Event::WorkspaceGroup { workspace_group } => st.groups.push(Group {
                handle: workspace_group,
                ids: Vec::new(),
                output: None,
            }),
            Event::Workspace { workspace } => st.workspaces.push(Ws {
                handle: workspace,
                name: String::new(),
                coords: Vec::new(),
                active: false,
                can_deactivate: false,
            }),
            _ => {}
        }
    }

    event_created_child!(State, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for State {
    fn event(
        st: &mut Self,
        group: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_group_handle_v1::Event;
        let Some(g) = st.groups.iter_mut().find(|g| &g.handle == group) else {
            return;
        };
        match event {
            Event::WorkspaceEnter { workspace } => g.ids.push(workspace.id()),
            Event::WorkspaceLeave { workspace } => g.ids.retain(|w| *w != workspace.id()),
            Event::OutputEnter { output } => g.output = Some(output),
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for State {
    fn event(
        st: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_handle_v1::Event;
        let Some(w) = st.workspaces.iter_mut().find(|w| &w.handle == handle) else {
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
                let b = match state {
                    WEnum::Value(v) => v.bits(),
                    WEnum::Unknown(u) => u,
                };
                w.active = b & ext_workspace_handle_v1::State::Active.bits() != 0
            }
            Event::Capabilities { capabilities } => {
                let b = match capabilities {
                    WEnum::Value(v) => v.bits(),
                    WEnum::Unknown(u) => u,
                };
                w.can_deactivate =
                    b & ext_workspace_handle_v1::WorkspaceCapabilities::Deactivate.bits() != 0
            }
            _ => {}
        }
    }
}
