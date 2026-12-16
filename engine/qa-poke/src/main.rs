//! spell-poke: move the pointer to an absolute position and click, through
//! `org_kde_kwin_fake_input`. KWin only offers that protocol to clients it
//! trusts; the QA harness runs its nested compositor with
//! `KWIN_WAYLAND_NO_PERMISSION_CHECKS=1`, so this does nothing in a normal
//! session.
//!
//!   spell-poke click X Y     (global logical pixels)

use std::time::Duration;

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

const BTN_LEFT: u32 = 0x110;

struct State;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<OrgKdeKwinFakeInput, ()> for State {
    fn event(_: &mut Self, _: &OrgKdeKwinFakeInput, _: <OrgKdeKwinFakeInput as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (x, y) = match args.as_slice() {
        [cmd, x, y] if cmd == "click" => match (x.parse::<f64>(), y.parse::<f64>()) {
            (Ok(x), Ok(y)) => (x, y),
            _ => usage(),
        },
        _ => usage(),
    };
    let conn = Connection::connect_to_env().unwrap_or_else(|e| die(&format!("Wayland: {e}")));
    let (globals, mut queue) = registry_queue_init::<State>(&conn).unwrap_or_else(|e| die(&format!("registry: {e}")));
    let qh = queue.handle();
    let fake: OrgKdeKwinFakeInput = globals
        .bind(&qh, 3..=4, ())
        .unwrap_or_else(|e| die(&format!("org_kde_kwin_fake_input is not offered to this client ({e})")));
    let mut state = State;
    fake.authenticate("spell-poke".into(), "Elemental Desktop Spells click-through self-test".into());
    queue.roundtrip(&mut state).unwrap_or_else(|e| die(&format!("Wayland: {e}")));
    fake.pointer_motion_absolute(x, y);
    queue.roundtrip(&mut state).unwrap_or_else(|e| die(&format!("Wayland: {e}")));
    std::thread::sleep(Duration::from_millis(20));
    fake.button(BTN_LEFT, 1);
    queue.roundtrip(&mut state).unwrap_or_else(|e| die(&format!("Wayland: {e}")));
    std::thread::sleep(Duration::from_millis(40));
    fake.button(BTN_LEFT, 0);
    queue.roundtrip(&mut state).unwrap_or_else(|e| die(&format!("Wayland: {e}")));
}

fn usage() -> ! {
    eprintln!("spell-poke click X Y");
    std::process::exit(2)
}

fn die(msg: &str) -> ! {
    eprintln!("spell-poke: {msg}");
    std::process::exit(1)
}
