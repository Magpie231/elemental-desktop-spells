//! spell-overlay: click-through HDR Vulkan overlay on the hero output.
//!
//! Asleep (no surface, no swapchain, no frames) until spell-daemon reports a
//! trace preview or a cast; asleep again as soon as the spell has played out
//! and the fluid grid is still, and at once when the inhibitor engages.

mod assets;
mod choreo;
mod gpu;
mod ktx;
mod aero;
mod hydro;
mod pyro;
mod render;
mod wl;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use spell_ipc::sock::{self, Conn};
use spell_ipc::firepath::{self, FirePath};
use spell_ipc::waterpath::{self, WaterPath};
use spell_ipc::windpath::{self, WindPath};
use spell_ipc::{ctx, now_ns, phase, winflag, Msg, PointerSamplePayload, SpellEventPayload, WindowRect, SPELL_DIRS, SPELL_FIRE, SPELL_KONSOLE_SUMMON, SPELL_WATER, SPELL_WIND};

use choreo::Cast;
use render::{FireDraw, FrameDesc, Light, Renderer, Spawn, Swap, POOL_SIZE};

/// Trace wisps keep trailing the cursor this long after a preview event.
const PREVIEW_HOLD_NS: u64 = 800_000_000;
/// Longest a shard lives (particles.comp: 1.2 s at life scale 1).
const SHARD_MAX_LIFE_NS: u64 = 1_250_000_000;
/// The fluid grid is asleep below this mean energy (kinetic + dye).
const ENERGY_SLEEP: f32 = 1e-4;
const CANCEL_FADE_S: f32 = 0.15;

struct Args {
    hero: String,
    assets: PathBuf,
    hdr: Option<bool>,
    peak_nits: f32,
    sdr_white_nits: f32,
    offscreen: Option<PathBuf>,
    size: (u32, u32),
    seed: u32,
    keys: Vec<f32>,
    raw_video: Option<PathBuf>,
    /// Offscreen: which spell to render, and stand-in window rects.
    spell: u16,
    rects: Vec<[i32; 4]>,
    /// Offscreen keyframes are composited over this sRGB colour.
    backdrop: [u8; 3],
    /// A binary PPM of the desktop behind the overlay, for the water to
    /// refract (see `load_backdrop`).
    backdrop_file: PathBuf,
}

fn usage() -> ! {
    eprintln!(
        "spell-overlay [options]\n\
         \x20 --hero NAME            hero output (default DP-1)\n\
         \x20 --assets DIR           spell assets directory (default: $SPELL_ASSETS or ./assets)\n\
         \x20 --hdr auto|on|off      scRGB FP16 swapchain when offered (default auto)\n\
         \x20 --peak-nits N          display peak for the highlight shoulder (default 1000)\n\
         \x20 --sdr-white-nits N     reference white (default 203)\n\
         \x20 --offscreen DIR        no window: render one cast at a fixed 120 Hz step, write\n\
         \x20                        keyframes (t_<s>s.ppm, SDR over black) and offscreen.json to DIR\n\
         \x20 --spell NAME           offscreen: 00_konsole_summon (default), 01_fire, 02_wind_smoke or 03_water_refraction (their replay sequences)\n\
         \x20 --size WxH --seed N    offscreen target size (default 3840x2160) and seed (4201; 4301 for 01_fire, 4401 for 02_wind_smoke, 4501 for 03_water_refraction)\n\
         \x20 --keys T,T,...         offscreen keyframe times in seconds (default 0.0,0.2,0.5,1.0,2.0)\n\
         \x20 --backdrop RRGGBB      offscreen: keyframes over this sRGB colour instead of black\n\
         \x20 --rects X,Y,W,H;...    offscreen: window rects in px (colliders and rim-light borders)\n\
         \x20 --raw-video FILE       offscreen: also write every frame to FILE (a FIFO, usually) as raw RGBA8, 120 fps"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        hero: "DP-1".into(),
        assets: std::env::var_os("SPELL_ASSETS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("assets")),
        hdr: None,
        peak_nits: 1000.0,
        sdr_white_nits: 203.0,
        offscreen: None,
        size: (3840, 2160),
        seed: 4201,
        keys: vec![0.0, 0.2, 0.5, 1.0, 2.0],
        raw_video: None,
        spell: SPELL_KONSOLE_SUMMON,
        rects: Vec::new(),
        backdrop: [0; 3],
        backdrop_file: sock::runtime_dir().join("backdrop.ppm"),
    };
    let (mut seed_set, mut keys_set) = (false, false);
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--hero" => a.hero = val(),
            "--assets" => a.assets = PathBuf::from(val()),
            "--hdr" => {
                a.hdr = match val().as_str() {
                    "auto" => None,
                    "on" => Some(true),
                    "off" => Some(false),
                    _ => usage(),
                }
            }
            "--peak-nits" => a.peak_nits = val().parse().unwrap_or_else(|_| usage()),
            "--sdr-white-nits" => a.sdr_white_nits = val().parse().unwrap_or_else(|_| usage()),
            "--offscreen" => a.offscreen = Some(PathBuf::from(val())),
            "--backdrop-file" => a.backdrop_file = PathBuf::from(val()),
            "--keys" => {
                a.keys = val().split(',').map(|k| k.parse().unwrap_or_else(|_| usage())).collect();
                keys_set = true;
            }
            "--backdrop" => {
                let v = u32::from_str_radix(&val(), 16).unwrap_or_else(|_| usage());
                a.backdrop = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
            }
            "--spell" => a.spell = spell_ipc::spell_from_name(&val()).unwrap_or_else(|| usage()),
            "--rects" => {
                a.rects = val()
                    .split(';')
                    .filter(|r| !r.is_empty())
                    .map(|r| {
                        let v: Vec<i32> = r.split(',').map(|n| n.trim().parse().unwrap_or_else(|_| usage())).collect();
                        <[i32; 4]>::try_from(v).unwrap_or_else(|_| usage())
                    })
                    .collect();
            }
            "--raw-video" => a.raw_video = Some(PathBuf::from(val())),
            "--seed" => {
                a.seed = val().parse().unwrap_or_else(|_| usage());
                seed_set = true;
            }
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').unwrap_or_else(|| usage());
                a.size = (w.parse().unwrap_or_else(|_| usage()), h.parse().unwrap_or_else(|_| usage()));
            }
            _ => usage(),
        }
    }
    if a.spell == SPELL_FIRE || a.spell == SPELL_WIND || a.spell == SPELL_WATER {
        if !seed_set {
            a.seed = match a.spell {
                SPELL_WATER => 4501,
                SPELL_WIND => 4401,
                _ => 4301,
            };
        }
        if !keys_set {
            a.keys = if a.spell == SPELL_WIND || a.spell == SPELL_WATER { vec![0.0, 0.3, 0.6, 0.8, 1.2, 2.0] } else { vec![0.0, 0.2, 0.5, 0.8, 1.0, 2.0] };
        }
    }
    a
}

/// What the IPC thread has received since the main loop last looked.
#[derive(Default)]
struct Inbox {
    pointer: Option<PointerSamplePayload>,
    /// Every sample since the main loop last looked, oldest first (the
    /// channelled stroke is laid out from all of them, not one per frame).
    path: Vec<PointerSamplePayload>,
    windows: Option<Vec<WindowRect>>,
    events: Vec<SpellEventPayload>,
    inhibited: Option<bool>,
    controls: Vec<String>,
    connected: bool,
    disconnected: bool,
    writer: Option<Conn>,
}

fn ipc_thread(inbox: Arc<Mutex<Inbox>>, wake_fd: i32) {
    let wake = || {
        let one = 1u64;
        unsafe { libc::write(wake_fd, &one as *const u64 as *const _, 8) };
    };
    loop {
        let Ok(conn) = Conn::connect(&sock::socket_path()) else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        {
            let mut g = inbox.lock().unwrap();
            g.connected = true;
            g.writer = conn.try_clone().ok();
        }
        // Asleep by default: no pointer stream until the overlay wakes.
        let _ = conn.send(&Msg::Control(json!({"cmd": "subscribe", "pointer": false}).to_string()), 0);
        loop {
            match conn.recv() {
                Ok(Some(m)) => {
                    let mut g = inbox.lock().unwrap();
                    match m {
                        Msg::Pointer(p) => {
                            g.pointer = Some(p);
                            if g.path.len() < 512 {
                                g.path.push(p);
                            }
                            continue;
                        }
                        Msg::Windows { rects, .. } => g.windows = Some(rects),
                        Msg::Event(e) => g.events.push(e),
                        Msg::Inhibitor(i) => g.inhibited = Some(i.inhibited != 0),
                        Msg::Control(s) => g.controls.push(s),
                    }
                    drop(g);
                    wake();
                }
                Err(e) if e.kind() == std::io::ErrorKind::InvalidData => continue,
                _ => break,
            }
        }
        {
            let mut g = inbox.lock().unwrap();
            g.connected = false;
            g.disconnected = true;
            g.writer = None;
        }
        wake();
        std::thread::sleep(Duration::from_secs(1));
    }
}

struct Running {
    cast: Cast,
    t0_ns: u64,
    spawned: u32,
    cancelled_ns: Option<u64>,
    first_frame_ms: Option<f32>,
    /// Onset to the first frame that draws the rift (the tear).
    first_tear_ms: Option<f32>,
}

/// What is playing, independent of where it is presented.
#[derive(Default)]
struct Stage {
    run: Option<Running>,
    pointer: [f32; 2],
    preview_until_ns: u64,
    last_wisp_ns: u64,
    pool_head: u32,
    shards_until_ns: u64,
    fluid_on: bool,
    fluid_fresh: bool,
    last_impulse_ns: u64,
    fire: pyro::Pyro,
    wind: aero::Aero,
    water: hydro::Hydro,
}

struct Plan {
    spawn: Spawn,
    impulses: Vec<render::Impulse>,
    half_life: [f32; 3],
    light: Light,
    sigil: Option<render::SigilDraw>,
    rift: Option<render::RiftDraw>,
    shard_opacity: f32,
    particles: bool,
    fluid: bool,
    clear_fluid: bool,
    finished: bool,
    fire: Option<pyro::Frame>,
    particle_drag: f32,
    particle_gravity: f32,
    vorticity: f32,
    buoyancy: f32,
    particle_bounce: [f32; 2],
}

impl Plan {
    fn desc<'a>(&'a self, dt: f32, rects: Option<&'a [[i32; 4]]>) -> FrameDesc<'a> {
        FrameDesc {
            dt,
            fluid: self.fluid,
            impulses: &self.impulses,
            half_life: self.half_life,
            rects,
            particles: self.particles,
            spawn: self.spawn,
            shard_opacity: self.shard_opacity,
            light: self.light,
            sigil: self.sigil,
            rift: self.rift,
            clear_fluid: self.clear_fluid,
            fire: self.fire.as_ref().map(|f| FireDraw { sprites: &f.sprites, burst: f.burst, lights: f.lights, haze_px: f.haze_px, haze_scroll: f.haze_scroll, haze_dir: f.haze_dir, wind: f.wind, water: f.water }),
            particle_drag: self.particle_drag,
            particle_gravity: self.particle_gravity,
            vorticity: self.vorticity,
            buoyancy: self.buoyancy,
            particle_bounce: self.particle_bounce,
        }
    }
}

impl Stage {
    fn active(&self, now: u64) -> bool {
        self.run.is_some() || self.fire.active() || self.wind.active() || self.water.active() || now < self.preview_until_ns || now < self.shards_until_ns || self.fluid_on
    }

    fn stop(&mut self) {
        self.run = None;
        self.preview_until_ns = 0;
        self.shards_until_ns = 0;
        self.fluid_on = false;
        self.fire.stop();
        self.wind.stop();
        self.water.stop();
    }

    fn start(&mut self, cast: Cast, t0_ns: u64) {
        self.run = Some(Running { cast, t0_ns, spawned: 0, cancelled_ns: None, first_frame_ms: None, first_tear_ms: None });
        self.preview_until_ns = 0;
        // One spell has the stage (they share the fluid grid and the pool).
        self.fire.stop();
        self.wind.stop();
        self.water.stop();
    }

    /// Decide what the frame at `now` contains. `fire` is the plume's
    /// native frame rate and the burst's frame count, `wind` the ribbon's
    /// and the slash's, when those sets are loaded.
    /// `water` is the stream's frame rate and the splash's frame count.
    fn plan(&mut self, now: u64, rift_frames: f32, fire: Option<(f32, f32)>, wind: Option<(f32, f32)>, water: Option<(f32, f32)>) -> Plan {
        let mut p = Plan {
            spawn: Spawn::default(),
            impulses: Vec::new(),
            half_life: [0.15, 0.11, 0.06],
            light: Light::default(),
            sigil: None,
            rift: None,
            shard_opacity: 0.25,
            particles: false,
            fluid: false,
            clear_fluid: false,
            finished: false,
            fire: None,
            // Rift shards: loosely coupled to the fluid, falling.
            particle_drag: 2.2,
            particle_gravity: 260.0,
            vorticity: 6.0,
            buoyancy: 900.0,
            particle_bounce: [0.0; 2],
        };
        if let Some(r) = self.run.as_mut() {
            let t = (now.saturating_sub(r.t0_ns)) as f32 * 1e-9;
            let fade = match r.cancelled_ns {
                Some(c) => 1.0 - ((now - c) as f32 * 1e-9 / CANCEL_FADE_S).min(1.0),
                None => 1.0,
            };
            let c = &r.cast;
            p.light = c.light(t);
            p.light.color.iter_mut().for_each(|v| *v *= fade);
            p.sigil = c.sigil(t).map(|mut s| {
                s.opacity *= fade;
                s
            });
            p.rift = c.rift(t, rift_frames).map(|mut q| {
                q.opacity *= fade;
                q
            });
            p.shard_opacity = fade;
            p.half_life = c.half_life(t);
            if r.cancelled_ns.is_none() {
                p.impulses = c.impulses(t);
                let due = c.shards_by(t);
                if due > r.spawned {
                    let h = c.sigil_h();
                    p.spawn = Spawn {
                        start: self.pool_head,
                        count: due - r.spawned,
                        origin: c.origin,
                        radii: [0.16 * h, 0.36 * h],
                        speed: 900.0 + 500.0 * (c.intensity * 0.5).clamp(0.0, 1.0),
                        seed: c.seed.wrapping_add(r.spawned),
                        life_scale: 1.0,
                        size_scale: 1.0,
                        ..Default::default()
                    };
                    r.spawned = due;
                }
            } else {
                p.half_life = [0.05, 0.04, 0.03];
            }
            if r.first_frame_ms.is_none() {
                r.first_frame_ms = Some((now.saturating_sub(r.t0_ns)) as f32 * 1e-6);
            }
            if r.first_tear_ms.is_none() && p.rift.is_some() {
                r.first_tear_ms = Some((now.saturating_sub(r.t0_ns)) as f32 * 1e-6);
            }
            p.finished = t >= choreo::T_END || fade <= 0.0;
        } else if let Some(mut f) = match (self.fire.active(), fire, self.wind.active(), wind, self.water.active(), water) {
            (true, Some((plume_fps, burst_frames)), _, _, _, _) => Some(self.fire.frame(now, self.pool_head, plume_fps, burst_frames)),
            (_, _, true, Some((ribbon_fps, slash_frames)), _, _) => Some(self.wind.frame(now, self.pool_head, ribbon_fps, slash_frames)),
            (_, _, _, _, true, Some((stream_fps, splash_frames))) => Some(self.water.frame(now, self.pool_head, stream_fps, splash_frames)),
            _ => None,
        } {
            p.spawn = f.spawn;
            p.impulses = std::mem::take(&mut f.impulses);
            p.half_life = f.half_life;
            p.light = f.light;
            p.shard_opacity = f.opacity;
            p.particle_drag = f.particle_drag;
            p.particle_gravity = f.particle_gravity;
            p.vorticity = f.vorticity;
            p.buoyancy = f.buoyancy;
            p.particle_bounce = f.particle_bounce;
            // The spell is over when the last cinder (or leaf) has gone too.
            p.finished = f.opacity <= 0.0 || (f.finished && now >= self.shards_until_ns && p.spawn.count == 0);
            p.fire = Some(f);
        } else if now < self.preview_until_ns && now - self.last_wisp_ns >= 16_000_000 {
            // TracePreview: faint shard wisps trailing the cursor.
            self.last_wisp_ns = now;
            p.spawn = Spawn { start: self.pool_head, count: 1, origin: self.pointer, radii: [6.0, 6.0], speed: 110.0, seed: (now / 1_000_000) as u32, life_scale: 0.45, size_scale: 0.45, ..Default::default() };
        }
        if p.spawn.count > 0 {
            self.pool_head = (self.pool_head + p.spawn.count) % POOL_SIZE;
            self.shards_until_ns = now + (SHARD_MAX_LIFE_NS as f32 * p.spawn.life_scale) as u64;
        }
        if !p.impulses.is_empty() {
            if !self.fluid_on {
                self.fluid_on = true;
                p.clear_fluid = true;
            }
            self.fluid_fresh = true;
            self.last_impulse_ns = now;
        }
        p.particles = now < self.shards_until_ns;
        p.fluid = self.fluid_on;
        p
    }

    /// Bookkeeping once the frame is submitted. `energy` is the read-back
    /// of the frame before.
    fn settle(&mut self, now: u64, energy: [f32; 2], finished: bool) {
        // Ignore the energy until a solve that includes the newest impulses has been measured.
        if self.fluid_on && now.saturating_sub(self.last_impulse_ns) > 100_000_000 {
            if self.fluid_fresh {
                self.fluid_fresh = false;
            } else if energy[0] + energy[1] < ENERGY_SLEEP {
                self.fluid_on = false;
            }
        }
        if finished {
            // End of the spell: whatever is left in the grid is cut.
            self.run = None;
            self.fluid_on = false;
            if self.fire.active() || self.wind.active() || self.water.active() {
                self.fire.finish();
                self.wind.finish();
                self.water.finish();
                self.shards_until_ns = 0;
            }
        }
    }
}

#[derive(Default)]
struct Stats {
    gpu_ms: Vec<f32>,
    interval_ms: Vec<f32>,
    wakes: u64,
    sleeps: u64,
    casts: u64,
    last_first_frame_ms: Option<f32>,
    last_wake_ms: Option<f32>,
    last_swapchain: Option<Value>,
    last_first_tear_ms: Option<f32>,
    last_cast_onset_ns: Option<u64>,
    /// When the layer surface and swapchain last came into being.
    last_wake_ns: Option<u64>,
    // 01_fire
    trails: u64,
    bursts: u64,
    last_trail_ns: Option<u64>,
    last_trail_first_frame_ms: Option<f32>,
    last_burst_ns: Option<u64>,
    last_burst_first_frame_ms: Option<f32>,
    // 02_wind_smoke
    wind_trails: u64,
    slashes: u64,
    last_wind_trail_ns: Option<u64>,
    last_wind_trail_first_frame_ms: Option<f32>,
    last_slash_ns: Option<u64>,
    last_slash_first_frame_ms: Option<f32>,
    // 03_water_refraction
    water_trails: u64,
    splashes: u64,
    last_water_trail_ns: Option<u64>,
    last_water_trail_first_frame_ms: Option<f32>,
    last_splash_ns: Option<u64>,
    last_splash_first_frame_ms: Option<f32>,
    /// The last stream had a grab of the desktop to refract.
    backdrop_grab: bool,
}

/// A picture of the desktop behind the overlay, for the water to refract: a
/// binary PPM (P6, maxval 255) of exactly the hero output's size, as RGBA
/// bytes. `max_age` rejects a file older than that: a stale picture of the
/// desktop must never be drawn. None if there is no usable file.
fn read_backdrop(path: &std::path::Path, w: u32, h: u32, max_age: Option<std::time::Duration>) -> Option<Vec<u8>> {
    if let Some(max) = max_age {
        let age = std::fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()?;
        if age > max {
            return None;
        }
    }
    let data = std::fs::read(path).ok()?;
    let (dims, body) = ppm_header(&data)?;
    if dims != (w, h) || body.len() != w as usize * h as usize * 3 {
        eprintln!("spell-overlay: {}: {}x{} with {} bytes does not fit the {w}x{h} output; ignored", path.display(), dims.0, dims.1, body.len());
        return None;
    }
    let mut rgba = Vec::with_capacity(body.len() / 3 * 4);
    for p in body.chunks_exact(3) {
        rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
    }
    Some(rgba)
}

/// Size and pixel bytes of a binary PPM with maxval 255.
fn ppm_header(data: &[u8]) -> Option<((u32, u32), &[u8])> {
    let mut pos = 0;
    let mut fields = Vec::new();
    while fields.len() < 4 {
        while pos < data.len() && data[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if data.get(pos) == Some(&b'#') {
            while pos < data.len() && data[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < data.len() && !data[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if start == pos {
            return None;
        }
        fields.push(std::str::from_utf8(&data[start..pos]).ok()?);
    }
    if fields[0] != "P6" || fields[3] != "255" {
        return None;
    }
    // One whitespace byte separates the header from the pixels.
    Some(((fields[1].parse().ok()?, fields[2].parse().ok()?), data.get(pos + 1..)?))
}

fn percentile(v: &[f32], p: f32) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    Some(s[((s.len() - 1) as f32 * p).round() as usize])
}

struct App {
    args: Args,
    wl: wl::Wl,
    renderer: Renderer,
    swap: Option<Swap>,
    inbox: Arc<Mutex<Inbox>>,
    // world
    inhibited: bool,
    rects: Vec<[i32; 4]>,
    rects_dirty: bool,
    stage: Stage,
    last_frame_ns: u64,
    stats: Stats,
}

impl App {
    fn send(&self, v: Value) {
        if let Some(w) = &self.inbox.lock().unwrap().writer {
            let _ = w.send(&Msg::Control(v.to_string()), 0);
        }
    }

    fn wants_frames(&self, now: u64) -> bool {
        !self.inhibited && self.stage.active(now)
    }

    fn wake(&mut self) -> Result<(), String> {
        let t = now_ns();
        let (display, surface, info) = self.wl.show()?;
        if (info.w, info.h) != (self.renderer.w, self.renderer.h) {
            return Err(format!("hero output is now {}x{}; restart spell-overlay", info.w, info.h));
        }
        let vk_surface = self.renderer.gpu.wl_surface(display, surface)?;
        let swap = self.renderer.create_swap(vk_surface, self.args.hdr.unwrap_or(true))?;
        self.stats.last_swapchain = Some(json!({"format": format!("{:?}", swap.format), "hdr": swap.hdr, "extent_px": [swap.extent.width, swap.extent.height]}));
        self.swap = Some(swap);
        self.rects_dirty = true;
        self.last_frame_ns = 0;
        self.stats.wakes += 1;
        self.stats.last_wake_ms = Some((now_ns() - t) as f32 * 1e-6);
        self.stats.last_wake_ns = Some(now_ns());
        self.send(json!({"cmd": "subscribe", "pointer": true}));
        Ok(())
    }

    fn sleep(&mut self) {
        if let Some(s) = self.swap.take() {
            self.renderer.destroy_swap(s);
            self.wl.hide();
            self.stats.sleeps += 1;
            self.send(json!({"cmd": "subscribe", "pointer": false}));
            self.write_telemetry();
        }
        self.stage.stop();
    }

    /// The water is about to stream: take the picture of the desktop it
    /// will refract, if something has just put one there (no older than
    /// 10 s). Without one the liquid only bends the spell's own layers.
    fn load_backdrop(&mut self) {
        let grab = read_backdrop(&self.args.backdrop_file, self.renderer.w, self.renderer.h, Some(std::time::Duration::from_secs(10)));
        let set = match &grab {
            Some(rgba) => self.renderer.set_backdrop(Some((rgba, self.renderer.w, self.renderer.h))),
            None if self.renderer.has_backdrop() => self.renderer.set_backdrop(None),
            None => Ok(()),
        };
        if let Err(e) = set {
            eprintln!("spell-overlay: backdrop not used: {e}");
        }
        self.stats.backdrop_grab = self.renderer.has_backdrop();
    }

    fn write_telemetry(&self) {
        let s = &self.stats;
        let pct = |v: &[f32]| json!({"p50": percentile(v, 0.5), "p95": percentile(v, 0.95), "p99": percentile(v, 0.99), "max": percentile(v, 1.0), "frames": v.len()});
        let out = json!({
            "state": if self.swap.is_some() { "awake" } else { "asleep" },
            "inhibited": self.inhibited,
            "gpu": self.renderer.gpu.device_name,
            "output_px": [self.renderer.w, self.renderer.h],
            "last_swapchain": s.last_swapchain,
            "asset_tier": self.renderer.assets.tier,
            "fire": {
                "asset_tier": self.renderer.assets.fire.as_ref().map(|f| f.tier.clone()),
                "trails": s.trails,
                "bursts": s.bursts,
                "last_trail_onset_ns": s.last_trail_ns,
                "last_trail_onset_to_first_frame_ms": s.last_trail_first_frame_ms,
                "last_burst_onset_ns": s.last_burst_ns,
                "last_burst_onset_to_first_frame_ms": s.last_burst_first_frame_ms,
            },
            "water": {
                "asset_tier": self.renderer.assets.water.as_ref().map(|f| f.tier.clone()),
                "trails": s.water_trails,
                "splashes": s.splashes,
                "last_trail_onset_ns": s.last_water_trail_ns,
                "last_trail_onset_to_first_frame_ms": s.last_water_trail_first_frame_ms,
                "last_splash_onset_ns": s.last_splash_ns,
                "last_splash_onset_to_first_frame_ms": s.last_splash_first_frame_ms,
                "backdrop_grab": s.backdrop_grab,
            },
            "wind": {
                "asset_tier": self.renderer.assets.wind.as_ref().map(|f| f.tier.clone()),
                "trails": s.wind_trails,
                "slashes": s.slashes,
                "last_trail_onset_ns": s.last_wind_trail_ns,
                "last_trail_onset_to_first_frame_ms": s.last_wind_trail_first_frame_ms,
                "last_slash_onset_ns": s.last_slash_ns,
                "last_slash_onset_to_first_frame_ms": s.last_slash_first_frame_ms,
            },
            "gpu_frame_ms": pct(&s.gpu_ms),
            "frame_interval_ms": pct(&s.interval_ms),
            "wakes": s.wakes,
            "sleeps": s.sleeps,
            "casts": s.casts,
            "last_wake_ms": s.last_wake_ms,
            "last_wake_ns": s.last_wake_ns,
            "last_cast_onset_to_first_frame_ms": s.last_first_frame_ms,
            "last_cast_onset_to_first_tear_frame_ms": s.last_first_tear_ms,
            "last_cast_onset_ns": s.last_cast_onset_ns,
        });
        let path = sock::runtime_dir().join("overlay_telemetry.json");
        let _ = std::fs::write(path, serde_json::to_string_pretty(&out).unwrap());
    }

    fn drain_inbox(&mut self) {
        let (pointer, path, windows, events, inhibited, controls, lost) = {
            let mut g = self.inbox.lock().unwrap();
            (g.pointer.take(), std::mem::take(&mut g.path), g.windows.take(), std::mem::take(&mut g.events), g.inhibited.take(), std::mem::take(&mut g.controls), std::mem::take(&mut g.disconnected))
        };
        if let Some(p) = pointer {
            self.stage.pointer = [p.x_px, p.y_px];
        }
        if let Some(w) = windows {
            // Colliders: windows on the hero output, in hero px.
            self.rects = w.iter().filter(|r| r.output_id == 0 && r.flags & winflag::COLLIDER_ENABLED != 0 && r.flags & winflag::MINIMIZED == 0).map(|r| [r.x_px, r.y_px, r.w_px, r.h_px]).collect();
            self.rects_dirty = true;
        }
        if let Some(i) = inhibited {
            self.inhibited = i;
        }
        if lost {
            // No daemon, no spells.
            self.stage.run = None;
            self.stage.preview_until_ns = 0;
            self.stage.fire.cancel(now_ns());
            self.stage.wind.cancel(now_ns());
            self.stage.water.cancel(now_ns());
        }
        let has_fire = self.renderer.assets.fire.is_some();
        let has_wind = self.renderer.assets.wind.is_some();
        let has_water = self.renderer.assets.water.is_some();
        for e in events {
            if e.spell_id == SPELL_WATER {
                if !has_water || self.stage.run.is_some() {
                    continue;
                }
                let at = [e.origin_x_px, e.origin_y_px];
                // param1 tells the timelines apart: 0 the stream, 1 the splash.
                match (e.phase, e.param1 > 0.5) {
                    (phase::SUSTAIN, false) => {
                        // One element has the stage (they share the pool and the sprite list).
                        if self.stage.fire.active() || self.stage.wind.active() {
                            self.stage.fire.stop();
                            self.stage.wind.stop();
                            self.stage.fluid_on = false;
                        }
                        if !self.stage.water.active() {
                            self.load_backdrop();
                        }
                        self.stage.water.ignite(e.timestamp_ns, at, e.seed);
                        self.stats.water_trails += 1;
                        self.stats.last_water_trail_ns = Some(e.timestamp_ns);
                        self.stats.last_water_trail_first_frame_ms = None;
                    }
                    (phase::DECAY, false) => self.stage.water.extinguish(now_ns()),
                    (phase::CAST_ONSET, true) => {
                        self.stage.water.splash(e.timestamp_ns, at, e.intensity, e.seed, &self.rects);
                        self.stats.splashes += 1;
                        self.stats.last_splash_ns = Some(e.timestamp_ns);
                        self.stats.last_splash_first_frame_ms = None;
                    }
                    (phase::CANCEL, _) => self.stage.water.cancel(now_ns()),
                    _ => {}
                }
                continue;
            }
            if e.spell_id == SPELL_WIND {
                if !has_wind || self.stage.run.is_some() {
                    continue;
                }
                let at = [e.origin_x_px, e.origin_y_px];
                // param1 tells the timelines apart: 0 the smoke trail, 1 the slash.
                match (e.phase, e.param1 > 0.5) {
                    (phase::SUSTAIN, false) => {
                        // One element has the stage (they share the grid and the pool).
                        if self.stage.fire.active() || self.stage.water.active() {
                            self.stage.fire.stop();
                            self.stage.water.stop();
                            self.stage.fluid_on = false;
                        }
                        self.stage.wind.ignite(e.timestamp_ns, at, e.seed);
                        self.stats.wind_trails += 1;
                        self.stats.last_wind_trail_ns = Some(e.timestamp_ns);
                        self.stats.last_wind_trail_first_frame_ms = None;
                    }
                    (phase::DECAY, false) => self.stage.wind.extinguish(now_ns()),
                    (phase::CAST_ONSET, true) => {
                        // param0 is the direction of the stroke, radians.
                        self.stage.wind.slash(e.timestamp_ns, at, e.param0, e.intensity, e.seed);
                        self.stats.slashes += 1;
                        self.stats.last_slash_ns = Some(e.timestamp_ns);
                        self.stats.last_slash_first_frame_ms = None;
                    }
                    (phase::CANCEL, _) => self.stage.wind.cancel(now_ns()),
                    _ => {}
                }
                continue;
            }
            if e.spell_id == SPELL_FIRE {
                if !has_fire || self.stage.run.is_some() {
                    continue;
                }
                let at = [e.origin_x_px, e.origin_y_px];
                // param1 tells the timelines apart: 0 the trail, 1 the burst.
                match (e.phase, e.param1 > 0.5) {
                    (phase::SUSTAIN, false) => {
                        if self.stage.wind.active() || self.stage.water.active() {
                            self.stage.wind.stop();
                            self.stage.water.stop();
                            self.stage.fluid_on = false;
                        }
                        self.stage.fire.ignite(e.timestamp_ns, at, e.seed);
                        self.stats.trails += 1;
                        self.stats.last_trail_ns = Some(e.timestamp_ns);
                        self.stats.last_trail_first_frame_ms = None;
                    }
                    (phase::DECAY, false) => self.stage.fire.extinguish(now_ns()),
                    (phase::CAST_ONSET, true) => {
                        self.stage.fire.ignite_burst(e.timestamp_ns, at, e.intensity, e.seed);
                        self.stats.bursts += 1;
                        self.stats.last_burst_ns = Some(e.timestamp_ns);
                        self.stats.last_burst_first_frame_ms = None;
                    }
                    (phase::CANCEL, _) => self.stage.fire.cancel(now_ns()),
                    _ => {}
                }
                continue;
            }
            if e.spell_id != SPELL_KONSOLE_SUMMON {
                continue;
            }
            match e.phase {
                phase::TRACE_PREVIEW => {
                    self.stage.fire.cancel(now_ns());
                    self.stage.wind.cancel(now_ns());
                    self.stage.water.cancel(now_ns());
                    self.stage.pointer = [e.origin_x_px, e.origin_y_px];
                    self.stage.preview_until_ns = now_ns() + PREVIEW_HOLD_NS;
                }
                phase::CAST_ONSET => {
                    self.stage.start(Cast { origin: [e.origin_x_px, e.origin_y_px], bbox_h: e.bbox_h_px, intensity: e.intensity, rotation: e.param1, seed: e.seed }, e.timestamp_ns);
                    self.stats.casts += 1;
                }
                phase::CANCEL => {
                    if let Some(r) = self.stage.run.as_mut() {
                        r.cancelled_ns.get_or_insert(now_ns());
                    }
                }
                // The other phases are derived from the onset time.
                _ => {}
            }
        }
        // After the events, so a stroke that starts in this batch is laid out.
        for p in path {
            if self.stage.water.active() {
                self.stage.water.pointer(p.timestamp_ns, [p.x_px, p.y_px], [p.vx_px_s, p.vy_px_s]);
            } else if self.stage.wind.active() {
                self.stage.wind.pointer(p.timestamp_ns, [p.x_px, p.y_px], [p.vx_px_s, p.vy_px_s]);
            } else if p.context_flags & ctx::CHANNELING != 0 || self.stage.fire.channeling() {
                self.stage.fire.pointer(p.timestamp_ns, [p.x_px, p.y_px], [p.vx_px_s, p.vy_px_s]);
            }
        }
        for c in controls {
            let Ok(v) = serde_json::from_str::<Value>(&c) else { continue };
            match v["cmd"].as_str() {
                Some("reload_assets") => match assets::Assets::load(&self.renderer.gpu, &self.args.assets) {
                    Ok(a) => {
                        eprintln!("spell-overlay: assets reloaded (tier {})", a.tier);
                        self.renderer.replace_assets(a);
                    }
                    Err(e) => eprintln!("spell-overlay: reload failed, keeping the loaded set: {e}"),
                },
                Some("dump_telemetry") => self.write_telemetry(),
                _ => {}
            }
        }
    }

    /// Build and present one frame. Returns false when the swapchain must be rebuilt.
    fn frame(&mut self) -> Result<bool, String> {
        let now = now_ns();
        let fb = self.renderer.feedback();
        if let Some(ms) = fb.gpu_ms {
            self.stats.gpu_ms.push(ms);
        }
        // Clamped monotonic dt: the first frame after waking uses one 120 Hz step.
        let dt = if self.last_frame_ns == 0 { 1.0 / 120.0 } else { ((now - self.last_frame_ns) as f32 * 1e-9).clamp(1.0 / 1000.0, 1.0 / 20.0) };
        if self.last_frame_ns != 0 {
            self.stats.interval_ms.push((now - self.last_frame_ns) as f32 * 1e-6);
        }
        self.last_frame_ns = now;
        for v in [&mut self.stats.gpu_ms, &mut self.stats.interval_ms] {
            if v.len() > 8192 {
                v.drain(..4096);
            }
        }

        let fire_meta = self.renderer.assets.fire.as_ref().map(|f| (f.plume.native_fps, f.burst.frame_count));
        let wind_meta = self.renderer.assets.wind.as_ref().map(|f| (f.ribbon.native_fps, f.slash.frame_count));
        let water_meta = self.renderer.assets.water.as_ref().map(|f| (f.stream.native_fps, f.splash.frame_count));
        let p = self.stage.plan(now, self.renderer.assets.rift.frame_count, fire_meta, wind_meta, water_meta);
        if let Some(ms) = self.stage.water.trail_first_frame_ms {
            self.stats.last_water_trail_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.water.burst.as_ref().and_then(|b| b.first_frame_ms) {
            self.stats.last_splash_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.wind.trail_first_frame_ms {
            self.stats.last_wind_trail_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.wind.burst.as_ref().and_then(|b| b.first_frame_ms) {
            self.stats.last_slash_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.fire.trail_first_frame_ms {
            self.stats.last_trail_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.fire.burst.as_ref().and_then(|b| b.first_frame_ms) {
            self.stats.last_burst_first_frame_ms.get_or_insert(ms);
        }
        if let Some(ms) = self.stage.run.as_ref().and_then(|r| r.first_frame_ms) {
            self.stats.last_first_frame_ms = Some(ms);
        }
        if let Some(r) = self.stage.run.as_ref() {
            self.stats.last_cast_onset_ns = Some(r.t0_ns);
            if r.first_tear_ms.is_some() {
                self.stats.last_first_tear_ms = r.first_tear_ms;
            }
        }
        let ok = self.renderer.frame(self.swap.as_ref().unwrap(), &p.desc(dt, self.rects_dirty.then_some(&self.rects[..])))?;
        self.rects_dirty = false;
        self.stage.settle(now, fb.energy, p.finished);
        Ok(ok)
    }
}

/// One cast rendered with no compositor: fixed 120 Hz steps on a virtual
/// clock, the same passes as the live path, composited through the SDR path.
fn offscreen(args: &Args, dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (w, h) = args.size;
    let gpu = gpu::Gpu::new()?;
    let assets = assets::Assets::load(&gpu, &args.assets)?;
    let mut r = Renderer::new(gpu, assets, w, h)?;
    r.clear_pool();
    let mut stage = Stage::default();
    stage.fire.set_scale(h as f32);
    stage.wind.set_scale(h as f32);
    stage.water.set_scale(h as f32);
    let base = 1_000_000_000u64;
    let water_meta = r.assets.water.as_ref().map(|f| (f.stream.native_fps, f.splash.frame_count));
    // 03_water_refraction: likewise (stream from 0, splash on the border
    // where the plunge stops, out 250 ms after the pointer rests).
    let water_path = (args.spell == SPELL_WATER).then(|| WaterPath::new(w as f32, h as f32, args.seed));
    let water_samples = water_path.map(|p| p.samples()).unwrap_or_default();
    let grab = if args.spell == SPELL_WATER { read_backdrop(&args.backdrop_file, w, h, None) } else { None };
    if let Some(rgba) = &grab {
        r.set_backdrop(Some((rgba, w, h)))?;
    }
    let fire_meta = r.assets.fire.as_ref().map(|f| (f.plume.native_fps, f.burst.frame_count));
    let wind_meta = r.assets.wind.as_ref().map(|f| (f.ribbon.native_fps, f.slash.frame_count));
    // 02_wind_smoke: likewise (smoke streams from 0, slash where the stroke
    // stops, out 250 ms after the pointer rests).
    let wind_path = (args.spell == SPELL_WIND).then(|| WindPath::new(w as f32, h as f32, args.seed));
    let wind_samples = wind_path.map(|p| p.samples()).unwrap_or_default();
    // 01_fire: the replay gesture on the virtual clock, with the events the
    // daemon derives from it (trail lit at 0, burst at the whip apex, out
    // 250 ms after the pointer rests).
    let fire_path = (args.spell == SPELL_FIRE).then(|| FirePath::new(w as f32, h as f32, args.seed));
    let fire_samples = fire_path.map(|p| p.samples()).unwrap_or_default();
    let (mut next_sample, mut burst_sent, mut out_sent) = (0usize, false, false);
    if let Some(s) = fire_samples.first() {
        if fire_meta.is_none() {
            return Err("the 01_fire asset set is not loaded".into());
        }
        stage.fire.ignite(base, [s.x, s.y], args.seed);
    } else if let Some(s) = wind_samples.first() {
        if wind_meta.is_none() {
            return Err("the 02_wind_smoke asset set is not loaded".into());
        }
        stage.wind.ignite(base, [s.x, s.y], args.seed);
    } else if let Some(s) = water_samples.first() {
        if water_meta.is_none() {
            return Err("the 03_water_refraction asset set is not loaded".into());
        }
        stage.water.ignite(base, [s.x, s.y], args.seed);
    } else {
        let cast = Cast { origin: [w as f32 * 0.5, h as f32 * 0.5], bbox_h: 560.0, intensity: 1.0, rotation: 0.0, seed: args.seed };
        stage.start(cast, base);
    }
    let step_ns = 1_000_000_000u64 / 120;
    let (mut gpu_ms, mut keys, mut idle_at) = (Vec::new(), Vec::new(), None);
    let mut rects_once = Some(args.rects.clone());
    let mut video = match &args.raw_video {
        Some(path) => Some(std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?),
        None => None,
    };
    for i in 0..=260u64 {
        let now = base + i * step_ns;
        let t = (i * step_ns) as f32 * 1e-9;
        let fb = r.feedback();
        gpu_ms.extend(fb.gpu_ms);
        if let Some(path) = &fire_path {
            let ts = (i * step_ns) as f64 * 1e-9;
            while next_sample < fire_samples.len() && fire_samples[next_sample].t <= ts {
                let (s, q) = (fire_samples[next_sample], fire_samples[next_sample.saturating_sub(1)]);
                let rate = path.rate_hz as f32;
                stage.fire.pointer(base + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * rate, (s.y - q.y) * rate]);
                next_sample += 1;
            }
            if !burst_sent && ts >= firepath::T_BURST {
                burst_sent = true;
                let a = path.apex();
                stage.fire.ignite_burst(base + (firepath::T_BURST * 1e9) as u64, [a.0, a.1], 1.4, args.seed);
            }
            if !out_sent && ts >= firepath::T_RELEASE + 0.25 {
                out_sent = true;
                stage.fire.extinguish(now);
            }
        }
        if let Some(path) = &wind_path {
            let ts = (i * step_ns) as f64 * 1e-9;
            while next_sample < wind_samples.len() && wind_samples[next_sample].t <= ts {
                let (s, q) = (wind_samples[next_sample], wind_samples[next_sample.saturating_sub(1)]);
                let rate = path.rate_hz as f32;
                stage.wind.pointer(base + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * rate, (s.y - q.y) * rate]);
                next_sample += 1;
            }
            if !burst_sent && ts >= windpath::T_SLASH {
                burst_sent = true;
                let (e, d) = (path.slash_end(), path.slash_dir());
                // Intensity as the daemon derives it from the stroke's speed (about 3950 px/s).
                stage.wind.slash(base + (windpath::T_SLASH * 1e9) as u64, [e.0, e.1], d.1.atan2(d.0), 1.65, args.seed);
            }
            if !out_sent && ts >= windpath::T_RELEASE + 0.25 {
                out_sent = true;
                stage.wind.extinguish(now);
            }
        }
        if let Some(path) = &water_path {
            let ts = (i * step_ns) as f64 * 1e-9;
            while next_sample < water_samples.len() && water_samples[next_sample].t <= ts {
                let (s, q) = (water_samples[next_sample], water_samples[next_sample.saturating_sub(1)]);
                let rate = path.rate_hz as f32;
                stage.water.pointer(base + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * rate, (s.y - q.y) * rate]);
                next_sample += 1;
            }
            if !burst_sent && ts >= waterpath::T_SPLASH {
                burst_sent = true;
                // As the daemon does: the stroke's end snapped onto the window's
                // top border if a stand-in window is there; intensity from the
                // plunge's speed (about 3700 px/s).
                let rects: Vec<[f32; 4]> = args.rects.iter().map(|r| [r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]).collect();
                let e = path.strike();
                let k = h as f32 / 2160.0;
                let top = rects.iter().filter(|r| e.0 >= r[0] && e.0 <= r[0] + r[2] && e.1 >= r[1] - 120.0 * k && e.1 <= r[1] + 40.0 * k).map(|r| r[1]).next();
                stage.water.splash(base + (waterpath::T_SPLASH * 1e9) as u64, [e.0, top.unwrap_or(e.1)], 1.55, args.seed, &args.rects);
            }
            if !out_sent && ts >= waterpath::T_RELEASE + 0.25 {
                out_sent = true;
                stage.water.extinguish(now);
            }
        }
        if !stage.active(now) {
            idle_at.get_or_insert(t);
        }
        let p = stage.plan(now, r.assets.rift.frame_count, fire_meta, wind_meta, water_meta);
        // Key frames: the first step at or past each key time.
        let key = args.keys.iter().copied().find(|k| t + 0.5 / 120.0 >= *k && !keys.iter().any(|(q, _): &(f32, f64)| q == k));
        let rects = rects_once.take();
        let px = r.frame_offscreen(&p.desc(1.0 / 120.0, rects.as_deref()), key.is_some() || video.is_some())?;
        stage.settle(now, fb.energy, p.finished);
        if let (Some(v), Some(px)) = (video.as_mut(), px.as_ref()) {
            use std::io::Write;
            v.write_all(px).map_err(|e| format!("raw video: {e}"))?;
        }
        let px = if key.is_some() { px } else { None };
        if let (Some(k), Some(px)) = (key, px) {
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.reserve(px.len() / 4 * 3);
            let mut lit = 0u64;
            for c in px.chunks_exact(4) {
                // Premultiplied over the backdrop (in the encoded domain, as
                // an sRGB compositor blends it).
                let keep = 255 - c[3] as u32;
                for i in 0..3 {
                    out.push((c[i] as u32 + (args.backdrop[i] as u32 * keep + 127) / 255).min(255) as u8);
                }
                lit += (c[3] > 0 || c[0] > 0 || c[1] > 0 || c[2] > 0) as u64;
            }
            let path = dir.join(format!("t_{k:.1}s.ppm"));
            std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
            keys.push((k, lit as f64 / (w as f64 * h as f64)));
        }
    }
    let pct = |p: f32| percentile(&gpu_ms, p);
    let report = json!({
        "mode": "offscreen",
        "spell": SPELL_DIRS[args.spell as usize],
        "window_rects_px": args.rects,
        "gpu": r.gpu.device_name,
        "size_px": [w, h],
        "seed": args.seed,
        "asset_tier": r.assets.tier,
        "step_hz": 120,
        "frames": 261,
        "gpu_frame_ms": {"p50": pct(0.5), "p95": pct(0.95), "p99": pct(0.99), "max": pct(1.0), "frames": gpu_ms.len()},
        "idle_at_s": idle_at,
        "keyframes": keys.iter().map(|(k, cov)| json!({"t_s": k, "covered_fraction": cov})).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    std::fs::write(dir.join("offscreen.json"), &text).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}

fn main() {
    let args = parse_args();
    if let Some(dir) = args.offscreen.clone() {
        if let Err(e) = offscreen(&args, &dir) {
            die(&e);
        }
        return;
    }
    let wl = wl::Wl::connect(&args.hero).unwrap_or_else(|e| die(&e));
    let info = wl.hero_info().unwrap_or_else(|| die("no outputs"));
    let gpu = gpu::Gpu::new().unwrap_or_else(|e| die(&e));
    let assets = assets::Assets::load(&gpu, &args.assets).unwrap_or_else(|e| die(&e));
    eprintln!(
        "spell-overlay: {} on {}x{} ({}), assets tier {} (01_fire: {}, 02_wind_smoke: {}, 03_water_refraction: {})",
        gpu.device_name,
        info.w,
        info.h,
        args.hero,
        assets.tier,
        assets.fire.as_ref().map(|f| f.tier.as_str()).unwrap_or("not loaded"),
        assets.wind.as_ref().map(|f| f.tier.as_str()).unwrap_or("not loaded"),
        assets.water.as_ref().map(|f| f.tier.as_str()).unwrap_or("not loaded")
    );
    let mut renderer = Renderer::new(gpu, assets, info.w, info.h).unwrap_or_else(|e| die(&e));
    renderer.hdr_peak = (args.peak_nits / args.sdr_white_nits).max(1.0);
    renderer.clear_pool();

    let wake_fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    {
        let inbox = inbox.clone();
        std::thread::Builder::new().name("ipc".into()).spawn(move || ipc_thread(inbox, wake_fd)).unwrap();
    }

    let mut app = App {
        args,
        wl,
        renderer,
        swap: None,
        inbox,
        inhibited: false,
        rects: Vec::new(),
        rects_dirty: true,
        stage: Stage::default(),
        last_frame_ns: 0,
        stats: Stats::default(),
    };
    app.stage.fire.set_scale(app.renderer.h as f32);
    app.stage.wind.set_scale(app.renderer.h as f32);
    app.stage.water.set_scale(app.renderer.h as f32);
    app.write_telemetry();

    loop {
        if app.swap.is_none() {
            // Asleep: block until the daemon or the compositor has something to say.
            let mut fds = [libc::pollfd { fd: app.wl.fd(), events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: wake_fd, events: libc::POLLIN, revents: 0 }];
            unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        }
        let mut drained = 0u64;
        unsafe { libc::read(wake_fd, &mut drained as *mut u64 as *mut _, 8) };
        if let Err(e) = app.wl.pump() {
            die(&e);
        }
        app.drain_inbox();
        let want = app.wants_frames(now_ns());
        if want && app.swap.is_none() {
            if let Err(e) = app.wake() {
                eprintln!("spell-overlay: cannot show the overlay: {e}");
                app.sleep();
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        }
        if app.swap.is_some() {
            if !want || app.wl.closed() {
                app.sleep();
                continue;
            }
            match app.frame() {
                Ok(true) => {}
                Ok(false) => {
                    // Output mode changed under us: rebuild on the next wake.
                    app.sleep();
                }
                Err(e) => {
                    eprintln!("spell-overlay: {e}");
                    app.sleep();
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        }
    }
}

fn die(msg: &str) -> ! {
    eprintln!("spell-overlay: {msg}");
    std::process::exit(1)
}
