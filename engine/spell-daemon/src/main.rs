//! spell-daemon: pointer ingestion, gesture recognition, fullscreen
//! inhibitor, KWin bridge and cast choreography.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use spell_daemon::bridge::{Bridge, BridgeEvt};
use spell_daemon::fire;
use spell_daemon::fusion::Fusion;
use spell_daemon::gesture::{self, Cast, Outcome, Recognizer, MODE_BARE, MODE_CHORD, P2};
use spell_daemon::inhibitor::{self, ProcInfo};
use spell_daemon::input::{self, InputCtl, RawMotion};
use spell_daemon::kinematics::Kinematics;
use spell_daemon::sfx::Sfx;
use spell_daemon::timeline::{self, Running, Step};
use spell_daemon::wheel::Wheel;
use spell_daemon::wind;
use spell_daemon::world::World;
use spell_daemon::{server, Evt};
use spell_ipc::sock::{self, Conn, Listener};
use spell_ipc::{
    buttons, ctx, fnv1a64, now_ns, phase, InhibitorStatePayload, Msg, PointerSamplePayload, SpellEventPayload, SPELL_CONFLUENCE, SPELL_DIRS, SPELL_FIRE,
    SPELL_KONSOLE_SUMMON, SPELL_WATER, SPELL_WIND,
};

/// Pointer samples go out at most this often (1000 Hz); faster devices are coalesced.
const MIN_SAMPLE_NS: u64 = 900_000;
/// No device report for this long means the pointer is at rest.
const REST_NS: u64 = 20_000_000;
const INHIBITED_POLL: Duration = Duration::from_millis(500);
const IDLE_WAKE: Duration = Duration::from_secs(5);

struct Args {
    hero: String,
    chord: u32,
    freehand: bool,
    spawn: Option<Vec<String>>,
    bridge: bool,
    audio: bool,
    evdev: bool,
    assets: PathBuf,
    /// The channelled element at start: `SPELL_FIRE` or `SPELL_WIND`.
    element: u16,
}

fn usage() -> ! {
    eprintln!(
        "spell-daemon [options]\n\
         \x20 --hero NAME        hero output (default DP-1)\n\
         \x20 --chord side|rmb|none  rune drag-chord button (default side = BTN_SIDE)\n\
         \x20 --freehand         also allow bare-desktop freehand gestures without holding a side button\n\
         \x20 --element fire|wind|water|confluence  what a channelled stroke conjures (default fire;\n\
         \x20                    change it later with: spell-ctl element NAME)\n\
         \x20 --summon-cmd CMD   command spawned on cast (default: konsole)\n\
         \x20 --no-spawn         do not spawn anything on cast\n\
         \x20 --no-bridge        do not load the KWin bridge script (replay-only testing)\n\
         \x20 --no-audio         do not open an audio stream\n\
         \x20 --no-evdev         do not read input devices (replay only; for nested test sessions)\n\
         \x20 --assets DIR       spell assets directory (default: $SPELL_ASSETS or ./assets)\n\
         \x20 --status           print the running daemon's status and exit"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        hero: "DP-1".into(),
        chord: buttons::SIDE_BACK,
        freehand: false,
        spawn: Some(vec!["konsole".into()]),
        bridge: true,
        audio: true,
        evdev: true,
        assets: std::env::var_os("SPELL_ASSETS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("assets")),
        element: SPELL_FIRE,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--hero" => a.hero = val(),
            "--chord" => {
                a.chord = match val().as_str() {
                    "side" => buttons::SIDE_BACK,
                    "rmb" => buttons::RMB,
                    "none" => 0,
                    _ => usage(),
                }
            }
            "--freehand" => a.freehand = true,
            "--summon-cmd" => a.spawn = Some(val().split_whitespace().map(String::from).collect()),
            "--no-spawn" => a.spawn = None,
            "--no-bridge" => a.bridge = false,
            "--no-audio" => a.audio = false,
            "--no-evdev" => a.evdev = false,
            "--element" => a.element = element_from(&val()).unwrap_or_else(|| usage()),
            "--assets" => a.assets = PathBuf::from(val()),
            "--status" => {
                let code = std::process::Command::new(std::env::current_exe().unwrap().with_file_name("spell-ctl"))
                    .arg("status")
                    .status()
                    .map(|s| s.code().unwrap_or(1))
                    .unwrap_or(1);
                std::process::exit(code);
            }
            _ => usage(),
        }
    }
    a
}

struct ActiveCast {
    id: u64,
    run: Running,
    seed: u32,
    origin: (f32, f32),
    bbox: (f32, f32),
    intensity: f32,
    confidence: f32,
    rotation: f32,
    target_hash: u64,
}

/// `fire`, `wind` or a spell directory name to the channelled element.
fn element_from(name: &str) -> Option<u16> {
    match name {
        "fire" => Some(SPELL_FIRE),
        "water" => Some(SPELL_WATER),
        "confluence" => Some(SPELL_CONFLUENCE),
        "wind" | "smoke" => Some(SPELL_WIND),
        n => spell_ipc::spell_from_name(n).filter(|s| *s == SPELL_FIRE || *s == SPELL_WIND || *s == SPELL_WATER || *s == SPELL_CONFLUENCE),
    }
}

/// The Ignition Burst or Wind Slash that is playing out.
struct FireBurst {
    /// Its `Decay` step and its end, seconds after the launch.
    decay_s: f64,
    end_s: f64,
    /// Direction of a Wind Slash, radians (`param0` of its events).
    angle: f32,
    id: u64,
    t0_ns: u64,
    seed: u32,
    origin: (f32, f32),
    intensity: f32,
    decay_sent: bool,
}

struct Replay {
    /// Only this spell reacts to the injected samples (`None`: all of them).
    spell: Option<u16>,
    seed: u32,
    force_bare: bool,
    last: Option<(f32, f32)>,
    /// QA: keep the trace bed sounding until this time (`hold_preview`).
    hold_bed_until_ns: u64,
    last_hold_ns: u64,
}

struct Core {
    args: Args,
    world: World,
    fusion: Fusion,
    kin: Kinematics,
    recog: Recognizer,
    input: Arc<InputCtl>,
    bridge: Option<Bridge>,
    sfx: Sfx,
    clients: HashMap<u32, Conn>,
    /// Clients that asked not to receive the pointer stream.
    no_pointer: std::collections::HashSet<u32>,
    seq: u32,
    // pointer
    buttons: u32,
    pend: (f64, f64),
    last_sample_ns: u64,
    last_raw_ns: u64,
    moving: bool,
    last_pos_px: (f32, f32),
    evdev_seen: bool,
    replay: Option<Replay>,
    // inhibitor
    reason_flags: u32,
    manual_pause: bool,
    proc_cache: Option<(u32, ProcInfo)>,
    inhibit_changes: u64,
    // 01_fire
    fire: fire::Channel,
    fire_id: u64,
    orbiting: bool,
    prev_buttons: u32,
    wheel: Option<Wheel>,
    fire_burst: Option<FireBurst>,
    fire_bursts: u64,
    last_burst: Value,
    /// The selected element, including the latched Confluence mode.
    /// They share the channelling state above; one is active at a time.
    element: u16,
    /// A replay of the other element switched it; put back when it has played out.
    element_restore: Option<u16>,
    slash: wind::Slash,
    slashes: u64,
    last_slash: Value,
    // casts
    cast: Option<ActiveCast>,
    summon_target: u64,
    next_cast_id: u64,
    casts: u64,
    last_cast: Value,
    // stats
    start_ns: u64,
    rate_window: (u64, u32),
    sample_rate_hz: u32,
}

impl Core {
    fn inhibited(&self) -> bool {
        self.reason_flags != 0
    }

    fn broadcast(&mut self, m: &Msg) {
        let bytes = m.encode(self.seq);
        self.seq = self.seq.wrapping_add(1);
        let mut dead = Vec::new();
        let is_pointer = matches!(m, Msg::Pointer(_));
        for (id, c) in &self.clients {
            if is_pointer && self.no_pointer.contains(id) {
                continue;
            }
            match c.send_bytes(&bytes, true) {
                Ok(()) => {}
                // A full queue drops this datagram for that client only.
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => dead.push(*id),
            }
        }
        for id in dead {
            self.clients.remove(&id);
        }
    }

    fn send_to(&mut self, id: u32, m: &Msg) {
        let bytes = m.encode(self.seq);
        self.seq = self.seq.wrapping_add(1);
        if let Some(c) = self.clients.get(&id) {
            let _ = c.send_bytes(&bytes, true);
        }
    }

    fn inhibitor_msg(&self) -> Msg {
        Msg::Inhibitor(InhibitorStatePayload {
            timestamp_ns: now_ns(),
            inhibited: self.inhibited() as u8,
            reserved: [0; 3],
            reason_flags: self.reason_flags,
        })
    }

    fn windows_msg(&self) -> Msg {
        Msg::Windows {
            timestamp_ns: now_ns(),
            rects: self.world.rects(self.summon_target),
        }
    }

    fn close_wheel(&mut self) {
        if self.wheel.take().is_some() {
            self.broadcast(&Msg::Control(json!({"cmd":"spell_wheel","center":null}).to_string()));
            self.kin.rest();
            self.recog.reset();
        }
    }

    // Track a middle-button hold independently of stroke recognition.
    // Choosing another element cancels a latched orbit via set_element.
    // A neutral release leaves the current orbit alone.
    fn wheel_input(&mut self, pressed: u32, output: u8, x: f32, y: f32) -> bool {
        let middle = self.buttons & buttons::MMB != 0;
        if !middle && self.wheel.is_none() {
            return false;
        }
        if output != 0 || self.inhibited() || !x.is_finite() || !y.is_finite() {
            self.close_wheel();
            return true;
        }
        let (w, h) = self.world.hero_size_px();
        let point = [x * 1280. / w.max(1.), y * 720. / h.max(1.)];
        if pressed & buttons::MMB != 0 {
            if self.fire.channeling() {
                self.cancel_fire();
            }
            self.slash.reset();
            self.recog.reset();
            self.kin.rest();
            let wheel = Wheel::open(point);
            self.wheel = Some(wheel);
            self.broadcast(&wheel.message(self.element));
        } else if let Some(mut wheel) = self.wheel {
            let changed = wheel.update(point);
            if middle {
                self.wheel = Some(wheel);
                if changed {
                    self.broadcast(&wheel.message(self.element));
                }
            } else {
                self.close_wheel();
                if let Some(id) = wheel.hover {
                    self.element_restore = None;
                    self.set_element(id);
                }
            }
        }
        true
    }

    // ---- pointer -------------------------------------------------------

    fn on_raw(&mut self, m: RawMotion) {
        if self.inhibited() || self.replay.is_some() {
            return;
        }
        self.evdev_seen = true;
        let btn_changed = m.buttons != self.buttons;
        self.buttons = m.buttons;
        let (mx, my) = self.fusion.on_rel(m.t_ns, m.dx, m.dy);
        self.pend.0 += mx;
        self.pend.1 += my;
        self.last_raw_ns = m.t_ns;
        if !btn_changed && m.t_ns.saturating_sub(self.last_sample_ns) < MIN_SAMPLE_NS {
            return;
        }
        if !self.fusion.is_init() {
            // No absolute position until the first KWin anchor.
            self.pend = (0.0, 0.0);
            return;
        }
        let (gx, gy) = (self.fusion.x, self.fusion.y);
        let (dx, dy) = std::mem::take(&mut self.pend);
        self.sample(m.t_ns, gx, gy, dx, dy, None);
    }

    fn on_anchor(&mut self, x: f64, y: f64) {
        if self.inhibited() || self.replay.is_some() {
            return;
        }
        let t = now_ns();
        let prev = (self.fusion.x, self.fusion.y);
        let was_init = self.fusion.is_init();
        self.fusion.on_anchor(t, x, y);
        if self.wheel.is_some() {
            let (px, py) = self.world.to_hero_px(self.fusion.x, self.fusion.y);
            self.wheel_input(0, self.world.output_at(self.fusion.x, self.fusion.y), px, py);
        }
        // Without readable evdev devices the anchors are the only pointer
        // source: degraded to compositor rate, and buttons are unknown.
        if !self.evdev_seen && was_init {
            self.last_raw_ns = t;
            self.sample(t, x, y, x - prev.0, y - prev.1, None);
        }
    }

    /// One pointer sample through kinematics, IPC, audio and the recogniser.
    /// `forced` carries replay context (seed, force-bare).
    fn sample(&mut self, t_ns: u64, gx: f64, gy: f64, dx: f64, dy: f64, forced: Option<bool>) {
        let scale = self.world.hero().map(|h| h.scale).unwrap_or(1.0);
        let d = self.kin.update(t_ns, dx * scale, dy * scale);
        let (x, y) = self.world.to_hero_px(gx, gy);
        let output = self.world.output_at(gx, gy);
        let pressed = self.buttons & !self.prev_buttons;
        self.prev_buttons = self.buttons;
        if self.wheel_input(pressed, output, x, y) {
            self.last_sample_ns = t_ns;
            self.last_pos_px = (x, y);
            self.moving = false;
            return;
        }
        let bare = forced.unwrap_or(false) || self.world.over_bare_desktop(gx, gy);
        let chord = self.args.chord != 0 && self.buttons & self.args.chord != 0 && self.buttons & buttons::LMB == 0;
        let mut flags = 0;
        if bare {
            flags |= ctx::OVER_BARE_DESKTOP;
        }
        if chord {
            flags |= ctx::CHORD_ACTIVE;
        }
        if forced.is_some() {
            flags |= ctx::REPLAY_SYNTHETIC;
        }
        // Live spells require holding a mouse side button by default
        // (BTN_SIDE for discrete runes, BTN_EXTRA for elemental channeling).
        // Bare-desktop freehand is opt-in (--freehand) or synthetic replay.
        let allow_freehand = forced.is_some() || self.args.freehand;
        let only = self.replay.as_ref().and_then(|r| r.spell);
        let element = self.element;
        let fire_on = only.is_none_or(|s| s == element) && self.cast.is_none() && !self.inhibited();
        let fire_chord = self.buttons & buttons::SIDE_FWD != 0 && self.buttons & buttons::LMB == 0 && self.args.chord != buttons::SIDE_FWD && output == 0;
        let fire_eligible = allow_freehand && output == 0 && bare && self.buttons & !buttons::SIDE_FWD == 0;
        // In side-button mode, release is an intentional flourish. Keep
        // spontaneous velocity triggers for freehand strokes and replays.

        // Confluence latches on the rising edge of BTN_EXTRA. Only a new
        // right press can collapse it. Releasing the thumb leaves it orbiting.
        let fusion = fire_on && element == SPELL_CONFLUENCE;
        let orbit_start = fusion && !self.orbiting && fire_chord && pressed & buttons::SIDE_FWD != 0;
        let converge = fusion && self.orbiting && output == 0 && pressed & buttons::RMB != 0;
        let released = fire_on && !allow_freehand && !fire_chord && self.fire.channeling();
        let fire_action = if fusion {
            if orbit_start {
                self.orbiting = true;
                Some(fire::Action::Ignite)
            } else if converge {
                self.orbiting = false;
                Some(fire::Action::Extinguish)
            } else {
                None
            }
        } else if released {
            self.fire.reset();
            Some(fire::Action::Extinguish)
        } else if fire_on {
            self.fire.push(fire::Sample {
                t: t_ns as f64 * 1e-9,
                speed: d.speed(),
                // A whip detonates the fire; the wind's cast is the slash below.
                jerk: if element != SPELL_WIND && (allow_freehand || !fire_chord) {
                    d.jerk
                } else {
                    0.0
                },
                eligible: fire_eligible,
                chord: fire_chord,
            })
        } else {
            None
        };
        let slash = if fire_on && element == SPELL_WIND {
            self.slash.scale = 2160.0 / self.world.hero_size_px().1.max(1.0);
            self.slash.push(t_ns as f64 * 1e-9, (x, y), d.speed(), fire_eligible || fire_chord)
        } else {
            None
        };
        if self.fire.channeling() || self.orbiting {
            flags |= ctx::CHANNELING;
        }
        self.last_sample_ns = t_ns;
        self.moving = true;
        self.last_pos_px = (x, y);
        self.count_sample(t_ns);
        let p = PointerSamplePayload {
            timestamp_ns: t_ns,
            x_px: x,
            y_px: y,
            vx_px_s: d.vx,
            vy_px_s: d.vy,
            ax_px_s2: d.ax,
            ay_px_s2: d.ay,
            jerk_px_s3: d.jerk,
            curl_rad_s: d.curl,
            buttons_mask: self.buttons,
            context_flags: flags,
            output_id: output,
            ..Default::default()
        };
        self.broadcast(&Msg::Pointer(p));
        let mode = if output != 0 {
            0
        } else if chord {
            MODE_CHORD
        } else if allow_freehand && bare && self.buttons == 0 {
            MODE_BARE
        } else {
            0
        };
        let width = self.world.hero_size_px().0;
        self.sfx.pointer(
            d.speed(),
            d.jerk,
            (x / width).clamp(0.0, 1.0),
            mode != 0 || self.fire.channeling() || self.orbiting,
        );
        if let Some(a) = fire_action {
            self.on_fire(a, t_ns, (x, y), d.speed());
        }
        if converge {
            self.on_fire(fire::Action::Burst, t_ns, (x, y), d.speed());
        }
        if released && output == 0 && self.buttons == 0 && self.fire_burst.is_none() && slash.is_none() {
            self.on_fire(fire::Action::Burst, t_ns, (x, y), d.speed());
        }
        if let Some(h) = slash {
            self.on_slash(h, t_ns);
        }

        if only.is_some_and(|s| s != SPELL_KONSOLE_SUMMON) {
            return;
        }
        match self.recog.push(t_ns as f64 * 1e-9, x, y, mode) {
            Some(Outcome::Preview { at, confidence, .. }) => self.on_preview(t_ns, at, confidence),
            Some(Outcome::Cast(c)) => self.on_cast(t_ns, c),
            None => {}
        }
    }

    // ---- 01_fire and 02_wind_smoke (the channelled element) ---------------

    fn fire_event(&self, id: u64, index: u64, ph: u8, ts: u64, at: (f32, f32), seed: u32, intensity: f32, duration: f32, burst: bool) -> SpellEventPayload {
        SpellEventPayload {
            event_id: (id << 8) | index,
            timestamp_ns: ts,
            spell_id: self.element,
            phase: ph,
            seed,
            origin_x_px: at.0,
            origin_y_px: at.1,
            intensity,
            duration_sec: duration,
            // param1 tells the two timelines apart: 0 the trail, 1 the burst.
            param1: if burst { 1.0 } else { 0.0 },
            ..Default::default()
        }
    }

    fn fire_seed(&self, t_ns: u64) -> u32 {
        match &self.replay {
            Some(r) => r.seed,
            None => (fnv1a64(&format!("fire:{t_ns}")) & 0xffff_ffff) as u32,
        }
    }

    fn on_fire(&mut self, a: fire::Action, t_ns: u64, at: (f32, f32), speed: f32) {
        let intensity = (speed / 1600.0).clamp(0.0, 2.0);
        match a {
            fire::Action::Ignite => {
                self.fire_id = self.next_cast_id;
                self.next_cast_id += 1;
                self.sfx.channel(self.element, true);
                let e = self.fire_event(self.fire_id, 1, phase::SUSTAIN, t_ns, at, self.fire_seed(t_ns), intensity, 0.0, false);
                self.broadcast(&Msg::Event(e));
            }
            fire::Action::Extinguish => {
                self.sfx.channel(self.element, false);
                let e = self.fire_event(self.fire_id, 2, phase::DECAY, t_ns, at, 0, 0.0, 0.0, false);
                self.broadcast(&Msg::Event(e));
            }
            fire::Action::Burst => {
                let seed = self.fire_seed(t_ns);
                let width = self.world.hero_size_px().0;
                // Audio first: it has the tightest budget (25 ms to onset).
                self.sfx.cast(self.element, (at.0 / width).clamp(0.0, 1.0), seed, intensity);
                let id = self.next_cast_id;
                self.next_cast_id += 1;
                for (i, ph) in [(1, phase::CAST_ONSET), (2, phase::IMPACT)] {
                    let e = self.fire_event(id, i, ph, t_ns, at, seed, intensity, fire::BURST_END_S as f32, true);
                    self.broadcast(&Msg::Event(e));
                }
                self.fire_burst = Some(FireBurst {
                    decay_s: fire::BURST_DECAY_S,
                    end_s: fire::BURST_END_S,
                    angle: 0.0,
                    id,
                    t0_ns: t_ns,
                    seed,
                    origin: at,
                    intensity,
                    decay_sent: false,
                });
                self.fire_bursts += 1;
                self.last_burst = json!({
                    "id": id, "t_ns": t_ns, "seed": seed, "origin_px": [at.0, at.1], "speed_px_s": speed,
                    "replay": self.replay.is_some(),
                });
                eprintln!("spell-daemon: ignition burst {}", self.last_burst);
            }
        }
    }

    /// Wind Slash: the stroke `h` just ended at `t_ns`.
    fn on_slash(&mut self, h: wind::Hit, t_ns: u64) {
        let seed = self.fire_seed(t_ns);
        let intensity = (h.speed / 2400.0).clamp(0.0, 2.0);
        let width = self.world.hero_size_px().0;
        let angle = h.dir.1.atan2(h.dir.0);
        // Audio first: it has the tightest budget (25 ms to onset).
        self.sfx.cast(SPELL_WIND, (h.to.0 / width).clamp(0.0, 1.0), seed, intensity);
        let id = self.next_cast_id;
        self.next_cast_id += 1;
        for (i, ph) in [(1, phase::CAST_ONSET), (2, phase::IMPACT)] {
            let mut e = self.fire_event(id, i, ph, t_ns, h.to, seed, intensity, wind::SLASH_END_S as f32, true);
            e.param0 = angle;
            self.broadcast(&Msg::Event(e));
        }
        self.fire_burst = Some(FireBurst {
            decay_s: wind::SLASH_DECAY_S,
            end_s: wind::SLASH_END_S,
            angle,
            id,
            t0_ns: t_ns,
            seed,
            origin: h.to,
            intensity,
            decay_sent: false,
        });
        self.slashes += 1;
        self.last_slash = json!({
            "id": id, "t_ns": t_ns, "seed": seed, "origin_px": [h.to.0, h.to.1], "from_px": [h.from.0, h.from.1],
            "direction": [h.dir.0, h.dir.1], "angle_rad": angle, "stroke_ms": h.duration_s * 1e3, "speed_px_s_at_2160p": h.speed,
            "replay": self.replay.is_some(),
        });
        eprintln!("spell-daemon: wind slash {}", self.last_slash);
    }

    /// Time-driven half: the idle dwell, a stroke that stopped dead, and the
    /// burst's (or slash's) Decay step.
    fn advance_fire(&mut self, now: u64) {
        if self.buttons & buttons::SIDE_FWD == 0 && self.fire.tick(now as f64 * 1e-9).is_some() {
            self.on_fire(fire::Action::Extinguish, now, self.last_pos_px, 0.0);
        }
        if self.element == SPELL_WIND && self.cast.is_none() && !self.inhibited() {
            if let Some(h) = self.slash.tick(now as f64 * 1e-9) {
                self.on_slash(h, now);
            }
        }
        if let Some(b) = self.fire_burst.as_mut() {
            let decay_ns = b.t0_ns + (b.decay_s * 1e9) as u64;
            let (id, seed, origin, intensity, tail, angle) = (b.id, b.seed, b.origin, b.intensity, (b.end_s - b.decay_s) as f32, b.angle);
            let send = !b.decay_sent && now >= decay_ns;
            b.decay_sent |= send;
            if now >= b.t0_ns + (b.end_s * 1e9) as u64 {
                self.fire_burst = None;
            }
            if send {
                let mut e = self.fire_event(id, 3, phase::DECAY, decay_ns, origin, seed, intensity, tail, true);
                e.param0 = angle;
                self.broadcast(&Msg::Event(e));
            }
        }
        if self.replay.is_none() && !self.orbiting && !self.fire.channeling() && self.fire_burst.is_none() {
            if let Some(e) = self.element_restore.take() {
                self.element = e;
            }
        }
    }

    /// Put the fire out at once (inhibitor, or the rift takes the stage).
    fn cancel_fire(&mut self) {
        if self.orbiting || self.fire.channeling() || self.fire_burst.is_some() {
            let e = self.fire_event(self.fire_id, 0xff, phase::CANCEL, now_ns(), self.last_pos_px, 0, 0.0, 0.0, false);
            self.broadcast(&Msg::Event(e));
            self.sfx.cancel(self.element);
        }
        self.fire.reset();
        self.orbiting = false;
        self.slash.reset();
        self.fire_burst = None;
    }

    /// Switch the channelled element; whatever is burning goes out first.
    fn set_element(&mut self, element: u16) {
        if element != self.element {
            self.cancel_fire();
            self.element = element;
        }
    }

    fn count_sample(&mut self, t_ns: u64) {
        if t_ns.saturating_sub(self.rate_window.0) >= 1_000_000_000 {
            self.sample_rate_hz = self.rate_window.1;
            self.rate_window = (t_ns, 0);
        }
        self.rate_window.1 += 1;
    }

    fn rest_check(&mut self, now: u64) {
        if self.moving && now.saturating_sub(self.last_raw_ns.max(self.last_sample_ns)) >= REST_NS && self.replay.is_none() {
            self.moving = false;
            self.pend = (0.0, 0.0);
            self.kin.rest();
            // One closing sample so consumers see the velocity return to zero.
            let p = PointerSamplePayload {
                timestamp_ns: now,
                x_px: self.last_pos_px.0,
                y_px: self.last_pos_px.1,
                buttons_mask: self.buttons,
                ..Default::default()
            };
            self.broadcast(&Msg::Pointer(p));
            let width = self.world.hero_size_px().0;
            self.sfx.pointer(0.0, 0.0, (self.last_pos_px.0 / width).clamp(0.0, 1.0), false);
        }
    }

    // ---- spell ---------------------------------------------------------

    fn event(&self, c: &ActiveCast, step: &Step, ts: u64, index: u64) -> SpellEventPayload {
        SpellEventPayload {
            // Events of one cast share the upper bits; the low byte is the step.
            event_id: (c.id << 8) | index,
            timestamp_ns: ts,
            target_window_hash: c.target_hash,
            spell_id: spell_ipc::SPELL_KONSOLE_SUMMON,
            phase: step.phase,
            output_id: 0,
            seed: c.seed,
            origin_x_px: c.origin.0,
            origin_y_px: c.origin.1,
            bbox_w_px: c.bbox.0,
            bbox_h_px: c.bbox.1,
            intensity: c.intensity,
            duration_sec: step.duration,
            param0: c.confidence,
            param1: c.rotation,
        }
    }

    fn on_preview(&mut self, t_ns: u64, at: P2, confidence: f32) {
        if self.cast.is_some() || self.inhibited() {
            return;
        }
        // The vertical 8 is being drawn: the rift has the stage.
        self.cancel_fire();
        let e = SpellEventPayload {
            event_id: self.next_cast_id << 8,
            timestamp_ns: t_ns,
            spell_id: spell_ipc::SPELL_KONSOLE_SUMMON,
            phase: phase::TRACE_PREVIEW,
            seed: self.replay.as_ref().map(|r| r.seed).unwrap_or(0),
            origin_x_px: at.x,
            origin_y_px: at.y,
            intensity: 0.25,
            duration_sec: 0.0,
            param0: confidence,
            ..Default::default()
        };
        self.sfx.preview();
        self.broadcast(&Msg::Event(e));
    }

    fn on_cast(&mut self, t_ns: u64, c: Cast) {
        if self.inhibited() {
            return;
        }
        self.cancel_fire();
        // SPEC section 3: the sigil is drawn at the gesture height, 420..760 px.
        let sigil_h = c.bbox_h.clamp(420.0, 760.0);
        let origin = self.world.clamp_origin(c.origin.x, c.origin.y, sigil_h * 0.5);
        let id = self.next_cast_id;
        self.next_cast_id += 1;
        let seed = match &self.replay {
            Some(r) => r.seed,
            None => (fnv1a64(&format!("{t_ns}:{id}")) & 0xffff_ffff) as u32,
        };
        let intensity = (c.mean_speed / 1600.0).clamp(0.0, 2.0);
        let width = self.world.hero_size_px().0;
        // Audio first: it has the tightest budget (25 ms to onset).
        self.sfx.cast(SPELL_KONSOLE_SUMMON, (origin.0 / width).clamp(0.0, 1.0), seed, intensity);
        self.cast = Some(ActiveCast {
            id,
            run: Running::new(t_ns),
            seed,
            origin,
            bbox: (c.bbox_w, c.bbox_h),
            intensity,
            confidence: c.confidence,
            rotation: c.rotation,
            target_hash: 0,
        });
        self.summon_target = 0;
        self.casts += 1;
        self.advance_cast(t_ns);

        let armed = self.bridge.as_ref().is_some_and(|b| {
            b.arm_next_window_summon(
                "org.kde.konsole",
                timeline::SUMMON_EFFECT,
                origin.0 as f64,
                origin.1 as f64,
                timeline::SUMMON_DURATION,
                timeline::SUMMON_TTL,
                seed,
            )
        });
        let mut spawned = false;
        if let Some(cmd) = &self.args.spawn {
            match std::process::Command::new(&cmd[0]).args(&cmd[1..]).stdin(std::process::Stdio::null()).spawn() {
                Ok(mut child) => {
                    spawned = true;
                    // Reap it whenever it exits.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                Err(e) => eprintln!("spell-daemon: cannot spawn {}: {e}", cmd[0]),
            }
        }
        self.last_cast = json!({
            "id": id, "t_ns": t_ns, "seed": seed, "origin_px": [origin.0, origin.1],
            "bbox_px": [c.bbox_w, c.bbox_h], "confidence": c.confidence, "rotation_rad": c.rotation,
            "mean_speed_px_s": c.mean_speed, "stroke_sec": c.duration, "template": c.template,
            "mode": if c.mode == MODE_CHORD { "chord" } else { "bare_desktop" },
            "replay": self.replay.is_some(), "kwin_armed": armed, "spawned": spawned,
        });
        eprintln!("spell-daemon: cast {}", self.last_cast);
    }

    /// Send every timeline step that is due.
    fn advance_cast(&mut self, now: u64) {
        let Some(mut c) = self.cast.take() else { return };
        for step in c.run.poll(now) {
            let idx = timeline::KONSOLE_SUMMON.iter().position(|s| s.phase == step.phase).unwrap_or(0) as u64 + 1;
            let ts = c.run.t0_ns + (step.at * 1e9) as u64;
            let e = self.event(&c, &step, ts, idx);
            self.broadcast(&Msg::Event(e));
        }
        if c.run.finished_at(now) {
            if self.summon_target != 0 {
                self.summon_target = 0;
                let m = self.windows_msg();
                self.broadcast(&m);
            }
        } else {
            self.cast = Some(c);
        }
    }

    fn cancel_cast(&mut self) {
        if let Some(c) = self.cast.take() {
            let step = Step {
                at: 0.0,
                phase: phase::CANCEL,
                duration: 0.0,
            };
            let e = self.event(&c, &step, now_ns(), 0xff);
            self.broadcast(&Msg::Event(e));
            self.sfx.cancel(SPELL_KONSOLE_SUMMON);
            self.summon_target = 0;
        }
    }

    fn on_summon(&mut self, uuid: &str, completed: bool) {
        let Some(mut c) = self.cast.take() else { return };
        let hash = fnv1a64(uuid);
        if completed {
            if let Some(step) = c.run.impact_now() {
                let e = self.event(&c, &step, now_ns(), 4);
                self.broadcast(&Msg::Event(e));
            }
            self.summon_target = 0;
        } else {
            c.target_hash = hash;
            self.summon_target = hash;
        }
        self.cast = Some(c);
        let m = self.windows_msg();
        self.broadcast(&m);
    }

    // ---- inhibitor -----------------------------------------------------

    fn recompute_inhibit(&mut self, refresh_proc: bool) {
        if refresh_proc {
            self.proc_cache = None;
        }
        let cache = std::cell::Cell::new(self.proc_cache);
        let flags = inhibitor::evaluate(
            &self.world,
            |pid| match cache.get() {
                Some((p, info)) if p == pid => info,
                _ => {
                    let info = inhibitor::proc_info(pid);
                    cache.set(Some((pid, info)));
                    info
                }
            },
            self.manual_pause,
        );
        self.proc_cache = cache.get();
        if flags == self.reason_flags {
            return;
        }
        let was = self.inhibited();
        self.reason_flags = flags;
        let now_inhibited = self.inhibited();
        if was != now_inhibited {
            self.inhibit_changes += 1;
            if now_inhibited {
                self.close_wheel();
                self.cancel_cast();
                self.cancel_fire();
                self.recog.reset();
                self.kin.rest();
                self.moving = false;
            }
            self.sfx.set_inhibited(now_inhibited);
            self.input.set_paused(now_inhibited);
            if let Some(b) = &self.bridge {
                b.cursor_wanted.store(!now_inhibited, Ordering::Relaxed);
            }
            eprintln!(
                "spell-daemon: {} ({})",
                if now_inhibited { "inhibited" } else { "active" },
                spell_ipc::inhibit::describe(flags)
            );
        }
        let m = self.inhibitor_msg();
        self.broadcast(&m);
    }

    // ---- clients -------------------------------------------------------

    fn status(&self, audio_spell: u16) -> Value {
        let cpu = std::fs::read_to_string("/proc/self/stat")
            .ok()
            .and_then(|s| {
                let rest = s.rsplit_once(") ")?.1.to_string();
                let f: Vec<&str> = rest.split_whitespace().collect();
                let ticks = f.get(11)?.parse::<f64>().ok()? + f.get(12)?.parse::<f64>().ok()?;
                Some(ticks / unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64)
            })
            .unwrap_or(0.0);
        let source = if self.replay.is_some() {
            "replay"
        } else if self.evdev_seen || self.input.devices.load(Ordering::Relaxed) > 0 {
            "evdev"
        } else if self.world.connected {
            "kwin_cursor_fallback"
        } else {
            "none"
        };
        let area = self.world.workarea_px();
        json!({
            "status": "ok",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol_version": spell_ipc::VERSION,
            "uptime_sec": (now_ns() - self.start_ns) as f64 * 1e-9,
            "cpu_sec": cpu,
            "inhibited": self.inhibited(),
            "reason_flags": self.reason_flags,
            "reasons": spell_ipc::inhibit::describe(self.reason_flags),
            "inhibit_transitions": self.inhibit_changes,
            "poll": if self.inhibited() { "2 Hz" } else { "event-driven" },
            "pointer": {
                "source": source,
                "evdev_devices": self.input.devices.load(Ordering::Relaxed),
                "evdev_permission_denied": self.input.denied.load(Ordering::Relaxed),
                "sample_rate_hz": if self.moving { self.sample_rate_hz } else { 0 },
                "counts_to_px_gain": self.fusion.gain,
                "position_px": [self.last_pos_px.0, self.last_pos_px.1],
                "chord_button_mask": self.args.chord,
            },
            "kwin": {
                "bridge_connected": self.world.connected,
                "hero": self.world.hero().map(|h| json!({"name": h.name, "w": h.w * h.scale, "h": h.h * h.scale, "scale": h.scale})),
                "workarea_px": [area.0, area.1, area.2, area.3],
                "windows": self.world.snap.wins.len(),
                "active_class": self.world.active().map(|w| w.class.clone()),
                "summon_effect_version": self.bridge.as_ref().and_then(|b| b.summon_version()),
            },
            "clients": self.clients.len(),
            "casts": self.casts,
            "cast_active": self.cast.is_some(),
            "cooldown": self.recog.in_cooldown(now_ns() as f64 * 1e-9),
            "last_cast": self.last_cast,
            "wheel": self.wheel.map(|w|json!({"hover":w.hover})),
            "orbiting": self.orbiting,
            "element": SPELL_DIRS[self.element as usize],
            "water": {
                "channeling": self.element == SPELL_WATER && self.fire.channeling(),
                "splash_active": self.element == SPELL_WATER && self.fire_burst.is_some(),
            },
            "wind": {
                "channeling": self.element == SPELL_WIND && self.fire.channeling(),
                "slash_active": self.element == SPELL_WIND && self.fire_burst.is_some(),
                "slashes": self.slashes,
                "cooldown": self.slash.in_cooldown(now_ns() as f64 * 1e-9),
                "last_slash": self.last_slash,
            },
            "fire": {
                "channeling": self.element == SPELL_FIRE && self.fire.channeling(),
                "burst_active": self.element == SPELL_FIRE && self.fire_burst.is_some(),
                "bursts": self.fire_bursts,
                "cooldown": self.fire.in_cooldown(now_ns() as f64 * 1e-9),
                "last_burst": self.last_burst,
            },
            "audio": self.sfx.status(audio_spell),
        })
    }

    fn on_control(&mut self, id: u32, text: &str) {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return };
        let reply = |ok: bool, cmd: &str| Msg::Control(json!({ "reply": cmd, "ok": ok }).to_string());
        match v["cmd"].as_str().unwrap_or("") {
            "status" => {
                // "spell" picks whose mixer telemetry is reported under "audio".
                let spell = v["spell"].as_str().and_then(spell_ipc::spell_from_name).unwrap_or(SPELL_KONSOLE_SUMMON);
                let s = Msg::Control(self.status(spell).to_string());
                self.send_to(id, &s);
            }
            "subscribe" => {
                if v["pointer"] == false {
                    self.no_pointer.insert(id);
                } else {
                    self.no_pointer.remove(&id);
                }
                self.send_to(id, &reply(true, "subscribe"));
            }
            "pause" | "resume" => {
                self.manual_pause = v["cmd"] == "pause";
                self.recompute_inhibit(false);
                self.send_to(id, &reply(true, "pause"));
            }
            "inject_replay_start" => {
                let ok = !self.inhibited();
                if ok {
                    self.kin = Kinematics::new();
                    self.recog.reset();
                    self.close_wheel();
                    self.buttons = 0;
                    self.prev_buttons = 0;
                    self.cancel_fire();
                    let spell = v["spell"].as_str().and_then(spell_ipc::spell_from_name);
                    // A replay of the other element conjures that one, then hands back.
                    if let Some(e) =
                        spell.filter(|s| (*s == SPELL_FIRE || *s == SPELL_WIND || *s == SPELL_WATER || *s == SPELL_CONFLUENCE) && *s != self.element)
                    {
                        self.element_restore.get_or_insert(self.element);
                        self.element = e;
                    }
                    self.replay = Some(Replay {
                        spell,
                        seed: v["seed"].as_u64().unwrap_or(0) as u32,
                        force_bare: v["force_bare"].as_bool().unwrap_or(true),
                        last: None,
                        hold_bed_until_ns: 0,
                        last_hold_ns: 0,
                    });
                }
                self.send_to(id, &reply(ok, "inject_replay_start"));
            }
            // QA aid (pan and loop-wrap check): sustain the trace bed for
            // `duration` seconds of an injected replay, whatever is drawn.
            "hold_preview" => {
                let ok = match self.replay.as_mut() {
                    Some(r) => {
                        r.hold_bed_until_ns = now_ns() + (v["duration"].as_f64().unwrap_or(0.0).clamp(0.0, 30.0) * 1e9) as u64;
                        true
                    }
                    None => false,
                };
                self.send_to(id, &reply(ok, "hold_preview"));
            }
            "cancel_orbit" => {
                if self.element == SPELL_CONFLUENCE {
                    self.cancel_fire();
                }
                self.send_to(id, &reply(true, "cancel_orbit"));
            }
            "spell_wheel" => {} // display state originates only in this daemon
            "set_element" => {
                self.close_wheel();
                let e = v["element"].as_str().and_then(element_from);
                if let Some(e) = e {
                    self.element_restore = None;
                    self.set_element(e);
                }
                self.send_to(id, &reply(e.is_some(), "set_element"));
            }
            "inject_replay_stop" => {
                // A trail still burning goes out by its own dwell.
                self.close_wheel();
                self.buttons = 0;
                self.prev_buttons = 0;
                self.replay = None;
                self.kin = Kinematics::new();
                self.recog.reset();
                self.moving = false;
                self.send_to(id, &reply(true, "inject_replay_stop"));
            }
            // Debug aid for overlay work: run the spell without drawing it.
            "cast" => {
                let (w, h) = self.world.hero_size_px();
                let x = v["x"].as_f64().map(|x| x as f32).unwrap_or(w * 0.5);
                let y = v["y"].as_f64().map(|y| y as f32).unwrap_or(h * 0.5);
                let ok = !self.inhibited() && self.cast.is_none();
                if ok {
                    let c = Cast {
                        t: 0.0,
                        origin: P2 { x, y },
                        bbox_w: 280.0,
                        bbox_h: 560.0,
                        confidence: 1.0,
                        rotation: 0.0,
                        mean_speed: 1600.0,
                        duration: 0.9,
                        template: 1,
                        mode: gesture::MODE_BARE,
                    };
                    self.on_cast(now_ns(), c);
                }
                self.send_to(id, &reply(ok, "cast"));
            }
            "reload_assets" => {
                self.sfx.reload();
                self.broadcast(&Msg::Control(text.to_string()));
            }
            // Anything else (set_debug_overlay, ...) is for the overlay.
            _ => self.broadcast(&Msg::Control(text.to_string())),
        }
    }

    fn on_replay_sample(&mut self, p: PointerSamplePayload) {
        let Some(r) = self.replay.as_mut() else { return };
        if p.context_flags & ctx::REPLAY_SYNTHETIC == 0 {
            return;
        }
        let last = r.last.replace((p.x_px, p.y_px)).unwrap_or((p.x_px, p.y_px));
        let force = r.force_bare;
        let now = now_ns();
        let hold = now < r.hold_bed_until_ns && now - r.last_hold_ns >= 200_000_000;
        if hold {
            r.last_hold_ns = now;
        }
        self.buttons = p.buttons_mask;
        let scale = self.world.hero().map(|h| h.scale).unwrap_or(1.0);
        let (gx, gy) = self.world.from_hero_px(p.x_px, p.y_px);
        let (dx, dy) = ((p.x_px - last.0) as f64 / scale, (p.y_px - last.1) as f64 / scale);
        self.last_raw_ns = p.timestamp_ns;
        self.sample(p.timestamp_ns, gx, gy, dx, dy, Some(force));
        if hold {
            self.sfx.preview();
        }
    }

    fn handle(&mut self, e: Evt) -> bool {
        match e {
            Evt::Raw(m) => self.on_raw(m),
            Evt::PointerReset => {
                if self.replay.is_none() {
                    self.close_wheel();
                    self.buttons = 0;
                    self.prev_buttons = 0;
                    if self.fire.channeling() {
                        self.cancel_fire();
                    }
                }
            }
            Evt::Bridge(BridgeEvt::Cursor(x, y)) => self.on_anchor(x, y),
            Evt::Bridge(BridgeEvt::Windows(json)) => match self.world.update(&json) {
                Ok(()) => {
                    if let Some(b) = self.world.bounds() {
                        self.fusion.set_bounds(b);
                    }
                    let m = self.windows_msg();
                    self.broadcast(&m);
                    self.recompute_inhibit(false);
                }
                Err(e) => eprintln!("spell-daemon: bad bridge snapshot: {e}"),
            },
            Evt::Bridge(BridgeEvt::SummonStarted(u)) => self.on_summon(&u, false),
            Evt::Bridge(BridgeEvt::SummonCompleted(u)) => self.on_summon(&u, true),
            Evt::NewClient(id, conn) => {
                self.clients.insert(id, conn);
                // A new client starts from the current state.
                let (i, w) = (self.inhibitor_msg(), self.windows_msg());
                self.send_to(id, &i);
                self.send_to(id, &w);
                if let Some(wheel) = self.wheel {
                    self.send_to(id, &wheel.message(self.element));
                }
            }
            Evt::Client(id, Msg::Control(text)) => self.on_control(id, &text),
            Evt::Client(_, Msg::Pointer(p)) => self.on_replay_sample(p),
            Evt::Client(..) => {}
            Evt::ClientGone(id) => {
                self.clients.remove(&id);
                self.no_pointer.remove(&id);
            }
            Evt::Quit => return false,
        }
        true
    }

    fn next_wait(&self, now: u64) -> Duration {
        let mut wait = if self.inhibited() { INHIBITED_POLL } else { IDLE_WAKE };
        let mut until = |deadline: u64| wait = wait.min(Duration::from_nanos(deadline.saturating_sub(now)));
        if let Some(d) = self.cast.as_ref().and_then(|c| c.run.next_deadline_ns()) {
            until(d);
        }
        if let Some(d) = self.fire.deadline().filter(|_| self.buttons & buttons::SIDE_FWD == 0) {
            until((d * 1e9) as u64 + 1_000_000);
        }
        if let Some(d) = self.slash.deadline() {
            until((d * 1e9) as u64 + 1_000_000);
        }
        if let Some(b) = &self.fire_burst {
            until(b.t0_ns + ((if b.decay_sent { b.end_s } else { b.decay_s }) * 1e9) as u64);
        }
        if self.moving && self.replay.is_none() {
            until(self.last_raw_ns.max(self.last_sample_ns) + REST_NS);
        }
        wait
    }
}

fn main() {
    let args = parse_args();

    // Take SIGINT/SIGTERM on a dedicated thread so shutdown unloads the KWin script.
    let (tx, rx) = mpsc::channel::<Evt>();
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut sig = 0;
            libc::sigwait(&set, &mut sig);
            let _ = tx.send(Evt::Quit);
        });
    }

    let path = sock::socket_path();
    let listener = match Listener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("spell-daemon: cannot bind {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    {
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("ipc-accept".into())
            .spawn(move || server::run(listener, tx))
            .unwrap();
    }

    let input = InputCtl::new();
    if args.evdev {
        let (ctl, tx) = (input.clone(), tx.clone());
        std::thread::Builder::new().name("evdev".into()).spawn(move || input::run(ctl, tx)).unwrap();
    }

    let mut bridge = None;
    if args.bridge {
        match Bridge::connect(tx.clone()) {
            Ok(mut b) => {
                if let Err(e) = b.load_script(&args.hero) {
                    eprintln!("spell-daemon: {e}");
                }
                bridge = Some(b);
            }
            Err(e) => eprintln!("spell-daemon: session bus unavailable ({e}); no window data, no summon hook"),
        }
    }
    drop(tx);

    let sfx = Sfx::new(&args.assets, args.audio);
    let mut core = Core {
        world: World::new(&args.hero),
        fusion: Fusion::default(),
        kin: Kinematics::new(),
        recog: Recognizer::new(gesture::Config::default()),
        input,
        bridge,
        sfx,
        clients: HashMap::new(),
        no_pointer: Default::default(),
        seq: 0,
        buttons: 0,
        pend: (0.0, 0.0),
        last_sample_ns: 0,
        last_raw_ns: 0,
        moving: false,
        last_pos_px: (0.0, 0.0),
        evdev_seen: false,
        replay: None,
        reason_flags: 0,
        manual_pause: false,
        proc_cache: None,
        inhibit_changes: 0,
        fire: fire::Channel::default(),
        fire_id: 0,
        orbiting: false,
        prev_buttons: 0,
        wheel: None,
        fire_burst: None,
        fire_bursts: 0,
        last_burst: Value::Null,
        element: args.element,
        element_restore: None,
        slash: wind::Slash::default(),
        slashes: 0,
        last_slash: Value::Null,
        cast: None,
        summon_target: 0,
        next_cast_id: 1,
        casts: 0,
        last_cast: Value::Null,
        start_ns: now_ns(),
        rate_window: (0, 0),
        sample_rate_hz: 0,
        args,
    };
    eprintln!("spell-daemon: listening on {}", path.display());

    loop {
        let wait = core.next_wait(now_ns());
        match rx.recv_timeout(wait) {
            Ok(e) => {
                if !core.handle(e) {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if core.inhibited() {
                    // The 2 Hz poll: has the game gone away without a window event?
                    core.recompute_inhibit(true);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = now_ns();
        core.rest_check(now);
        core.advance_cast(now);
        core.advance_fire(now);
    }
    eprintln!("spell-daemon: shutting down");
    // Dropping the bridge unloads the KWin script; dropping the listener
    // (owned by its thread) is left to process exit, so remove the socket here.
    drop(core);
    let _ = std::fs::remove_file(&path);
}
