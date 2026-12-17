//! Test driver: one long-lived virtual pointer (wlr-virtual-pointer-unstable-v1)
//! controlled from stdin, so the keyboard sees a stable pointer device.
//!
//!   tap X Y      move to output pixel X,Y and click left
//!   move X Y     move only
//!   press / release   hold or let go of the left button (a drag is
//!                press, move…, release)
//!   sleep MS
//!
//! Output size defaults to 1280x800; override with VPOINTER_SIZE=WxH.

use std::io::BufRead;

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_pointer::ButtonState, wl_registry, wl_seat::WlSeat},
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

struct S;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for S {
    fn event(_: &mut S, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<S>) {}
}
macro_rules! nop {
    ($($t:ty),*) => {$(impl Dispatch<$t, ()> for S {
        fn event(_: &mut S, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<S>) {}
    })*};
}
nop!(WlSeat, ZwlrVirtualPointerManagerV1, ZwlrVirtualPointerV1);

fn main() {
    let (w, h) = std::env::var("VPOINTER_SIZE")
        .ok()
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
        .unwrap_or((1280u32, 800u32));
    let conn = Connection::connect_to_env().expect("wayland");
    let (globals, mut q) = registry_queue_init::<S>(&conn).unwrap();
    let qh = q.handle();
    let seat: WlSeat = globals.bind(&qh, 1..=7, ()).expect("seat");
    let mgr: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ()).expect("virtual pointer");
    let p = mgr.create_virtual_pointer(Some(&seat), &qh, ());
    q.roundtrip(&mut S).unwrap();
    let t0 = std::time::Instant::now();
    let now = || t0.elapsed().as_millis() as u32;
    let sleep = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let f: Vec<&str> = line.split_whitespace().collect();
        match f.as_slice() {
            ["move" | "tap" | "rtap", x, y] => {
                p.motion_absolute(now(), x.parse().unwrap(), y.parse().unwrap(), w, h);
                p.frame();
                conn.flush().unwrap();
                sleep(60);
                if f[0] != "move" {
                    let b = if f[0] == "rtap" { 0x111 } else { 0x110 }; // right or left button
                    p.button(now(), b, ButtonState::Pressed);
                    p.frame();
                    conn.flush().unwrap();
                    sleep(60);
                    p.button(now(), b, ButtonState::Released);
                    p.frame();
                    conn.flush().unwrap();
                }
            }
            [b @ ("press" | "release")] => {
                let state = if *b == "press" { ButtonState::Pressed } else { ButtonState::Released };
                p.button(now(), 0x110, state);
                p.frame();
                conn.flush().unwrap();
            }
            ["sleep", ms] => sleep(ms.parse().unwrap()),
            [] => {}
            _ => eprintln!("vpointer: ? {line}"),
        }
        q.roundtrip(&mut S).unwrap();
        println!("ok {line}");
    }
}
