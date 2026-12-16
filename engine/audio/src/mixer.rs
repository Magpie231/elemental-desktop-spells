//! The DSP graph. Pure and allocation-free while rendering, so it runs
//! unchanged in the audio callback and in offline tests.
//!
//! Signal flow:
//!   onset (round-robin, micro-pitch) ─ pan + Haas ─┐
//!   accent_whoosh (timeline + jerk)  ─ pan + Haas ─┤
//!   loop_bed ─ pitch ─ low-pass ─ balance + Haas ──┼─ master ─ soft clip ─ out
//!   tail_decay (stereo)             ───────────────┤
//!   sub_weight (mono, dead centre, never pitched) ─┘
//! Pitch, cutoff and the bed/whoosh balance follow live cursor speed; pan and
//! Haas delay follow cursor X; the cast timeline is counted in output frames,
//! so every stem lands sample-accurately relative to the onset.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, SQRT_2};
use std::sync::Arc;

use crate::manifest::{Bank, Sample};

/// SPEC section 3 timeline, seconds after cast onset.
pub const T_WHOOSH: f64 = 0.18;
pub const T_XFADE_START: f64 = 0.85;
pub const T_XFADE_END: f64 = 1.05;
pub const T_END: f64 = 2.00;

/// TracePreview "filtered air shimmer" level: -24 dB.
const PREVIEW_GAIN: f32 = 0.0631;
/// The shimmer fades if no cast follows the preview within this time.
const PREVIEW_HOLD_S: f64 = 0.8;
/// Headroom for five stems that are each mastered to -1 dBTP.
const MASTER: f32 = 0.5;
/// Jerk (px/s^3) at which a flick starts to trigger the accent, and where it saturates.
const JERK_TRIGGER: f32 = 3.0e6;
const JERK_FULL: f32 = 3.0e7;
const WHOOSH_GUARD_S: f64 = 0.15;
const CTRL_INTERVAL: u32 = 16;

/// The cast timeline of one spell, seconds after its onset.
#[derive(Clone, Copy)]
pub struct Profile {
    /// When the scheduled accent whoosh plays (`None`: only jerk fires it).
    pub t_whoosh: Option<f64>,
    /// The bed hands over to the tail between these two times.
    pub t_xfade_start: f64,
    pub t_xfade_end: f64,
    /// Exact silence from here on.
    pub t_end: f64,
    /// Bed level while the spell is being channelled (`Cmd::Channel`).
    pub channel_gain: f32,
    /// The spell's own energy over the cast, 0..1: it keeps the bed's filter
    /// open while the cursor rests.
    pub energy: fn(f64) -> f32,
}

impl Profile {
    /// 00_konsole_summon (SPEC 00 section 3).
    pub const RIFT: Profile = Profile { t_whoosh: Some(T_WHOOSH), t_xfade_start: T_XFADE_START, t_xfade_end: T_XFADE_END, t_end: T_END, channel_gain: 0.0, energy: rift_energy };
    /// 01_fire (SPEC 01 section 3), relative to the Ignition Burst: onset,
    /// sub and the whip's accent together, the roar handing over to the
    /// crackling tail in the first 0.45 s, silence 1.30 s after the burst.
    pub const FIRE: Profile = Profile { t_whoosh: Some(0.0), t_xfade_start: 0.10, t_xfade_end: 0.45, t_end: 1.30, channel_gain: 0.8, energy: burst_energy };
    /// 02_wind_smoke (SPEC 02 section 3), relative to the Wind Slash at
    /// 0.60 s of the replay: onset, sub and accent together, the tail from
    /// 0.10 s on (0.70 s) under the gale, which has handed over by 0.85 s
    /// (1.45 s); silence 1.40 s after the slash (2.00 s).
    pub const WIND: Profile = Profile { t_whoosh: Some(0.0), t_xfade_start: 0.10, t_xfade_end: 0.85, t_end: 1.40, channel_gain: 0.8, energy: slash_energy };
    /// 03_water_refraction: the stream bed while channelling; the Crown
    /// Splash plays onset, sub and accent together (0.60 s of the replay),
    /// the 1.35 s trickle tail from 0.05 s on, and is silent 1.40 s after
    /// the splash (2.00 s).
    pub const WATER: Profile = Profile { t_whoosh: Some(0.0), t_xfade_start: 0.05, t_xfade_end: 0.85, t_end: 1.40, channel_gain: 0.8, energy: slash_energy };
}

pub enum Cmd {
    /// Continuous channelling on or off: the bed sounds for as long as it is on.
    Channel(bool),
    Preview,
    Cast { x: f32, seed: u32, intensity: f32, t_cmd_ns: u64 },
    Cancel,
    Inhibit(bool),
    Swap(Arc<Bank>),
}

/// Live inputs, written by the daemon at the pointer rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub speed_px_s: f32,
    /// Largest jerk seen since the previous render call.
    pub jerk_peak: f32,
    pub x_norm: f32,
}

/// What the graph is doing right now, for status and QA telemetry.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    pub vel_norm: f32,
    pub pitch_semitones: f32,
    pub cutoff_hz: f32,
    pub pan: f32,
    pub haas_ms: f32,
    pub bed_gain: f32,
    pub whoosh_bus_gain: f32,
    pub voices: u32,
    pub silent: bool,
    pub rr_index: u32,
    pub onset_rate: f32,
    pub casts: u32,
    pub whooshes: u32,
    /// Cast command to the first rendered frame of its onset, ns (0 offline).
    pub onset_latency_ns: u64,
    /// Length of the last inhibitor fade as rendered: frames from the
    /// inhibit command to exact silence, in ms. 0 when nothing was playing.
    pub inhibit_fade_ms: f32,
    /// Peak output level during that fade (0 when nothing was playing).
    pub inhibit_fade_peak: f32,
    /// Times the loop bed has wrapped from its loop end to its loop start.
    pub bed_wraps: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum Src {
    Onset(usize),
    Sub,
    Whoosh,
    Tail,
}

#[derive(Clone, Copy)]
enum Pan {
    Centre,
    Fixed(f32),
    Cursor,
}

struct Shot {
    src: Src,
    pos: f64,
    rate: f64,
    gain: f32,
    pan: Pan,
    attack: f64,
    release_at: f64,
    release_len: f64,
}

struct CastState {
    frames: u64,
    pan: f32,
}

#[derive(Default, Clone, Copy)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// Trapezoidal state-variable low-pass (Butterworth Q).
    #[inline]
    fn lp(&mut self, x: f32, g: f32) -> f32 {
        const K: f32 = SQRT_2;
        let a1 = 1.0 / (1.0 + g * (g + K));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = x - self.ic2;
        let v1 = a1 * self.ic1 + a2 * v3;
        let v2 = self.ic2 + a2 * self.ic1 + a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        v2
    }
}

struct Rng(u32);
impl Rng {
    /// Uniform in -1..1.
    fn bipolar(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// Equal-power gains normalised so that centre is unity on both channels.
#[inline]
fn pan_gains(pan: f32) -> (f32, f32) {
    let th = (pan + 1.0) * FRAC_PI_4;
    (th.cos() * SQRT_2, th.sin() * SQRT_2)
}

/// Energy of the rift itself over the cast, 0..1: the "rift velocity" that
/// keeps the filter open while the cursor rests after the stroke.
fn rift_energy(t: f64) -> f32 {
    let lerp = |a: f32, b: f32, t0: f64, t1: f64| a + (b - a) * (((t - t0) / (t1 - t0)) as f32).clamp(0.0, 1.0);
    if t < 0.20 {
        lerp(0.25, 0.45, 0.0, 0.20)
    } else if t < 0.50 {
        lerp(0.45, 1.0, 0.20, 0.50)
    } else if t < T_XFADE_START {
        1.0
    } else {
        lerp(1.0, 0.0, T_XFADE_START, T_XFADE_END)
    }
}

/// The Ignition Burst: full for the first 100 ms, gone when the tail has taken over.
fn burst_energy(t: f64) -> f32 {
    (1.0 - ((t - 0.10) / 0.35) as f32).clamp(0.0, 1.0)
}

/// The Wind Slash: the gale stays open while the arc dissolves.
fn slash_energy(t: f64) -> f32 {
    (1.0 - ((t - 0.20) / 0.65) as f32).clamp(0.0, 1.0)
}

pub struct Mixer {
    profile: Profile,
    channel: bool,
    bank: Arc<Bank>,
    pending_bank: Option<Arc<Bank>>,
    rate: f64,
    shots: Vec<Shot>,
    cast: Option<CastState>,
    preview_left: i64,
    bed_pos: f64,
    bed_gain: f32,
    svf: [Svf; 2],
    speed_s: f32,
    x_s: f32,
    // control-rate values
    ctrl: u32,
    c_rate: f64,
    c_g: f32,
    c_bed_vel: f32,
    c_whoosh: f32,
    c_pan: f32,
    // state
    rr: usize,
    since_whoosh: u64,
    fade: f32,
    inhibited: bool,
    cancelling: bool,
    pending_cmd_ns: u64,
    /// Frames rendered since the inhibit command, while its fade is running.
    fade_frames: Option<u32>,
    pub tele: Telemetry,
}

impl Mixer {
    pub fn new(bank: Arc<Bank>, out_rate: u32) -> Mixer {
        Mixer::with_profile(bank, out_rate, Profile::RIFT)
    }

    pub fn with_profile(bank: Arc<Bank>, out_rate: u32, profile: Profile) -> Mixer {
        Mixer {
            profile,
            channel: false,
            bank,
            pending_bank: None,
            rate: out_rate as f64,
            shots: Vec::with_capacity(32),
            cast: None,
            preview_left: 0,
            bed_pos: 0.0,
            bed_gain: 0.0,
            svf: [Svf::default(); 2],
            speed_s: 0.0,
            x_s: 0.5,
            ctrl: 0,
            c_rate: 1.0,
            c_g: 0.03,
            c_bed_vel: 1.0,
            c_whoosh: 0.4,
            c_pan: 0.0,
            rr: 0,
            since_whoosh: u64::MAX / 2,
            fade: 1.0,
            inhibited: false,
            cancelling: false,
            pending_cmd_ns: 0,
            fade_frames: None,
            tele: Telemetry {
                silent: true,
                ..Default::default()
            },
        }
    }

    fn x_to_pan(&self, x: f32) -> f32 {
        let [lo, hi] = self.bank.rtpc.pan_range;
        lo + (hi - lo) * x.clamp(0.0, 1.0)
    }

    fn sample(&self, s: Src) -> &Sample {
        match s {
            Src::Onset(i) => &self.bank.onset[i.min(self.bank.onset.len() - 1)],
            Src::Sub => &self.bank.sub,
            Src::Whoosh => &self.bank.whoosh,
            Src::Tail => &self.bank.tail,
        }
    }

    fn push(&mut self, shot: Shot) {
        if self.shots.len() < self.shots.capacity() {
            self.shots.push(shot);
        }
    }

    fn whoosh(&mut self, gain: f32, pan: Pan, rate: f64) {
        let frames = self.bank.whoosh.frames as f64;
        let rel = 0.010 * self.bank.whoosh.rate as f64;
        self.push(Shot {
            src: Src::Whoosh,
            pos: 0.0,
            rate,
            gain,
            pan,
            attack: 24.0,
            release_at: frames - rel,
            release_len: rel,
        });
        self.since_whoosh = 0;
        self.tele.whooshes += 1;
    }

    pub fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Channel(on) => {
                if on && !self.inhibited {
                    if self.bed_gain < 1e-4 && self.cast.is_none() {
                        self.bed_pos = self.bank.bed_loop.0 as f64;
                    }
                    self.channel = true;
                } else {
                    self.channel = false;
                }
            }
            Cmd::Preview => {
                if !self.inhibited && self.cast.is_none() {
                    if self.bed_gain < 1e-4 {
                        self.bed_pos = self.bank.bed_loop.0 as f64;
                    }
                    self.preview_left = (PREVIEW_HOLD_S * self.rate) as i64;
                }
            }
            Cmd::Cast { x, seed, intensity, t_cmd_ns } => {
                if self.inhibited {
                    return;
                }
                self.cancelling = false;
                self.fade = 1.0;
                let r = self.bank.rtpc.clone();
                let idx = self.rr % self.bank.onset.len();
                self.rr += 1;
                let mut rng = Rng((seed ^ (self.rr as u32).wrapping_mul(0x9E37_79B9)).max(1));
                let micro = 1.0 + r.round_robin_micro_pitch_pct / 100.0 * rng.bipolar();
                let jitter_ms = r.round_robin_env_jitter_ms * rng.bipolar();
                let pan = self.x_to_pan(x);
                let level = 0.8 + 0.2 * (intensity * 0.5).clamp(0.0, 1.0);
                let o = &self.bank.onset[idx];
                // The jitter varies the length of the release, never the start:
                // the transient stays phase-aligned with the sub.
                let rel = ((30.0 + jitter_ms) as f64 * 0.001 * o.rate as f64).max(1.0);
                let onset = Shot {
                    src: Src::Onset(idx),
                    pos: 0.0,
                    rate: micro as f64,
                    gain: level,
                    pan: Pan::Fixed(pan),
                    attack: 8.0,
                    release_at: o.frames as f64 - rel,
                    release_len: rel,
                };
                let sub_frames = self.bank.sub.frames as f64;
                let sub = Shot {
                    src: Src::Sub,
                    pos: 0.0,
                    rate: 1.0,
                    gain: level,
                    pan: Pan::Centre,
                    attack: 8.0,
                    release_at: sub_frames - 0.02 * self.bank.sub.rate as f64,
                    release_len: 0.02 * self.bank.sub.rate as f64,
                };
                self.push(onset);
                self.push(sub);
                if self.bed_gain < 1e-4 {
                    self.bed_pos = self.bank.bed_loop.0 as f64;
                }
                self.preview_left = 0;
                self.cast = Some(CastState { frames: 0, pan });
                self.pending_cmd_ns = t_cmd_ns;
                self.tele.rr_index = idx as u32;
                self.tele.onset_rate = micro;
                self.tele.casts += 1;
            }
            Cmd::Cancel => {
                self.cancelling = true;
                self.channel = false;
            }
            Cmd::Inhibit(on) => {
                if on && !self.inhibited {
                    self.fade_frames = Some(0);
                    self.tele.inhibit_fade_ms = 0.0;
                    self.tele.inhibit_fade_peak = 0.0;
                }
                if on {
                    self.channel = false;
                }
                self.inhibited = on;
            }
            Cmd::Swap(b) => self.pending_bank = Some(b),
        }
    }

    fn kill_all(&mut self) {
        self.shots.clear();
        self.cast = None;
        // `channel` is left alone: channelling that began while a cancel was
        // still fading out carries on once the fade has finished.
        self.preview_left = 0;
        self.bed_gain = 0.0;
        self.svf = [Svf::default(); 2];
    }

    fn is_silent(&self) -> bool {
        self.shots.is_empty() && self.cast.is_none() && !self.channel && self.preview_left <= 0 && self.bed_gain < 1e-4
    }

    fn control(&mut self, rift: f32) {
        let r = &self.bank.rtpc;
        let span = (r.velocity_px_s_max - r.velocity_px_s_min).max(1.0);
        let cursor = ((self.speed_s - r.velocity_px_s_min) / span).clamp(0.0, 1.0);
        let vel = cursor.max(rift);
        let st = r.pitch_shift_semitones_range[0] + (r.pitch_shift_semitones_range[1] - r.pitch_shift_semitones_range[0]) * vel;
        let [lo, hi] = r.lpf_cutoff_hz_range;
        let cutoff = (lo * (hi / lo).powf(vel)).min(self.rate as f32 * 0.45);
        self.c_rate = 2f64.powf(st as f64 / 12.0) * self.bank.bed.rate as f64 / self.rate;
        self.c_g = (PI * cutoff / self.rate as f32).tan();
        // Fast cursor motion leans the mix from the bed towards the whoosh
        // layer. Only the cursor does this: the rift's own energy must not
        // duck the bed at the moment it is meant to be fullest.
        self.c_bed_vel = (0.35 * PI * cursor).cos();
        self.c_whoosh = 0.4 + 0.6 * (FRAC_PI_2 * cursor).sin();
        self.c_pan = match &self.cast {
            Some(c) => c.pan,
            None => self.x_to_pan(self.x_s),
        };
        self.tele.vel_norm = vel;
        self.tele.pitch_semitones = st;
        self.tele.cutoff_hz = cutoff;
        self.tele.pan = self.c_pan;
        self.tele.haas_ms = self.haas_ms(self.c_pan);
        self.tele.whoosh_bus_gain = self.c_whoosh;
    }

    fn haas_ms(&self, pan: f32) -> f32 {
        let r = &self.bank.rtpc;
        let full = r.pan_range[1].abs().max(r.pan_range[0].abs()).max(1e-3);
        r.haas_delay_max_ms * (pan.abs() / full).min(1.0)
    }

    /// Render interleaved stereo. `now_ns` is the callback time (0 offline).
    pub fn render(&mut self, out: &mut [f32], inp: Inputs, now_ns: u64) {
        if self.is_silent() {
            if let Some(b) = self.pending_bank.take() {
                self.bank = b;
            }
            if self.inhibited {
                self.fade = 0.0;
                self.fade_frames = None;
            }
        }
        if self.inhibited && self.fade <= 0.0 {
            out.fill(0.0);
            self.tele.silent = true;
            self.tele.voices = 0;
            self.tele.bed_gain = 0.0;
            return;
        }
        if self.pending_cmd_ns != 0 {
            self.tele.onset_latency_ns = now_ns.saturating_sub(self.pending_cmd_ns);
            self.pending_cmd_ns = 0;
        }
        let rate = self.rate;
        let a_speed = 1.0 - (-1.0 / (0.025 * rate as f32)).exp();
        let a_x = 1.0 - (-1.0 / (0.030 * rate as f32)).exp();
        let a_bed = 1.0 - (-1.0 / (0.020 * rate as f32)).exp();
        let fade_step = 1.0 / (self.bank.rtpc.inhibitor_fade_out_ms.max(1.0) * 0.001 * rate as f32);

        // A flick while a spell is being traced or is running fires the accent.
        let live = self.cast.is_some() || self.preview_left > 0 || self.channel;
        if live && inp.jerk_peak > JERK_TRIGGER && self.since_whoosh as f64 > WHOOSH_GUARD_S * rate {
            let r = &self.bank.rtpc;
            let cursor = ((inp.speed_px_s - r.velocity_px_s_min) / (r.velocity_px_s_max - r.velocity_px_s_min).max(1.0)).clamp(0.0, 1.0);
            let j = ((inp.jerk_peak / JERK_TRIGGER).ln() / (JERK_FULL / JERK_TRIGGER).ln()).clamp(0.0, 1.0);
            self.whoosh((0.3 + 0.7 * cursor) * (0.5 + 0.5 * j), Pan::Cursor, 1.0);
        }

        let (loop0, loop1) = (self.bank.bed_loop.0 as f64, self.bank.bed_loop.1 as f64);
        for frame in out.chunks_exact_mut(2) {
            self.speed_s += a_speed * (inp.speed_px_s - self.speed_s);
            self.x_s += a_x * (inp.x_norm - self.x_s);

            // Cast timeline, in output frames.
            let mut rift = 0.0;
            let pf = self.profile;
            let idle_target = if self.channel {
                pf.channel_gain
            } else if self.preview_left > 0 {
                PREVIEW_GAIN
            } else {
                0.0
            };
            let mut bed_target = idle_target;
            let mut scheduled = None;
            let mut scheduled_tail = false;
            if let Some(c) = self.cast.as_mut() {
                let t = c.frames as f64 / rate;
                if pf.t_whoosh.is_some_and(|w| c.frames == (w * rate) as u64) {
                    scheduled = Some((Src::Whoosh, c.pan));
                }
                if c.frames == (pf.t_xfade_start * rate) as u64 {
                    scheduled_tail = true;
                }
                rift = (pf.energy)(t);
                // Equal-power crossfade of the bed into the tail.
                let x = ((t - pf.t_xfade_start) / (pf.t_xfade_end - pf.t_xfade_start)).clamp(0.0, 1.0) as f32;
                bed_target = (x * FRAC_PI_2).cos();
                if x >= 1.0 {
                    bed_target = 0.0;
                }
                c.frames += 1;
                if t >= pf.t_end {
                    self.cast = None;
                }
            }
            if let Some((Src::Whoosh, pan)) = scheduled {
                self.whoosh(1.0, Pan::Fixed(pan), 1.0);
            }
            match scheduled_tail {
                true => {
                    let tail_rate = self.bank.tail.rate as f64;
                    // Fully silent at the end of the timeline whatever the stem length.
                    let end = ((pf.t_end - pf.t_xfade_start) * tail_rate).min(self.bank.tail.frames as f64);
                    let rel = 0.30 * tail_rate;
                    let attack = (pf.t_xfade_end - pf.t_xfade_start) * tail_rate;
                    self.push(Shot {
                        src: Src::Tail,
                        pos: 0.0,
                        rate: 1.0,
                        gain: 1.0,
                        pan: Pan::Centre,
                        attack,
                        release_at: end - rel,
                        release_len: rel,
                    });
                }
                _ => {}
            }
            if self.preview_left > 0 {
                self.preview_left -= 1;
            }
            self.since_whoosh = self.since_whoosh.saturating_add(1);

            if self.ctrl == 0 {
                self.control(rift);
            }
            self.ctrl = (self.ctrl + 1) % CTRL_INTERVAL;

            let (mut l, mut r) = (0.0f32, 0.0f32);

            // Loop bed.
            self.bed_gain += a_bed * (bed_target - self.bed_gain);
            if self.bed_gain > 1e-5 {
                let bed = &self.bank.bed;
                let haas = self.haas_ms(self.c_pan) as f64 * 0.001 * bed.rate as f64;
                let far = {
                    let mut p = self.bed_pos - haas;
                    if p < loop0 {
                        p += loop1 - loop0;
                    }
                    p
                };
                let (pl, pr) = if self.c_pan > 0.0 { (far, self.bed_pos) } else { (self.bed_pos, far) };
                let (gl, gr) = pan_gains(self.c_pan);
                let g = self.bed_gain * self.c_bed_vel;
                l += self.svf[0].lp(bed.at(pl, 0), self.c_g) * g * gl;
                r += self.svf[1].lp(bed.at(pr, 1), self.c_g) * g * gr;
                self.bed_pos += self.c_rate;
                if self.bed_pos >= loop1 {
                    self.bed_pos -= loop1 - loop0;
                    self.tele.bed_wraps += 1;
                }
            }

            // One-shots.
            let mut i = 0;
            while i < self.shots.len() {
                let (src, pos, pan, gain, attack, release_at, release_len, srate) = {
                    let s = &self.shots[i];
                    (s.src, s.pos, s.pan, s.gain, s.attack, s.release_at, s.release_len, s.rate)
                };
                let smp = self.sample(src);
                let env_in = (pos / attack.max(1.0)).min(1.0) as f32;
                let env_out = (1.0 - (pos - release_at) / release_len.max(1.0)).clamp(0.0, 1.0) as f32;
                let mut g = gain * env_in * env_out;
                if src == Src::Whoosh {
                    g *= self.c_whoosh;
                }
                let mut tail_len = 0.0;
                match pan {
                    Pan::Centre => {
                        l += smp.at(pos, 0) * g;
                        r += smp.at(pos, 1) * g;
                    }
                    Pan::Fixed(_) | Pan::Cursor => {
                        let p = match pan {
                            Pan::Fixed(p) => p,
                            _ => self.x_to_pan(self.x_s),
                        };
                        let haas = self.haas_ms(p) as f64 * 0.001 * smp.rate as f64;
                        tail_len = haas;
                        let (gl, gr) = pan_gains(p);
                        let (near, far) = (smp.at(pos, 0), smp.at(pos - haas, 0));
                        if p > 0.0 {
                            l += far * g * gl;
                            r += near * g * gr;
                        } else {
                            l += near * g * gl;
                            r += far * g * gr;
                        }
                    }
                }
                let step = srate * smp.rate as f64 / rate;
                let done = pos + step >= smp.frames as f64 + tail_len || env_out <= 0.0;
                if done {
                    self.shots.swap_remove(i);
                } else {
                    self.shots[i].pos = pos + step;
                    i += 1;
                }
            }

            // Inhibitor / cancel fade, then master and soft clip.
            if self.inhibited || self.cancelling {
                self.fade -= fade_step;
                if self.fade <= 0.0 {
                    self.fade = 0.0;
                    self.kill_all();
                    // A cancel that arrived with the inhibit ends the same fade.
                    if let Some(n) = self.fade_frames.take() {
                        self.tele.inhibit_fade_ms = n as f32 * 1000.0 / rate as f32;
                    }
                    if self.cancelling {
                        self.cancelling = false;
                        self.fade = 1.0;
                    }
                }
            } else if self.fade < 1.0 {
                self.fade = (self.fade + fade_step).min(1.0);
            }
            let m = MASTER * self.fade;
            frame[0] = soft_clip(l * m);
            frame[1] = soft_clip(r * m);
            if let Some(n) = self.fade_frames.as_mut() {
                *n += 1;
                self.tele.inhibit_fade_peak = self.tele.inhibit_fade_peak.max(frame[0].abs()).max(frame[1].abs());
            }
        }
        self.tele.voices = self.shots.len() as u32;
        self.tele.bed_gain = self.bed_gain;
        self.tele.silent = self.is_silent();
    }
}

#[inline]
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::manifest::Rtpc;

    const SR: u32 = 48000;

    pub fn rtpc() -> Rtpc {
        Rtpc {
            velocity_px_s_min: 150.0,
            velocity_px_s_max: 3200.0,
            pitch_shift_semitones_range: [-2.0, 3.0],
            lpf_cutoff_hz_range: [400.0, 18000.0],
            pan_range: [-0.75, 0.75],
            haas_delay_max_ms: 12.0,
            round_robin_micro_pitch_pct: 5.0,
            round_robin_env_jitter_ms: 8.0,
            inhibitor_fade_out_ms: 50.0,
        }
    }

    pub fn tone(hz: f32, secs: f32, ch: usize, amp: f32) -> Sample {
        let frames = (secs * SR as f32) as usize;
        let mut data = Vec::with_capacity(frames * ch);
        for i in 0..frames {
            let v = amp * (2.0 * PI * hz * i as f32 / SR as f32).sin();
            for _ in 0..ch {
                data.push(v);
            }
        }
        Sample { ch, rate: SR, frames, data }
    }

    /// Test fixture: every stem silent unless a test makes one audible.
    fn bank(f: impl FnOnce(&mut Bank)) -> Arc<Bank> {
        let mut b = Bank {
            tier: "test".into(),
            rtpc: rtpc(),
            onset: (0..4).map(|_| tone(0.0, 0.45, 1, 0.0)).collect(),
            sub: tone(0.0, 0.85, 1, 0.0),
            bed: tone(0.0, 2.4, 2, 0.0),
            bed_loop: (0, 115200),
            whoosh: tone(0.0, 0.35, 1, 0.0),
            tail: tone(0.0, 1.6, 2, 0.0),
        };
        f(&mut b);
        Arc::new(b)
    }

    fn cast(x: f32, seed: u32) -> Cmd {
        Cmd::Cast {
            x,
            seed,
            intensity: 1.0,
            t_cmd_ns: 0,
        }
    }

    fn render(m: &mut Mixer, secs: f64, inp: Inputs) -> Vec<f32> {
        let mut out = vec![0.0; (secs * SR as f64) as usize * 2];
        for block in out.chunks_mut(512) {
            m.render(block, inp, 0);
        }
        out
    }

    fn rms(v: &[f32], ch: usize) -> f32 {
        let s: f32 = v.chunks_exact(2).map(|f| f[ch] * f[ch]).sum();
        (s / (v.len() / 2) as f32).sqrt()
    }

    fn first_sound(v: &[f32], ch: usize) -> Option<usize> {
        v.chunks_exact(2).position(|f| f[ch].abs() > 1e-4)
    }

    #[test]
    fn onset_and_sub_start_on_the_first_frame_together() {
        for only_sub in [false, true] {
            let b = bank(|b| {
                if only_sub {
                    b.sub = tone(50.0, 0.85, 1, 0.8);
                } else {
                    for o in &mut b.onset {
                        *o = tone(3000.0, 0.45, 1, 0.8);
                    }
                }
            });
            let mut m = Mixer::new(b, SR);
            m.command(cast(0.5, 1));
            let out = render(&mut m, 0.05, Inputs::default());
            let at = first_sound(&out, 0).expect("silent");
            assert!(at <= 24, "first audible frame {at}");
        }
    }

    #[test]
    fn sub_is_dead_centre_wherever_the_spell_is_cast() {
        for x in [0.0, 0.5, 1.0] {
            let b = bank(|b| b.sub = tone(50.0, 0.85, 1, 0.8));
            let mut m = Mixer::new(b, SR);
            m.command(cast(x, 1));
            let out = render(
                &mut m,
                0.8,
                Inputs {
                    x_norm: x,
                    ..Default::default()
                },
            );
            assert!(rms(&out, 0) > 0.05);
            assert!(out.chunks_exact(2).all(|f| f[0] == f[1]), "sub not mono at x={x}");
        }
    }

    #[test]
    fn onset_pans_with_origin_and_the_far_ear_is_haas_delayed() {
        let run = |x: f32| {
            let b = bank(|b| {
                for o in &mut b.onset {
                    *o = tone(3000.0, 0.45, 1, 0.8);
                }
            });
            let mut m = Mixer::new(b, SR);
            m.command(cast(x, 1));
            let out = render(&mut m, 0.4, Inputs::default());
            (rms(&out, 0), rms(&out, 1), first_sound(&out, 0).unwrap(), first_sound(&out, 1).unwrap(), m.tele)
        };
        let (l, r, fl, fr, t) = run(1.0);
        assert!(r > l * 3.0, "right cast: L {l} R {r}");
        let delay_ms = (fl as f32 - fr as f32) / 48.0;
        // 12 ms by construction; the quieter far ear crosses the detection
        // threshold a few samples into its attack ramp.
        assert!((11.5..=12.5).contains(&delay_ms), "haas {delay_ms} ms");
        assert_eq!(t.haas_ms, 12.0);
        assert_eq!(t.pan, 0.75);
        let (l, r, fl, fr, t) = run(0.0);
        assert!(l > r * 3.0);
        assert!(fr > fl);
        assert_eq!(t.pan, -0.75);
        let (l, r, fl, fr, _) = run(0.5);
        assert!((l - r).abs() < 1e-4 && fl == fr);
    }

    #[test]
    fn round_robin_cycles_and_micro_pitch_stays_within_five_percent() {
        let b = bank(|_| {});
        let mut m = Mixer::new(b, SR);
        let mut rates = Vec::new();
        for i in 0..8u32 {
            m.command(cast(0.5, 4201));
            assert_eq!(m.tele.rr_index, i % 4);
            assert!((m.tele.onset_rate - 1.0).abs() <= 0.05);
            rates.push(m.tele.onset_rate);
            render(&mut m, 2.1, Inputs::default());
        }
        rates.dedup();
        assert!(rates.len() >= 7, "micro pitch does not vary: {rates:?}");
    }

    fn zero_crossings(v: &[f32]) -> usize {
        v.chunks_exact(2)
            .map(|f| f[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
            .count()
    }

    #[test]
    fn cursor_speed_bends_pitch_from_minus_two_to_plus_three_semitones() {
        let measure = |speed: f32| {
            let b = bank(|b| b.bed = tone(300.0, 2.4, 2, 0.8));
            let mut m = Mixer::new(b, SR);
            m.command(Cmd::Preview);
            let inp = Inputs {
                speed_px_s: speed,
                x_norm: 0.5,
                ..Default::default()
            };
            render(&mut m, 0.2, inp);
            m.command(Cmd::Preview);
            let out = render(&mut m, 0.5, inp);
            (zero_crossings(&out) as f32 / 0.5, m.tele)
        };
        let (slow, t) = measure(0.0);
        assert!((slow - 300.0 * 2f32.powf(-2.0 / 12.0)).abs() < 6.0, "slow {slow} Hz");
        assert_eq!((t.pitch_semitones, t.cutoff_hz), (-2.0, 400.0));
        let (fast, t) = measure(5000.0);
        assert!((fast - 300.0 * 2f32.powf(3.0 / 12.0)).abs() < 6.0, "fast {fast} Hz");
        assert!((t.pitch_semitones - 3.0).abs() < 1e-3 && (t.cutoff_hz - 18000.0).abs() < 1.0);
        let (mid, _) = measure(1675.0);
        assert!(mid > slow + 20.0 && mid < fast - 20.0);
    }

    #[test]
    fn cursor_speed_opens_the_low_pass() {
        let level = |speed: f32| {
            let b = bank(|b| b.bed = tone(5000.0, 2.4, 2, 0.8));
            let mut m = Mixer::new(b, SR);
            m.command(Cmd::Preview);
            let inp = Inputs {
                speed_px_s: speed,
                x_norm: 0.5,
                ..Default::default()
            };
            render(&mut m, 0.2, inp);
            m.command(Cmd::Preview);
            rms(&render(&mut m, 0.4, inp), 0)
        };
        let (closed, open) = (level(0.0), level(5000.0));
        assert!(open > closed * 30.0, "closed {closed} open {open}");
    }

    #[test]
    fn preview_shimmer_sits_at_minus_24_db_and_fades_without_a_cast() {
        let b = bank(|b| b.bed = tone(200.0, 2.4, 2, 1.0));
        let mut m = Mixer::new(b, SR);
        m.command(Cmd::Preview);
        let inp = Inputs {
            x_norm: 0.5,
            ..Default::default()
        };
        let out = render(&mut m, 0.5, inp);
        let peak = out[out.len() / 2..].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        // -24 dB shimmer, master headroom, 400 Hz low-pass barely touching 178 Hz.
        assert!((peak - PREVIEW_GAIN * MASTER).abs() < 0.006, "peak {peak}");
        let out = render(&mut m, 1.0, inp);
        assert!(out[out.len() - 9600..].iter().all(|v| v.abs() < 1e-4));
        assert!(m.tele.silent);
    }

    #[test]
    fn whoosh_lands_at_180_ms_and_everything_is_silent_by_two_seconds() {
        let b = bank(|b| {
            b.whoosh = tone(2000.0, 0.35, 1, 0.8);
            b.tail = tone(500.0, 1.6, 2, 0.8);
            b.bed = tone(300.0, 2.4, 2, 0.8);
        });
        let mut m = Mixer::new(b.clone(), SR);
        m.command(cast(0.5, 1));
        let out = render(
            &mut m,
            2.2,
            Inputs {
                x_norm: 0.5,
                ..Default::default()
            },
        );
        let end = (T_END * SR as f64) as usize * 2;
        assert!(out[end..].iter().all(|v| *v == 0.0), "sound after 2.0 s");
        assert!(rms(&out[end - 19200..end - 9600], 0) > 1e-3, "tail already gone at 1.8 s");
        assert!(m.tele.silent);

        let only_whoosh = bank(|b| b.whoosh = tone(2000.0, 0.35, 1, 0.8));
        let mut m = Mixer::new(only_whoosh, SR);
        m.command(cast(0.5, 1));
        let out = render(
            &mut m,
            0.6,
            Inputs {
                x_norm: 0.5,
                ..Default::default()
            },
        );
        let at = first_sound(&out, 0).unwrap() as f64 / SR as f64;
        assert!((at - T_WHOOSH).abs() < 0.002, "whoosh at {at} s");
    }

    #[test]
    fn bed_hands_over_to_the_tail_between_850_and_1050_ms() {
        let b = bank(|b| b.bed = tone(300.0, 2.4, 2, 0.8));
        let mut m = Mixer::new(b, SR);
        m.command(cast(0.5, 1));
        let out = render(
            &mut m,
            1.3,
            Inputs {
                x_norm: 0.5,
                ..Default::default()
            },
        );
        let w = |t: f64| rms(&out[(t * 96000.0) as usize..((t + 0.05) * 96000.0) as usize], 0);
        assert!(w(0.6) > 0.05, "bed missing during sustain");
        assert!(w(0.95) < w(0.6) && w(0.95) > 0.0);
        assert!(w(1.2) < 2e-3, "bed still audible after the crossfade: {}", w(1.2));
    }

    #[test]
    fn inhibitor_fades_to_exact_silence_in_50_ms_and_blocks_casts() {
        let b = bank(|b| {
            b.bed = tone(300.0, 2.4, 2, 0.8);
            b.sub = tone(50.0, 0.85, 1, 0.8);
        });
        let mut m = Mixer::new(b, SR);
        m.command(cast(0.5, 1));
        render(&mut m, 0.3, Inputs::default());
        m.command(Cmd::Inhibit(true));
        let out = render(&mut m, 0.2, Inputs::default());
        let n50 = 2400 * 2;
        assert!(rms(&out[..960], 0) > 0.02, "cut instead of fade");
        let quarter = rms(&out[1100..1300], 0);
        let three_q = rms(&out[3500..3700], 0);
        assert!(three_q < quarter, "fade is not falling");
        assert!(out[n50 + 2..].iter().all(|v| *v == 0.0), "not silent 50 ms after inhibit");
        assert!((m.tele.inhibit_fade_ms - 50.0).abs() < 0.1, "fade measured as {} ms", m.tele.inhibit_fade_ms);
        assert!(m.tele.inhibit_fade_peak > 0.02);
        // Inhibit together with a cancel (what the daemon sends) measures the same fade.
        let mut m2 = Mixer::new(
            bank(|b| {
                b.bed = tone(300.0, 2.4, 2, 0.8);
                b.sub = tone(50.0, 0.85, 1, 0.8);
            }),
            SR,
        );
        m2.command(cast(0.5, 1));
        render(&mut m2, 0.3, Inputs::default());
        m2.command(Cmd::Cancel);
        m2.command(Cmd::Inhibit(true));
        render(&mut m2, 0.2, Inputs::default());
        assert!((m2.tele.inhibit_fade_ms - 50.0).abs() < 0.1, "with cancel: {} ms", m2.tele.inhibit_fade_ms);
        assert!(m.tele.silent);
        m.command(cast(0.5, 2));
        assert!(render(&mut m, 0.1, Inputs::default()).iter().all(|v| *v == 0.0), "cast while inhibited");
        m.command(Cmd::Inhibit(false));
        m.command(cast(0.5, 3));
        assert!(rms(&render(&mut m, 0.1, Inputs::default()), 0) > 0.01, "no sound after resume");
    }

    #[test]
    fn a_flick_fires_the_accent_only_while_a_spell_is_live() {
        let b = bank(|b| b.whoosh = tone(2000.0, 0.35, 1, 0.8));
        let flick = Inputs {
            speed_px_s: 2500.0,
            jerk_peak: 2.0e7,
            x_norm: 0.2,
        };
        let mut m = Mixer::new(b.clone(), SR);
        assert!(render(&mut m, 0.2, flick).iter().all(|v| *v == 0.0), "accent on an idle desktop");
        m.command(Cmd::Preview);
        let out = render(&mut m, 0.3, flick);
        assert!(rms(&out, 0) > 0.01);
        assert!(rms(&out, 0) > rms(&out, 1), "accent should sit left at x=0.2");
        // Held jerk retriggers no faster than the guard interval.
        assert!(m.tele.whooshes <= 2, "{} whooshes in 0.3 s", m.tele.whooshes);
    }

    #[test]
    fn fire_bed_roars_while_channelled_and_loops_until_released() {
        let b = bank(|b| b.bed = tone(300.0, 2.4, 2, 0.8));
        let mut m = Mixer::with_profile(b, SR, Profile::FIRE);
        let inp = Inputs { speed_px_s: 1500.0, x_norm: 0.5, ..Default::default() };
        assert!(rms(&render(&mut m, 0.2, inp), 0) == 0.0, "sound before channelling");
        m.command(Cmd::Channel(true));
        // Longer than the stem: the bed loops for as long as the fire burns.
        let out = render(&mut m, 5.5, inp);
        let w = |t: f64| rms(&out[(t * 96000.0) as usize..((t + 0.05) * 96000.0) as usize], 0);
        assert!(w(0.3) > 0.05 && w(5.3) > 0.05, "bed {} / {}", w(0.3), w(5.3));
        assert!(m.tele.bed_wraps >= 2 && !m.tele.silent);
        m.command(Cmd::Channel(false));
        let out = render(&mut m, 0.6, inp);
        assert!(rms(&out[out.len() - 9600..], 0) < 1e-4, "bed still audible after release");
        assert!(m.tele.silent);
    }

    #[test]
    fn fire_burst_starts_onset_sub_and_accent_together_and_ends_at_1300_ms() {
        for stem in 0..3 {
            let b = bank(|b| match stem {
                0 => b.onset = (0..4).map(|_| tone(900.0, 0.45, 1, 0.8)).collect(),
                1 => b.sub = tone(50.0, 0.85, 1, 0.8),
                _ => b.whoosh = tone(1200.0, 0.35, 1, 0.8),
            });
            let mut m = Mixer::with_profile(b, SR, Profile::FIRE);
            m.command(Cmd::Channel(true));
            render(&mut m, 0.7, Inputs { x_norm: 0.5, ..Default::default() });
            m.command(cast(0.5, 4301));
            let out = render(&mut m, 0.1, Inputs { x_norm: 0.5, ..Default::default() });
            assert!(first_sound(&out, 0).unwrap() <= 2, "stem {stem} late: frame {:?}", first_sound(&out, 0));
        }
        // The roar hands over to the tail; all of it is silent 1.30 s after the burst.
        let b = bank(|b| {
            b.bed = tone(300.0, 2.4, 2, 0.8);
            b.tail = tone(500.0, 1.4, 2, 0.8);
            b.sub = tone(50.0, 0.9, 1, 0.8);
        });
        let mut m = Mixer::with_profile(b, SR, Profile::FIRE);
        let inp = Inputs { x_norm: 0.5, ..Default::default() };
        m.command(Cmd::Channel(true));
        render(&mut m, 0.7, inp);
        m.command(cast(0.5, 4301));
        // The chord is released just after the whip.
        let mut out = render(&mut m, 0.02, inp);
        m.command(Cmd::Channel(false));
        out.extend(render(&mut m, 1.6, inp));
        let w = |t: f64| rms(&out[(t * 96000.0) as usize..((t + 0.05) * 96000.0) as usize], 0);
        assert!(w(0.6) > 0.02, "tail missing: {}", w(0.6));
        let end = (Profile::FIRE.t_end * SR as f64) as usize * 2;
        assert!(out[end..].iter().all(|v| *v == 0.0), "sound after 1.30 s");
        assert!(m.tele.silent);
    }

    #[test]
    fn fire_inhibitor_cuts_the_roar_in_50_ms_and_it_stays_out() {
        let b = bank(|b| b.bed = tone(300.0, 2.4, 2, 0.8));
        let mut m = Mixer::with_profile(b, SR, Profile::FIRE);
        let inp = Inputs { speed_px_s: 1500.0, x_norm: 0.5, ..Default::default() };
        m.command(Cmd::Channel(true));
        render(&mut m, 0.5, inp);
        m.command(Cmd::Inhibit(true));
        let out = render(&mut m, 0.2, inp);
        let at = (0.051 * SR as f64) as usize * 2;
        assert!(out[at..].iter().all(|v| *v == 0.0), "sound 51 ms after the inhibitor");
        m.command(Cmd::Channel(true));
        assert!(render(&mut m, 0.2, inp).iter().all(|v| *v == 0.0), "channelled while inhibited");
    }

    #[test]
    fn channelling_that_starts_during_a_cancel_fade_is_not_lost() {
        let b = bank(|b| b.bed = tone(300.0, 2.4, 2, 0.8));
        let mut m = Mixer::with_profile(b, SR, Profile::FIRE);
        let inp = Inputs { speed_px_s: 1500.0, x_norm: 0.5, ..Default::default() };
        m.command(Cmd::Channel(true));
        render(&mut m, 0.5, inp);
        // The trail is cancelled and lit again at once (a replay starting over a burning trail).
        m.command(Cmd::Cancel);
        m.command(Cmd::Channel(true));
        let out = render(&mut m, 1.0, inp);
        assert!(rms(&out[out.len() - 9600..], 0) > 0.05, "the bed did not come back after the cancel fade");
        m.command(Cmd::Cancel);
        let out = render(&mut m, 0.3, inp);
        assert!(rms(&out[out.len() - 4800..], 0) == 0.0 && m.tele.silent, "a plain cancel must end in silence");
    }

    #[test]
    fn wind_slash_sounds_under_the_gale_and_is_silent_after_1400_ms() {
        let b = bank(|b| {
            b.bed = tone(300.0, 2.4, 2, 0.8);
            b.tail = tone(500.0, 1.3, 2, 0.8);
        });
        let mut m = Mixer::with_profile(b, SR, Profile::WIND);
        let inp = Inputs { speed_px_s: 1200.0, x_norm: 0.5, ..Default::default() };
        m.command(Cmd::Channel(true));
        render(&mut m, 0.3, inp);
        m.command(Cmd::Cast { x: 0.5, seed: 4401, intensity: 1.0, t_cmd_ns: 0 });
        m.command(Cmd::Channel(false));
        let out = render(&mut m, 1.6, inp);
        // Interleaved stereo: two values per frame.
        let at = |t: f64| (t * SR as f64) as usize * 2;
        assert!(rms(&out[at(0.0)..at(0.05)], 0) > 0.02, "no onset");
        assert!(rms(&out[at(0.9)..at(1.2)], 0) > 1e-3, "tail gone before 1.2 s");
        assert!(out[at(Profile::WIND.t_end)..].iter().all(|v| *v == 0.0), "not silent 1.40 s after the slash");
        assert!(m.tele.silent);
    }

    #[test]
    fn crown_splash_sounds_over_the_stream_and_is_silent_after_1400_ms() {
        let b = bank(|b| {
            b.bed = tone(300.0, 2.4, 2, 0.8);
            b.tail = tone(500.0, 1.35, 2, 0.8);
        });
        let mut m = Mixer::with_profile(b, SR, Profile::WATER);
        let inp = Inputs { speed_px_s: 1200.0, x_norm: 0.5, ..Default::default() };
        m.command(Cmd::Channel(true));
        render(&mut m, 0.3, inp);
        m.command(Cmd::Cast { x: 0.5, seed: 4501, intensity: 1.0, t_cmd_ns: 0 });
        m.command(Cmd::Channel(false));
        let out = render(&mut m, 1.6, inp);
        let at = |t: f64| (t * SR as f64) as usize * 2;
        assert!(rms(&out[at(0.0)..at(0.05)], 0) > 0.02, "no onset");
        assert!(rms(&out[at(0.9)..at(1.2)], 0) > 1e-3, "tail gone before 1.2 s");
        assert!(out[at(Profile::WATER.t_end)..].iter().all(|v| *v == 0.0), "not silent 1.40 s after the splash");
        assert!(m.tele.silent);
    }

    #[test]
    fn output_never_exceeds_full_scale() {
        let b = bank(|b| {
            for o in &mut b.onset {
                *o = tone(3000.0, 0.45, 1, 1.0);
            }
            b.sub = tone(50.0, 0.85, 1, 1.0);
            b.bed = tone(300.0, 2.4, 2, 1.0);
            b.whoosh = tone(2000.0, 0.35, 1, 1.0);
            b.tail = tone(500.0, 1.6, 2, 1.0);
        });
        let mut m = Mixer::new(b, SR);
        m.command(cast(0.9, 1));
        let out = render(
            &mut m,
            2.0,
            Inputs {
                speed_px_s: 4000.0,
                jerk_peak: 5.0e7,
                x_norm: 0.9,
            },
        );
        assert!(out.iter().all(|v| v.abs() <= 1.0));
    }
}
