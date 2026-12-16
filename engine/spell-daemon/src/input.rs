//! Raw pointer ingestion from evdev at device rate.
//!
//! Devices are read directly (no grab, so nothing is taken away from the
//! compositor). Reading `/dev/input/event*` needs membership of the `input`
//! group or the udev rule shipped in `engine/systemd/`.

use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

use crate::Evt;

use spell_ipc::buttons;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const BTN_SIDE: u16 = 0x113;
const BTN_EXTRA: u16 = 0x114;
/// `_IOW('E', 0xa0, int)`: timestamp events with the given clock.
const EVIOCSCLOCKID: libc::c_ulong = 0x4004_45a0;

#[derive(Clone, Copy, Debug)]
pub struct RawMotion {
    pub t_ns: u64,
    pub dx: i32,
    pub dy: i32,
    pub buttons: u32,
}

/// Shared with the main loop: pause switch and what the reader found.
pub struct InputCtl {
    paused: Mutex<bool>,
    wake: Condvar,
    pub devices: AtomicU32,
    pub denied: AtomicBool,
}

impl InputCtl {
    pub fn new() -> Arc<InputCtl> {
        Arc::new(InputCtl {
            paused: Mutex::new(false),
            wake: Condvar::new(),
            devices: AtomicU32::new(0),
            denied: AtomicBool::new(false),
        })
    }

    /// While paused the reader holds no device open and never wakes.
    pub fn set_paused(&self, p: bool) {
        *self.paused.lock().unwrap() = p;
        self.wake.notify_all();
    }

    fn wait_while_paused(&self) {
        let mut g = self.paused.lock().unwrap();
        while *g {
            g = self.wake.wait(g).unwrap();
        }
    }

    fn is_paused(&self) -> bool {
        *self.paused.lock().unwrap()
    }
}

/// Event nodes of every device the kernel classifies as a mouse.
pub fn mouse_nodes() -> Vec<String> {
    let Ok(text) = std::fs::read_to_string("/proc/bus/input/devices") else {
        return Vec::new();
    };
    parse_mouse_nodes(&text)
}

fn parse_mouse_nodes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let Some(h) = block.lines().find_map(|l| l.strip_prefix("H: Handlers=")) else {
            continue;
        };
        let words: Vec<&str> = h.split_whitespace().collect();
        if !words.iter().any(|w| w.starts_with("mouse")) {
            continue;
        }
        // Keyboards with a pointer interface also carry "kbd"; they still move the cursor.
        if let Some(ev) = words.iter().find(|w| w.starts_with("event")) {
            out.push(format!("/dev/input/{ev}"));
        }
    }
    out
}

struct Dev {
    file: File,
    dx: i32,
    dy: i32,
    buttons: u32,
}

fn open_all(ctl: &InputCtl, nodes: &[String]) -> Vec<Dev> {
    let mut devs = Vec::new();
    let mut denied = false;
    for node in nodes {
        match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(node)
        {
            Ok(file) => {
                let clk: libc::c_int = libc::CLOCK_MONOTONIC;
                unsafe { libc::ioctl(file.as_raw_fd(), EVIOCSCLOCKID, &clk) };
                devs.push(Dev {
                    file,
                    dx: 0,
                    dy: 0,
                    buttons: 0,
                });
            }
            Err(e) => denied |= e.kind() == std::io::ErrorKind::PermissionDenied,
        }
    }
    ctl.devices.store(devs.len() as u32, Ordering::Relaxed);
    ctl.denied.store(denied && devs.is_empty(), Ordering::Relaxed);
    devs
}

fn button_bit(code: u16) -> u32 {
    match code {
        BTN_LEFT => buttons::LMB,
        BTN_RIGHT => buttons::RMB,
        BTN_MIDDLE => buttons::MMB,
        BTN_SIDE => buttons::SIDE_BACK,
        BTN_EXTRA => buttons::SIDE_FWD,
        _ => 0,
    }
}

/// Reader thread body. Sends one `RawMotion` per device report that carries
/// motion or a button change.
pub fn run(ctl: Arc<InputCtl>, tx: Sender<Evt>) {
    let mut buf = [0u8; 24 * 64];
    loop {
        ctl.wait_while_paused();
        let nodes = mouse_nodes();
        let mut devs = open_all(&ctl, &nodes);
        if devs.is_empty() {
            // No mouse, or no permission: look again later.
            std::thread::sleep(std::time::Duration::from_secs(5));
            continue;
        }
        let mut buttons_all = 0u32;
        'read: loop {
            let mut pfds: Vec<libc::pollfd> = devs
                .iter()
                .map(|d| libc::pollfd {
                    fd: d.file.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();
            // The timeout bounds how long a pause request or a hot-plug goes unnoticed.
            let r = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 500) };
            if ctl.is_paused() {
                break 'read;
            }
            if r == 0 {
                if mouse_nodes() != nodes {
                    break 'read;
                }
                continue;
            }
            if r < 0 {
                continue;
            }
            for (i, p) in pfds.iter().enumerate() {
                if p.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                    break 'read;
                }
                if p.revents & libc::POLLIN == 0 {
                    continue;
                }
                // Moving a second mouse must not release a held button.
                let others = devs.iter().enumerate().filter(|(n, _)| *n != i).fold(0, |bits, (_, dev)| bits | dev.buttons);
                let d = &mut devs[i];
                let Ok(n) = d.file.read(&mut buf) else { continue };
                let mut key_change = false;
                for ev in buf[..n].chunks_exact(24) {
                    let sec = i64::from_ne_bytes(ev[0..8].try_into().unwrap());
                    let usec = i64::from_ne_bytes(ev[8..16].try_into().unwrap());
                    let typ = u16::from_ne_bytes(ev[16..18].try_into().unwrap());
                    let code = u16::from_ne_bytes(ev[18..20].try_into().unwrap());
                    let val = i32::from_ne_bytes(ev[20..24].try_into().unwrap());
                    match typ {
                        EV_REL if code == REL_X => d.dx += val,
                        EV_REL if code == REL_Y => d.dy += val,
                        EV_KEY => {
                            let bit = button_bit(code);
                            if bit != 0 && val != 2 {
                                if val != 0 {
                                    d.buttons |= bit;
                                } else {
                                    d.buttons &= !bit;
                                }
                                key_change = true;
                            }
                        }
                        EV_SYN => {
                            if d.dx != 0 || d.dy != 0 || key_change {
                                buttons_all = others | d.buttons;
                                let t_ns = sec as u64 * 1_000_000_000 + usec as u64 * 1000;
                                if tx
                                    .send(Evt::Raw(RawMotion {
                                        t_ns,
                                        dx: d.dx,
                                        dy: d.dy,
                                        buttons: buttons_all,
                                    }))
                                    .is_err()
                                {
                                    return;
                                }
                            }
                            d.dx = 0;
                            d.dy = 0;
                            key_change = false;
                        }
                        _ => {}
                    }
                }
            }
        }
        // Losing a device during a hold cancels selection. A synthetic
        // release here would commit whichever sector was highlighted.
        if buttons_all != 0 && tx.send(Evt::PointerReset).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_mouse_event_nodes() {
        let text = "I: Bus=0003\nN: Name=\"Razer Razer DeathAdder V3\"\nH: Handlers=mouse0 event4 \nB: EV=17\n\n\
                    I: Bus=0003\nN: Name=\"Keyboard\"\nH: Handlers=sysrq kbd event2 leds \n\n\
                    I: Bus=0003\nN: Name=\"Combo\"\nH: Handlers=kbd mouse1 event7 \n";
        assert_eq!(parse_mouse_nodes(text), vec!["/dev/input/event4", "/dev/input/event7"]);
    }
}
