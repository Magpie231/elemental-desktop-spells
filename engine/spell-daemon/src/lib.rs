//! Library half of `spell-daemon`. The pure parts (kinematics, cursor fusion,
//! gesture recognition, world model, inhibitor rules, cast timeline) are
//! unit-tested without a compositor; `input`, `bridge` and `server` are the
//! thin I/O layers around them.

pub mod bridge;
pub mod fire;
pub mod wind;
pub mod wheel;
pub mod fusion;
pub mod gesture;
pub mod inhibitor;
pub mod input;
pub mod kinematics;
pub mod server;
pub mod sfx;
pub mod synth;
pub mod timeline;
pub mod world;

/// Everything the main loop reacts to, from every thread.
pub enum Evt {
    Raw(input::RawMotion),
    PointerReset,
    Bridge(bridge::BridgeEvt),
    NewClient(u32, spell_ipc::sock::Conn),
    Client(u32, spell_ipc::Msg),
    ClientGone(u32),
    Quit,
}
