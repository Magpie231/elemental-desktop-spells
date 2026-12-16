//! 01_fire on screen (SPEC 01 section 3): the flame trail that follows the
//! channelled cursor and the Ignition Burst. Pure: no GPU and no clock of
//! its own; every curve is a function of absolute time, so the result is
//! the same at any frame rate.

use crate::render::{FireSprite, Impulse, Light, Spawn, MAX_FIRE_SPRITES};

/// The burst atlas (64 frames, 30 fps native) is played over this window so
/// that it has cleared when the replay sequence ends at t = 2.00 s.
pub const BURST_S: f32 = 1.30;
/// The last frames of the window are empty (the sprite has faded out); the
/// burst ends here so that no frame is produced at or after the deadline.
const BURST_CUT_S: f32 = BURST_S - 0.02;
/// The head flame burns down over this long once the fire is released.
const HEAD_FADE_S: f32 = 0.22;
/// Trail puffs live this long at most.
const PUFF_MAX_LIFE_S: f32 = 0.62;
/// Plume frames the trail and head draw from: past ignition, before the
/// baked soot shell fills the tile.
const PLUME_FIRST: f32 = 6.0;
const PLUME_LAST: f32 = 40.0;
/// Speed at which the trail is at full size and temperature, px/s at 2160p.
const FULL_SPEED: f32 = 2400.0;
/// Most sprites the trail may hold (two more are the head flame).
const MAX_PUFFS: usize = MAX_FIRE_SPRITES - 4;
/// SPEC palette: core combustion flame, scene-referred linear Rec.709.
const CORE: [f32; 3] = [10.5, 4.8, 0.85];

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn hash(seed: u32, salt: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth pseudo-random flicker in 0..1 (value noise over time).
fn flicker(t: f32, seed: u32) -> f32 {
    let x = t * 17.0;
    let (i, f) = (x.floor(), x - x.floor());
    let (a, b) = (hash(seed, i as u32), hash(seed, i as u32 + 1));
    a + (b - a) * ease(f)
}

#[derive(Clone, Copy, Debug)]
struct Puff {
    born_ns: u64,
    pos: [f32; 2],
    drift: [f32; 2],
    half: f32,
    rotation: f32,
    frame0: f32,
    life: f32,
    temp: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub t0_ns: u64,
    pub origin: [f32; 2],
    pub intensity: f32,
    pub seed: u32,
    spawned: bool,
    pub first_frame_ms: Option<f32>,
}

/// What the fire contributes to one frame.
#[derive(Default)]
pub struct Frame {
    pub sprites: Vec<FireSprite>,
    pub burst: Option<FireSprite>,
    pub impulses: Vec<Impulse>,
    pub spawn: Spawn,
    pub light: Light,
    pub lights: [[f32; 4]; 2],
    pub half_life: [f32; 3],
    pub haze_px: f32,
    pub haze_scroll: f32,
    /// Unit direction the haze scrolls along.
    pub haze_dir: [f32; 2],
    /// Fluid: vorticity confinement and buoyancy for this frame.
    pub vorticity: f32,
    pub buoyancy: f32,
    /// Pool dynamics: coupling to the fluid (1/s) and gravity (px/s^2, down).
    pub particle_drag: f32,
    pub particle_gravity: f32,
    /// The frame is 02_wind_smoke's (see `aero`).
    pub wind: bool,
    /// The frame is 03_water_refraction's (see `hydro`).
    pub water: Option<crate::render::WaterDraw>,
    /// Pool: droplet bounces (restitution switch, sideways scatter px/s).
    pub particle_bounce: [f32; 2],
    pub opacity: f32,
    /// Nothing is left to draw and nothing is being channelled.
    pub finished: bool,
}

#[derive(Default)]
pub struct Pyro {
    /// Hero height / 2160: every length below is authored for 2160p.
    scale: f32,
    channeling: bool,
    lit_ns: u64,
    released_ns: Option<u64>,
    cancelled_ns: Option<u64>,
    head: [f32; 2],
    vel: [f32; 2],
    /// Last pointer position a puff was laid from, and the distance since.
    last: Option<[f32; 2]>,
    travel: f32,
    last_puff_ns: u64,
    last_spark_ns: u64,
    puffs: Vec<Puff>,
    pub burst: Option<Burst>,
    seed: u32,
    serial: u32,
    live: bool,
    pub trail_first_frame_ms: Option<f32>,
}

impl Pyro {
    pub fn set_scale(&mut self, hero_h: f32) {
        self.scale = hero_h / 2160.0;
    }

    fn k(&self) -> f32 {
        if self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    /// Something of the fire is on screen or about to be.
    pub fn active(&self) -> bool {
        self.live
    }

    pub fn channeling(&self) -> bool {
        self.channeling
    }

    /// Speed in 2160p px/s, normalised to 0..1 at `FULL_SPEED`.
    fn speed_norm(&self) -> f32 {
        ((self.vel[0].hypot(self.vel[1]) / self.k()) / FULL_SPEED).clamp(0.0, 1.0)
    }

    /// The trail lights (daemon `Sustain`).
    pub fn ignite(&mut self, now: u64, at: [f32; 2], seed: u32) {
        if !self.live {
            self.puffs.clear();
            self.trail_first_frame_ms = None;
        }
        self.live = true;
        self.channeling = true;
        self.lit_ns = now;
        self.released_ns = None;
        self.cancelled_ns = None;
        self.head = at;
        self.last = Some(at);
        self.travel = 0.0;
        self.seed = seed;
    }

    /// Idle dwell elapsed (daemon `Decay` of the trail).
    pub fn extinguish(&mut self, now: u64) {
        if self.channeling {
            self.channeling = false;
            self.released_ns = Some(now);
        }
    }

    /// Ignition Burst (daemon `CastOnset`).
    pub fn ignite_burst(&mut self, t0_ns: u64, origin: [f32; 2], intensity: f32, seed: u32) {
        self.live = true;
        self.cancelled_ns = None;
        self.burst = Some(Burst { t0_ns, origin, intensity, seed, spawned: false, first_frame_ms: None });
    }

    /// Cut everything with a short fade (inhibitor, or another spell).
    pub fn cancel(&mut self, now: u64) {
        if self.live {
            self.channeling = false;
            self.cancelled_ns.get_or_insert(now);
        }
    }

    pub fn stop(&mut self) {
        *self = Pyro { scale: self.scale, serial: self.serial, ..Default::default() };
    }

    /// One 1000 Hz pointer sample of the channelled stroke, oldest first.
    pub fn pointer(&mut self, t_ns: u64, pos: [f32; 2], vel: [f32; 2]) {
        self.head = pos;
        self.vel = vel;
        if !self.channeling {
            self.last = Some(pos);
            return;
        }
        let last = self.last.replace(pos).unwrap_or(pos);
        let step = (pos[0] - last[0]).hypot(pos[1] - last[1]);
        // A jump (first sample after a gap) lays no ribbon across the screen.
        if step > 400.0 * self.k() {
            return;
        }
        self.travel += step;
        let n = self.speed_norm();
        // Overlap: a puff every 44 px, further apart when the stroke is so
        // fast that the instance budget would run out.
        let speed = self.vel[0].hypot(self.vel[1]);
        let spacing = (40.0 * self.k()).max(speed * PUFF_MAX_LIFE_S / (MAX_PUFFS as f32 * 0.8));
        while self.travel >= spacing {
            self.travel -= spacing;
            let back = self.travel / step.max(1e-3);
            let at = [pos[0] - (pos[0] - last[0]) * back.min(1.0), pos[1] - (pos[1] - last[1]) * back.min(1.0)];
            self.lay(t_ns, at, n);
        }
    }

    fn lay(&mut self, now: u64, at: [f32; 2], n: f32) {
        if self.puffs.len() >= MAX_PUFFS {
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        let (s, k) = (self.seed ^ self.serial.wrapping_mul(0x2545_F491), self.k());
        let speed = self.vel[0].hypot(self.vel[1]);
        let dir = if speed > 1.0 { [self.vel[0] / speed, self.vel[1] / speed] } else { [0.0, 0.0] };
        // The flame leans back along the stroke and rises: its up axis
        // points against the motion, pulled towards screen-up.
        let lean = 0.85 * n;
        let (ux, uy) = (-dir[0] * lean + (hash(s, 1) - 0.5) * 0.7, -dir[1] * lean - 1.0);
        let half = (100.0 + 130.0 * n) * (0.7 + 0.6 * hash(s, 2)) * k;
        self.puffs.push(Puff {
            born_ns: now,
            pos: at,
            drift: [dir[0] * speed * 0.05 + (hash(s, 3) - 0.5) * 30.0 * k, dir[1] * speed * 0.05 - (60.0 + 50.0 * n) * k],
            half,
            rotation: ux.atan2(-uy),
            // Every puff starts somewhere else in the plume: no repeated picture.
            frame0: PLUME_FIRST + hash(s, 4) * 22.0,
            life: (0.36 + 0.26 * hash(s, 5)) * (0.75 + 0.25 * n),
            temp: 0.55 + 0.45 * n,
        });
        self.last_puff_ns = now;
    }

    /// Decide what the frame at `now` contains. `pool_head` is the next free
    /// slot of the particle ring.
    pub fn frame(&mut self, now: u64, pool_head: u32, plume_fps: f32, burst_frames: f32) -> Frame {
        let k = self.k();
        let n = self.speed_norm();
        let secs = |a: u64| now.saturating_sub(a) as f32 * 1e-9;
        let fade = match self.cancelled_ns {
            Some(c) => 1.0 - (secs(c) / 0.15).min(1.0),
            None => 1.0,
        };
        // Cinders ride the buoyant flow upward.
        let mut f = Frame { opacity: fade, half_life: [0.5, 0.42, 0.26], haze_dir: [0.0, -1.0], vorticity: 6.0, buoyancy: 900.0, particle_drag: 3.2, particle_gravity: -170.0, ..Default::default() };
        if self.trail_first_frame_ms.is_none() && self.lit_ns != 0 {
            self.trail_first_frame_ms = Some(now.saturating_sub(self.lit_ns) as f32 * 1e-6);
        }

        // Smouldering: at rest the stroke lays no ribbon, so the head sheds a
        // small cool puff now and then.
        if self.channeling && now.saturating_sub(self.last_puff_ns) > 70_000_000 {
            self.lay(now, self.head, n);
        }

        // ---- trail ribbon ----
        self.puffs.retain(|p| now.saturating_sub(p.born_ns) as f32 * 1e-9 < p.life);
        for p in &self.puffs {
            let age = secs(p.born_ns);
            let u = age / p.life;
            let grow = 1.0 + 0.55 * u;
            // The fire sits in the lower half of the plume tile: lift the
            // quad along its up axis so the flame base stays on the path.
            let lift = 0.22 * p.half * grow;
            let (sn, cs) = p.rotation.sin_cos();
            f.sprites.push(FireSprite {
                pos: [p.pos[0] + p.drift[0] * age + sn * lift, p.pos[1] + p.drift[1] * age - cs * lift],
                half: [p.half * grow, p.half * grow],
                rotation: p.rotation,
                frame: (p.frame0 + age * plume_fps).min(PLUME_LAST),
                opacity: ease(age / 0.05) * (1.0 - ease((u - 0.5) / 0.5)) * fade,
                temp: p.temp * (1.0 - 0.45 * u),
            });
        }

        // ---- head flame: two phase-shifted plume instances, cross-faded ----
        let head_on = match (self.channeling, self.released_ns) {
            (true, _) => ease(secs(self.lit_ns) / 0.06),
            (false, Some(r)) => 1.0 - ease(secs(r) / HEAD_FADE_S),
            _ => 0.0,
        } * fade;
        if head_on > 0.0 {
            let period = (PLUME_LAST - PLUME_FIRST) / plume_fps;
            let half = (130.0 + 120.0 * n) * k;
            let speed = self.vel[0].hypot(self.vel[1]);
            let lean = if speed > 1.0 { -self.vel[0] / speed * 0.7 * n } else { 0.0 };
            let rotation = lean.atan2(1.0);
            let (sn, cs) = rotation.sin_cos();
            for i in 0..2 {
                let phase = (secs(self.lit_ns) / period + i as f32 * 0.5).fract();
                let window = (std::f32::consts::PI * phase).sin().powi(2);
                f.sprites.push(FireSprite {
                    pos: [self.head[0] + sn * 0.22 * half, self.head[1] - cs * 0.22 * half],
                    half: [half, half],
                    rotation,
                    frame: PLUME_FIRST + phase * (PLUME_LAST - PLUME_FIRST),
                    opacity: window * head_on,
                    temp: 0.6 + 0.4 * n,
                });
            }
        }

        // ---- channelled heat, soot and momentum into the fluid; trail sparks ----
        // Seconds on a wrapped clock: f32 cannot hold monotonic nanoseconds.
        let clock = (now % 64_000_000_000) as f64 * 1e-9;
        let flick = 0.72 + 0.28 * flicker(clock as f32, self.seed);
        if self.channeling && fade >= 1.0 {
            let [x, y] = self.head;
            f.impulses.push(Impulse {
                pos_radius: [x, y, (46.0 + 40.0 * n) * k, 0.0],
                force_density: [self.vel[0] * 2.2, self.vel[1] * 2.2 - 500.0 * k, 2.2 + 4.0 * n, 1.2 + 2.4 * n],
                extra: [0.0; 4],
            });
            let due = ((now.saturating_sub(self.last_spark_ns)) as f32 * 1e-9 * (16.0 + 44.0 * n)).floor() as u32;
            if due > 0 || self.last_spark_ns == 0 {
                self.last_spark_ns = now;
                f.spawn = Spawn { start: pool_head, count: due.clamp(1, 4), origin: [x, y], radii: [14.0 * k, 14.0 * k], speed: (120.0 + 260.0 * n) * k, seed: self.seed ^ (now / 1_000_000) as u32, life_scale: 0.5, size_scale: 0.26 * k, radial: 0.7, ..Default::default() };
            }
        }
        if head_on > 0.0 {
            let g = head_on * flick * (0.45 + 0.55 * n);
            f.light = Light { pos: self.head, height: 90.0 * k, range: 300.0 * k, color: [CORE[0] * g, CORE[1] * g, CORE[2] * g], ambient: 0.08 * g };
            f.lights[0] = [self.head[0], self.head[1], 1.6 * g, 250.0 * k];
        }

        // ---- Ignition Burst ----
        let mut burst_done = true;
        if let Some(b) = self.burst.as_mut() {
            let t = now.saturating_sub(b.t0_ns) as f32 * 1e-9;
            if b.first_frame_ms.is_none() {
                b.first_frame_ms = Some(now.saturating_sub(b.t0_ns) as f32 * 1e-6);
            }
            let e = (b.intensity * 0.5).clamp(0.0, 1.0);
            if t < BURST_CUT_S {
                burst_done = false;
                let u = t / BURST_S;
                // Frames 0 -> last, linear in elapsed time (about 1.6x the
                // native 30 fps; the optical flow fills the 120 Hz steps).
                let half = (300.0 + 70.0 * e) * (0.92 + 0.22 * u) * k;
                f.burst = Some(FireSprite {
                    pos: b.origin,
                    half: [half, half],
                    rotation: (hash(b.seed, 9) - 0.5) * 0.6,
                    frame: u * (burst_frames - 1.0),
                    // The atlas clears by itself; the last soot is eased out
                    // so nothing is left when the window closes.
                    opacity: (1.0 - ease((u - 0.72) / 0.26)) * fade,
                    temp: 1.0,
                });
                // White-hot flash decaying into the smoke phase.
                let flash = (1.0 - ease((t - 0.10) / 0.55)) * fade;
                if flash > 0.0 {
                    let g = flash * (0.85 + 0.15 * flick);
                    f.light = Light { pos: b.origin, height: 140.0 * k, range: 520.0 * k, color: [16.0 * g, 14.5 * g, 11.5 * g], ambient: 0.10 * g };
                    f.lights[1] = [b.origin[0], b.origin[1], 3.0 * g, 360.0 * k];
                } else if head_on <= 0.0 {
                    // Embers in the soot keep a dull under-light.
                    let g = (1.0 - ease((t - 0.5) / 0.6)) * 0.6 * fade;
                    f.light = Light { pos: b.origin, height: 140.0 * k, range: 420.0 * k, color: [CORE[0] * g, CORE[1] * g, CORE[2] * g], ambient: 0.04 * g };
                }
                if fade >= 1.0 {
                    let [x, y] = b.origin;
                    if t < 0.07 {
                        // Radial thermal blast.
                        // The push reaches wide; the heat and soot start inside
                        // the fireball and are carried out by the flow.
                        f.impulses.push(Impulse { pos_radius: [x, y, 170.0 * k, 0.0], force_density: [0.0; 4], extra: [(5200.0 + 2600.0 * e) * k, 0.0, 0.0, 0.0] });
                        f.impulses.push(Impulse { pos_radius: [x, y, 80.0 * k, 0.0], force_density: [0.0, 0.0, 9.0, 4.0], extra: [0.0; 4] });
                    } else if t < 0.55 {
                        // The fireball keeps feeding soot and heat as it rolls upward.
                        let w = 1.0 - ease((t - 0.07) / 0.48);
                        f.impulses.push(Impulse { pos_radius: [x, y - 60.0 * k * t, 135.0 * k, 0.0], force_density: [0.0, -700.0 * k * w, 5.0 * w, 1.6 * w], extra: [260.0 * k * w, 0.0, 0.0, 0.0] });
                    }
                    if !b.spawned {
                        b.spawned = true;
                        // 220..360 cinders with kinematic energy.
                        f.spawn = Spawn { start: pool_head, count: cinder_count(b.intensity), origin: b.origin, radii: [46.0 * k, 46.0 * k], speed: (950.0 + 500.0 * e) * k, seed: b.seed, life_scale: 0.95, size_scale: 0.55 * k, radial: 1.0, ..Default::default() };
                    }
                }
                // Drain the grid so it is still when the burst has played out.
                if t > 1.0 {
                    f.half_life = [0.10, 0.07, 0.05];
                } else if t > 0.7 {
                    f.half_life = [0.22, 0.14, 0.09];
                } else if t > 0.45 {
                    f.half_life = [0.4, 0.26, 0.16];
                }
            }
        }
        if burst_done {
            self.burst = None;
            if !self.channeling {
                // Released with no burst pending: the last soot thins out.
                f.half_life = [0.18, 0.12, 0.08];
            }
        }
        if self.cancelled_ns.is_some() {
            f.half_life = [0.05, 0.04, 0.03];
        }

        // Heat haze: stronger with speed and with the burst.
        f.haze_px = (5.0 + 5.0 * n + if f.burst.is_some() { 5.0 } else { 0.0 }) * k * fade;
        f.haze_scroll = (clock * 0.55) as f32;

        let trail_gone = self.puffs.is_empty() && head_on <= 0.0 && !self.channeling;
        f.finished = (trail_gone && burst_done) || fade <= 0.0;
        f
    }

    /// Bookkeeping when `frame` reported `finished` and the frame is out.
    pub fn finish(&mut self) {
        self.stop();
    }
}

/// Cinders ejected by one burst: 220..360 with kinematic energy.
pub fn cinder_count(intensity: f32) -> u32 {
    (220.0 + 140.0 * (intensity * 0.5).clamp(0.0, 1.0)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use spell_ipc::firepath::{self, FirePath};

    const MS: u64 = 1_000_000;
    const BASE: u64 = 1_000_000_000;

    fn pyro() -> Pyro {
        let mut p = Pyro::default();
        p.set_scale(2160.0);
        p
    }

    /// Drive the replay gesture: 1000 Hz samples, 120 Hz frames.
    fn replay(mut each: impl FnMut(f32, &Frame, &Pyro)) -> Pyro {
        let path = FirePath::new(3840.0, 2160.0, 4301);
        let samples = path.samples();
        let mut p = pyro();
        let (mut next, mut burst, mut out) = (0usize, false, false);
        let mut head = 0u32;
        for i in 0..=260u64 {
            let now = BASE + i * 1_000_000_000 / 120;
            let t = (now - BASE) as f64 * 1e-9;
            if i == 0 {
                p.ignite(BASE, [samples[0].x, samples[0].y], 4301);
            }
            while next < samples.len() && samples[next].t <= t {
                let s = samples[next];
                let q = samples[next.saturating_sub(1)];
                p.pointer(BASE + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * 1000.0, (s.y - q.y) * 1000.0]);
                next += 1;
            }
            if !burst && t >= firepath::T_BURST {
                burst = true;
                let a = path.apex();
                p.ignite_burst(BASE + (firepath::T_BURST * 1e9) as u64, [a.0, a.1], 1.4, 4301);
            }
            if !out && t >= firepath::T_RELEASE + 0.25 {
                out = true;
                p.extinguish(now);
            }
            if p.active() {
                let f = p.frame(now, head, 30.0, 64.0);
                head = (head + f.spawn.count) % 512;
                each(t as f32, &f, &p);
                if f.finished {
                    p.finish();
                }
            }
        }
        p
    }

    #[test]
    fn the_trail_is_an_overlapping_ribbon_within_the_instance_budget() {
        let mut most = 0;
        replay(|t, f, _| {
            assert!(f.sprites.len() <= MAX_FIRE_SPRITES - 2, "{} sprites at {t} s", f.sprites.len());
            most = most.max(f.sprites.len());
            if (0.2..0.6).contains(&t) {
                // Mid-sweep: neighbouring puffs overlap (spacing below their size).
                assert!(f.sprites.len() >= 12, "only {} sprites at {t} s", f.sprites.len());
                assert!(f.sprites.iter().all(|s| s.half[0] > 40.0 && s.frame >= PLUME_FIRST && s.frame <= PLUME_LAST));
            }
        });
        assert!(most >= 20, "ribbon never exceeded {most} sprites");
    }

    #[test]
    fn the_burst_runs_frame_0_to_63_over_1300_ms_and_everything_is_gone_at_two_seconds() {
        let (mut first, mut last, mut prev, mut frames, mut gone_at, mut total_cinders) = (None, 0.0f32, -1.0f32, 0, None, 0);
        let p = replay(|t, f, _| {
            if let Some(b) = f.burst {
                first.get_or_insert((t, b.frame));
                assert!(b.frame > prev, "burst frame went back at {t} s");
                prev = b.frame;
                last = b.frame;
                frames += 1;
            }
            if f.spawn.radial == 1.0 {
                total_cinders += f.spawn.count;
            }
            if f.finished {
                gone_at.get_or_insert(t);
            }
        });
        let (t0, f0) = first.unwrap();
        assert!((t0 - 0.70).abs() < 0.01 && f0 < 0.5, "burst starts at {t0} s on frame {f0}");
        assert!(last > 61.0, "burst ends on frame {last}");
        assert!(frames >= 150, "{frames} burst frames");
        assert!((220..=360).contains(&total_cinders), "{total_cinders} cinders");
        let gone = gone_at.unwrap();
        assert!(gone < 2.0, "still drawing at {gone} s");
        assert!(!p.active());
    }

    #[test]
    fn size_and_temperature_follow_the_cursor_speed() {
        let lay = |speed: f32| {
            let mut p = pyro();
            p.ignite(BASE, [1000.0, 1000.0], 7);
            for i in 1..=200u64 {
                p.pointer(BASE + i * MS, [1000.0 + speed * i as f32 * 0.001, 1000.0], [speed, 0.0]);
            }
            let f = p.frame(BASE + 200 * MS, 0, 30.0, 64.0);
            let n = f.sprites.len() as f32;
            (f.sprites.iter().map(|s| s.half[0]).sum::<f32>() / n, f.sprites.iter().map(|s| s.temp).sum::<f32>() / n, f.impulses[0].force_density[3], f.haze_px)
        };
        let (slow, fast) = (lay(300.0), lay(2600.0));
        assert!(fast.0 > slow.0 * 1.3, "size {} vs {}", fast.0, slow.0);
        assert!(fast.1 > slow.1 * 1.3, "temperature {} vs {}", fast.1, slow.1);
        assert!(fast.2 > slow.2 * 1.5, "heat {} vs {}", fast.2, slow.2);
        assert!(fast.3 > slow.3);
    }

    #[test]
    fn the_fire_goes_out_cleanly_and_a_cancel_cuts_it_in_150_ms() {
        let mut p = pyro();
        p.ignite(BASE, [500.0, 500.0], 1);
        for i in 1..=300u64 {
            p.pointer(BASE + i * MS, [500.0 + i as f32, 500.0], [1000.0, 0.0]);
        }
        assert!(!p.frame(BASE + 300 * MS, 0, 30.0, 64.0).finished);
        p.extinguish(BASE + 300 * MS);
        let mut done = None;
        for i in 0..200u64 {
            let now = BASE + 300 * MS + i * 1_000_000_000 / 120;
            let f = p.frame(now, 0, 30.0, 64.0);
            assert!(f.impulses.is_empty() && f.spawn.count == 0, "still feeding the fluid after release");
            if f.finished {
                done = Some((now - BASE - 300 * MS) as f32 * 1e-9);
                break;
            }
        }
        let done = done.unwrap();
        assert!(done > HEAD_FADE_S * 0.9 && done < PUFF_MAX_LIFE_S + 0.1, "gone after {done} s");

        let mut p = pyro();
        p.ignite(BASE, [500.0, 500.0], 1);
        p.ignite_burst(BASE, [500.0, 500.0], 1.0, 1);
        p.frame(BASE + 10 * MS, 0, 30.0, 64.0);
        p.cancel(BASE + 100 * MS);
        assert!(!p.frame(BASE + 200 * MS, 0, 30.0, 64.0).finished);
        assert!(p.frame(BASE + 251 * MS, 0, 30.0, 64.0).finished);
    }

    #[test]
    fn cinder_count_spans_the_spec_range() {
        assert_eq!(cinder_count(0.0), 220);
        assert_eq!(cinder_count(9.0), 360);
    }
}
