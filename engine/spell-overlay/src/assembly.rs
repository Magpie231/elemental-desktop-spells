//! The live player shares the same fixed-step simulation as the review player.
mod pacing;
use super::{ipc_thread, wl, Args, Inbox};
use crate::{
    gpu::Gpu,
    hdr::{ColorMode, Presenter},
};
use ash::vk::{Handle, Image};
use serde_json::json;
use spell_ipc::{now_ns, phase, sock, Msg, SPELL_CONFLUENCE, SPELL_KONSOLE_SUMMON};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
extern "C" {
    fn elemental_wheel(dst: *mut c_void, hdr: bool, peak: f32, white: f32, x: f32, y: f32, current: i32, hover: i32, seconds: f32) -> bool;
    fn elemental_create(physical: *mut c_void, logical: *mut c_void, family: u32, width: i32, grid: i32) -> *mut c_void;
    fn elemental_solar(p: *mut c_void) -> bool;
    fn elemental_faded(p: *mut c_void) -> bool;
    fn elemental_image(p: *mut c_void, peak: f32, white: f32, hdr: bool, subframe: f32) -> u64;
    fn elemental_resolve_to(p: *mut c_void, image: u64, view: u64, signal: u64, peak: f32, white: f32, subframe: f32) -> bool;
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

// Nudge the wake-up phase toward the compositor's next repaint. Only a
// matching, stable, monotonic clock may influence the deadline. Do not alter
// the simulation step count or predict a button transition.
fn align(next: u64, reference: Option<(u64, u64)>, interval: u64, lead: u64) -> u64 {
    let Some((present, period)) = reference else { return next };
    if lead == 0 || next.abs_diff(present) > 125_000_000 || period.abs_diff(interval) > 120_000 {
        return next;
    }
    let t = period as i64;
    let diff = present as i64 - next as i64 - lead as i64;
    let shift = (diff + t / 2).rem_euclid(t) - t / 2;
    next.saturating_add_signed(shift.clamp(-400_000, 400_000))
}

#[cfg(test)]
mod tests {
    use super::{align, STEP};
    const NEXT: u64 = 1_000_000_000;
    const PERIOD: u64 = STEP / 2;
    const LEAD: u64 = 5_400_000;
    #[test]
    fn ignores_stale_or_mismatched_feedback() {
        for sample in [None, Some((NEXT - 125_000_001, PERIOD)), Some((NEXT, STEP)), Some((NEXT, 0))] {
            assert_eq!(align(NEXT, sample, PERIOD, LEAD), NEXT);
        }
        assert_eq!(align(NEXT, Some((NEXT - 10_000_000, PERIOD)), PERIOD, 0), NEXT);
    }
    #[test]
    fn follows_the_nearest_phase_gradually() {
        for i in 1..=9 {
            let aligned = NEXT + LEAD - i * PERIOD;
            let adjust = |t| align(NEXT, Some((t, PERIOD)), PERIOD, LEAD);
            assert_eq!(adjust(aligned), NEXT);
            assert_eq!(adjust(aligned + 77_777), NEXT + 77_777);
            assert_eq!(adjust(aligned - 31_123), NEXT - 31_123);
            assert_eq!(adjust(aligned + 2_900_000), NEXT + 400_000);
            assert_eq!(adjust(aligned - 3_000_000), NEXT - 400_000);
        }
    }
}
fn size_setting(name: &str, default: u32, min: u32, max: u32) -> Result<u32, String> {
    let Ok(value) = std::env::var(name) else { return Ok(default) };
    value
        .parse::<u32>()
        .ok()
        .filter(|n| (min..=max).contains(n) && n % 16 == 0)
        .ok_or_else(|| format!("{name} must be a multiple of 16 in [{min}, {max}]"))
}
pub fn run(args: &Args) -> Result<(), String> {
    let mut wl = wl::Wl::connect(&args.hero)?;
    let mut info = wl.hero_info().ok_or("no outputs")?;
    let gpu = if args.hdr == Some(false) && !args.direct_sdr { None } else { Gpu::new().ok() };
    // Drop order matters. The renderer borrows the live Vulkan device, and
    // the presenter may still be using the renderer's FP16 output image.
    let (physical, logical, family) = gpu.as_ref().map_or((0, 0, 0), |g| (g.pdev.as_raw(), g.device.handle().as_raw(), g.qfi));
    let width = if gpu.is_none() || std::env::var("SPELL_RENDERER").as_deref() == Ok("cpu") {
        1280
    } else {
        size_setting("SPELL_WIDTH", (info.w.clamp(1280, 3840) / 16) * 16, 1280, 3840)?
    };
    let grid = size_setting("SPELL_GRID", 1280, 320, 1920)?;
    let forced = match std::env::var("SPELL_HZ").as_deref() {
        Ok("120") => Some(120),
        Ok("60") => Some(60),
        Ok("auto") | Err(_) => None,
        _ => return Err("SPELL_HZ must be 60, 120 or auto".into()),
    };
    let lead = std::env::var("SPELL_LEAD_US")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(5400)
        .min(20000)
        * 1000;
    let sim = Simulation(unsafe { elemental_create(physical as *mut c_void, logical as *mut c_void, family, width as i32, grid as i32) });
    if sim.0.is_null() {
        return Err("assembly renderer initialization failed".into());
    }
    let accelerated = unsafe { elemental_solar(sim.0) };
    let width = if accelerated { width } else { 1280 };
    use std::io::Write;
    let mut trace = if let Some(path) = std::env::var_os("SPELL_CLIENT_TIMINGS") {
        let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        writeln!(file, "frame,spell,half,begin,step,acquire,ready,queued,finish,hz").map_err(|e| e.to_string())?;
        Some(file)
    } else {
        None
    };
    let mut presenter = None;
    let mut luminance = wl::Luminance::default();
    let mut midpoint = false;
    let mut subframes = 0u64;
    let mut cadence = pacing::Cadence::default();
    let mut rate_changes = 0u64;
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
        let timeout = if active { next.saturating_sub(now_ns()) } else { 0 };
        let duration = libc::timespec {
            tv_sec: (timeout / 1_000_000_000) as _,
            tv_nsec: (timeout % 1_000_000_000) as _,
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
            libc::ppoll(
                fds.as_mut_ptr(),
                2,
                if active || telemetry { &duration } else { std::ptr::null() },
                std::ptr::null(),
            );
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
                // A different scene has no previous tick to extrapolate.
                midpoint = false;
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
            presenter.take();
            wl.hide();
            active = false;
            cadence = pacing::Cadence::default();
            current = None;
            subscribe(false);
            telemetry = true;
        }
        if !active && (tail > 0 || wheel.is_some()) {
            if let Some(g) = use_gpu {
                let mode = if args.direct_sdr {
                    ColorMode::SdrOnly
                } else if accelerated && args.hdr.is_none() {
                    luminance = wl.luminance()?;
                    if luminance.use_sdr(args.sdr_white_nits) {
                        ColorMode::PreferSdr
                    } else {
                        ColorMode::PreferScRgb
                    }
                } else {
                    ColorMode::PreferScRgb
                };
                let (d, s, i) = wl.show()?;
                info = i;
                match Presenter::open(g, d, s, i.w, i.h, accelerated, mode) {
                    Ok(view) => {
                        presenter = Some(view);
                    }
                    Err(e) => {
                        eprintln!("spell-overlay: {e}, selecting SDR");
                        wl.hide();
                        use_gpu = None;
                    }
                }
            }
            if presenter.is_none() {
                info = wl.show_assembly()?;
            }
            subscribe(true);
            active = true;
            telemetry = true;
            next = now_ns();
            midpoint = false;
        }
        let target = if accelerated && presenter.is_some() {
            forced.unwrap_or(if info.refresh_mhz >= 119_000 { 120 } else { 60 })
        } else {
            60
        };
        let fast = target == 120 && !cadence.limited && wheel.is_none();
        let hz = if fast { 120 } else { 60 };
        if telemetry {
            let stats = json!({"renderer":if accelerated{"solar"}else{"assembly"},"state":if active{"awake"}else{"asleep"},
                "wheel":wheel.as_ref().map(|w|json!({"hover":w.hover,"current":w.current,"center":w.center})),
                "inhibited":inhibited,"frames":frames,"casts":casts,"spell":current,
                "output_px":[info.w,info.h],"output_mhz":info.refresh_mhz,"hdr":presenter.as_ref().is_some_and(|v|v.hdr),
                "output_target_nits":luminance.target,"output_reference_nits":luminance.reference,
                "render_px":[width,width*9/16],"grid_px":[grid,grid*9/16],"direct":accelerated && presenter.is_some(),
                "native":presenter.as_ref().is_some_and(|v|v.native(width)),
                "present_mode":presenter.as_ref().map_or("shm",|p|if p.mailbox{"mailbox"}else{"fifo"}),
                "target_hz":target, "render_hz":if active { hz } else { 0 },
                "rate_changes":rate_changes,"subframes":subframes});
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
            midpoint = false;
        }
        let mut fraction = 0.;
        while next <= now && tail > 0 {
            if fast && midpoint {
                fraction = 0.5;
                next += STEP - STEP / 2;
                midpoint = false;
                continue;
            }
            fraction = 0.;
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
            } else if accelerated && unsafe { elemental_faded(sim.0) } {
                // The fixed-step shader envelope has reached exactly zero.
                // Drop the layer instead of blitting many transparent frames.
                tail = 0;
            } else {
                tail -= 1;
            }
            midpoint = fast;
            next += if fast { STEP / 2 } else { STEP };
        }
        if wheel.is_none() && tail == 0 {
            next = now;
            continue;
        }
        if wheel.is_none() && presenter.as_ref().is_some_and(|v| v.mailbox) {
            let period = if target == 120 { STEP / 2 } else { STEP };
            next = align(next, wl.latest_feedback(), period, lead.min(period - 900_000));
        }
        let effect = if wheel.is_some() { -1 } else { current.map(i32::from).unwrap_or(-2) };
        if let Some(view) = &presenter {
            let step = now_ns();
            let mut times = crate::hdr::FrameTimes::default();
            let solar = accelerated && wheel.is_none();
            subframes += u64::from(solar && fraction > 0.);
            wl.feedback(frames, effect, fraction > 0., now, hz);
            let result = if solar && view.native(width) {
                view.resolve(&mut times, |image, dst, done| unsafe {
                    elemental_resolve_to(sim.0, image.as_raw(), dst.as_raw(), done.as_raw(), peak, white, fraction)
                })
            } else {
                let direct = if solar {
                    let raw = unsafe { elemental_image(sim.0, peak, white, view.hdr, fraction) };
                    Some((Image::from_raw(raw), width))
                } else {
                    None
                };
                view.present(&mut times, direct, |dst| match &wheel {
                    Some(w) => w.draw(dst.cast(), view.hdr, peak, white, now),
                    None => unsafe { elemental_hdr(sim.0, dst, peak, white) },
                })
            };
            let finish = now_ns();
            if let Some(file) = trace.as_mut() {
                let _ = writeln!(
                    file,
                    "{frames},{effect},{},{now},{step},{},{},{},{finish},{hz}",
                    u8::from(fraction > 0.),
                    times.requested,
                    times.acquired,
                    times.submitted
                );
            }
            if let Err(e) = result {
                eprintln!("spell-overlay: {e}, falling back to SDR");
                presenter.take();
                wl.hide();
                active = false;
                cadence = pacing::Cadence::default();
                use_gpu = None;
                continue;
            }
            if solar && target == 120 && forced.is_none() && cadence.observe(finish.saturating_sub(now), wl.presentation_lag(finish), &mut next, &mut midpoint)
            {
                rate_changes += 1;
                telemetry = true;
            }
        } else {
            if !wl.present(frames, effect, now, |buf| {
                buf.len() >= 1280 * 720 * 4
                    && match &wheel {
                        Some(w) => w.draw(buf.as_mut_ptr().cast(), false, peak, white, now),
                        None => unsafe { elemental_present(sim.0, buf.as_mut_ptr()) },
                    }
            })? {
                // All three wl_shm images are owned by the compositor.
                continue;
            }
        }
        frames += 1;
    }
}
