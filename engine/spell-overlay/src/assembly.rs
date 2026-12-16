//! The live player shares the same fixed-step simulation as the review player.
use super::{ipc_thread, wl, Args, Inbox};
use crate::{gpu::Gpu, hdr::Hdr};
use serde_json::json;
use spell_ipc::{now_ns, phase, sock, Msg, SPELL_CONFLUENCE, SPELL_KONSOLE_SUMMON};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
extern "C" {
    fn elemental_wheel(dst: *mut c_void, hdr: bool, peak: f32, white: f32, x: f32, y: f32, current: i32, hover: i32, seconds: f32) -> bool;
    fn elemental_create() -> *mut c_void;
    fn elemental_destroy(p: *mut c_void);
    fn elemental_reset(p: *mut c_void, spell: u32, seed: u32);
    fn elemental_step(p: *mut c_void, x: f32, y: f32, held: bool, ignite: bool) -> bool;
    fn elemental_present(p: *mut c_void, canvas: *mut u8) -> bool;
    fn elemental_hdr(p: *mut c_void, canvas: *mut u16, peak: f32, white: f32) -> bool;
}
#[derive(serde::Deserialize)]
struct Wheel {
    center: [f32; 2],
    current: i32,
    hover: Option<i32>,
}
impl Wheel {
    fn draw(&self, dst: *mut c_void, hdr: bool, peak: f32, white: f32, now: u64) -> bool {
        // The angular rates are 0.15 and 0.24 radians/s. Their shared
        // period keeps the f32 animation clock precise after days of uptime.
        let t = ((now as f64 * 1e-9) % (std::f64::consts::TAU / 0.03)) as f32;
        unsafe { elemental_wheel(dst, hdr, peak, white, self.center[0], self.center[1], self.current, self.hover.unwrap_or(0), t) }
    }
}
struct Simulation(*mut c_void);
impl Drop for Simulation {
    fn drop(&mut self) {
        unsafe { elemental_destroy(self.0) }
    }
}
const STEP: u64 = 1_000_000_000 / 60;
pub fn run(args: &Args) -> Result<(), String> {
    let sim = Simulation(unsafe { elemental_create() });
    if sim.0.is_null() {
        return Err("assembly initialization requires x86-64-v3 and available memory".into());
    }
    let mut wl = wl::Wl::connect(&args.hero)?;
    let mut info = wl.hero_info().ok_or("no outputs")?;
    let gpu = if args.hdr == Some(false) {
        None
    } else {
        Gpu::new().ok().filter(|g| g.colorspace_ext)
    };
    let mut hdr = None;
    let white = args.sdr_white_nits / 80.;
    let peak = args.peak_nits / 80.;
    if !white.is_finite() || !peak.is_finite() || white <= 0. || peak <= white || peak > 125. {
        return Err("require 0 < white < peak <= 10000 nits".into());
    }
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let rx = inbox.clone();
    std::thread::spawn(move || ipc_thread(rx, fd));
    let subscribe = |on| {
        if let Some(c) = &inbox.lock().unwrap().writer {
            let _ = c.send(&Msg::Control(json!({"cmd":"subscribe","pointer":on}).to_string()), 0);
        }
    };
    let mut wheel: Option<Wheel> = None;
    let mut current = None;
    let mut pointer = [0., 0.];
    let (mut held, mut active, mut inhibited) = (false, false, false);
    let (mut next, mut trace_until, mut tail) = (0u64, 0u64, 0u32);
    let mut hit = None;
    let (mut frames, mut casts) = (0u64, 0u64);
    let mut telemetry = true;
    let mut use_gpu = gpu.as_ref();
    loop {
        let timeout = if active {
            next.saturating_sub(now_ns()).div_ceil(1_000_000) as i32
        } else if telemetry {
            0
        } else {
            -1
        };
        let mut fds = [
            libc::pollfd {
                fd: wl.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let mut count = 0u64;
        unsafe {
            libc::poll(fds.as_mut_ptr(), 2, timeout);
            libc::read(fd, (&mut count as *mut u64).cast(), 8);
        }
        wl.pump()?;
        let mut stop = false;
        let events = {
            let mut rx = inbox.lock().unwrap();
            if let Some(p) = rx.pointer.take() {
                if p.output_id == 0 && p.x_px.is_finite() && p.y_px.is_finite() {
                    pointer = [p.x_px, p.y_px];
                }
            }
            if let Some(value) = rx.inhibited.take() {
                inhibited = value;
                telemetry = true;
            }
            for text in rx.controls.drain(..) {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                    continue;
                };
                match value["cmd"].as_str() {
                    Some("dump_telemetry") => telemetry = true,
                    Some("spell_wheel") => {
                        wheel = serde_json::from_value(value).ok();
                        telemetry = true;
                    }
                    _ => {}
                }
            }
            if std::mem::take(&mut rx.disconnected) {
                wheel = None;
                stop = true;
            }
            std::mem::take(&mut rx.events)
        };
        let now = now_ns();
        for event in events {
            let id = event.spell_id;
            if inhibited || id > SPELL_CONFLUENCE {
                continue;
            }
            let pos = [event.origin_x_px, event.origin_y_px];
            if !pos.iter().all(|n| n.is_finite()) {
                continue;
            }
            if event.phase == phase::CANCEL && current == Some(id) {
                stop = true;
                continue;
            }
            let rift = id == SPELL_KONSOLE_SUMMON;
            if !rift && event.phase == phase::DECAY && event.param1 < 0.5 && current == Some(id) {
                held = false;
                continue;
            }
            if !(event.phase == phase::CAST_ONSET
                || (rift && event.phase == phase::TRACE_PREVIEW)
                || (!rift && event.phase == phase::SUSTAIN && event.param1 < 0.5))
            {
                continue;
            }
            if current != Some(id) || stop || (id == SPELL_CONFLUENCE && event.phase == phase::SUSTAIN) {
                unsafe {
                    elemental_reset(sim.0, id as u32, event.seed);
                }
                current = Some(id);
                telemetry = true;
                held = false;
                trace_until = 0;
                hit = None;
                stop = false;
            }
            pointer = pos;
            tail = 270;
            if event.phase == phase::TRACE_PREVIEW {
                trace_until = now + 800_000_000;
            }
            if event.phase == phase::SUSTAIN {
                held = true;
            }
            if event.phase == phase::CAST_ONSET {
                if id == SPELL_CONFLUENCE {
                    held = false;
                    tail = 390;
                }
                hit = Some(pos);
                trace_until = 0;
                casts += 1;
                telemetry = true;
            }
        }
        if inhibited || (active && wl.closed()) {
            wheel = None;
            stop = true;
        }
        if stop {
            current = None;
            trace_until = 0;
            held = false;
            hit = None;
            tail = 0;
        }
        if active && tail == 0 && wheel.is_none() {
            hdr.take();
            wl.hide();
            active = false;
            current = None;
            subscribe(false);
            telemetry = true;
        }
        if !active && (tail > 0 || wheel.is_some()) {
            if let Some(g) = use_gpu {
                let (d, s, i) = wl.show()?;
                info = i;
                match Hdr::open(g, d, s, i.w, i.h) {
                    Ok(view) => {
                        hdr = Some(view);
                    }
                    Err(e) => {
                        eprintln!("spell-overlay: {e}, selecting SDR");
                        wl.hide();
                        use_gpu = None;
                    }
                }
            }
            if hdr.is_none() {
                info = wl.show_assembly()?;
            }
            subscribe(true);
            active = true;
            telemetry = true;
            next = now_ns();
        }
        if telemetry {
            let stats = json!({"renderer":"assembly","state":if active{"awake"}else{"asleep"},
                "wheel":wheel.as_ref().map(|w|json!({"hover":w.hover,"current":w.current,"center":w.center})),
                "inhibited":inhibited,"frames":frames,"casts":casts,"spell":current,
                "output_px":[info.w,info.h],"hdr":hdr.is_some(),"render_px":[1280,720]});
            let _ = std::fs::write(sock::runtime_dir().join("overlay_telemetry.json"), stats.to_string());
            telemetry = false;
        }
        if !active || now < next {
            continue;
        }
        next = next.max(now.saturating_sub(2 * STEP));
        // The menu owns the presentation slot. Pause the simulation without
        // aging a latched orbit or injecting cursor motion into its wake.
        if wheel.is_some() {
            next = now + STEP;
        }
        while next <= now && tail > 0 {
            let stroke = held || now < trace_until;
            let ignite = hit.is_some();
            let [x, y] = hit.take().unwrap_or(pointer);
            let x = x * 1280. / info.w.max(1) as f32;
            let y = y * 720. / info.h.max(1) as f32;
            if !unsafe { elemental_step(sim.0, x, y, stroke, ignite) } {
                return Err("simulation failed".into());
            }
            if stroke {
                tail = 270;
            } else {
                tail -= 1;
            }
            next += STEP;
        }
        if let Some(view) = &hdr {
            if let Err(e) = view.present(|dst| match &wheel {
                Some(w) => w.draw(dst.cast(), true, peak, white, now),
                None => unsafe { elemental_hdr(sim.0, dst, peak, white) },
            }) {
                eprintln!("spell-overlay: {e}, falling back to SDR");
                hdr.take();
                wl.hide();
                active = false;
                use_gpu = None;
                continue;
            }
        } else {
            wl.present(|buf| {
                buf.len() >= 1280 * 720 * 4
                    && match &wheel {
                        Some(w) => w.draw(buf.as_mut_ptr().cast(), false, peak, white, now),
                        None => unsafe { elemental_present(sim.0, buf.as_mut_ptr()) },
                    }
            })?;
        }
        frames += 1;
    }
}
