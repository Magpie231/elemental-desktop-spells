//! 02_wind_smoke on screen (SPEC 02 section 3): the smoke ribbon that the
//! channelled cursor carves into the fluid, and the Wind Slash. Pure, like
//! `pyro`: every curve is a function of absolute time.

use crate::pyro::Frame;
use crate::render::{FireSprite, Impulse, Light, Spawn, MAX_FIRE_SPRITES};

/// The slash atlas (64 frames) is played over this window: launched at
/// 0.60 s of the replay sequence, it has cleared at 2.00 s.
pub const SLASH_S: f32 = 1.40;
/// The last frames are empty; the slash ends here so that no frame is
/// produced at or after the deadline.
const SLASH_CUT_S: f32 = SLASH_S - 0.02;
/// Ribbon puffs live this long at most.
const PUFF_MAX_LIFE_S: f32 = 1.05;
/// Speed at which the ribbon is at full size, px/s at 2160p.
const FULL_SPEED: f32 = 1600.0;
const MAX_PUFFS: usize = MAX_FIRE_SPRITES - 4;
/// SPEC palette: pearlescent jade / silver-cyan condensation edge.
const EDGE: [f32; 3] = [1.4, 4.8, 5.6];
/// Soft daylight on the mist, from the upper left.
const KEY: [f32; 3] = [1.05, 1.10, 1.18];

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

#[derive(Clone, Copy, Debug)]
struct Puff {
    born_ns: u64,
    pos: [f32; 2],
    drift: [f32; 2],
    half: f32,
    rotation: f32,
    spin: f32,
    frame0: f32,
    life: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Slash {
    pub t0_ns: u64,
    pub origin: [f32; 2],
    /// Unit direction of the stroke.
    pub dir: [f32; 2],
    pub intensity: f32,
    pub seed: u32,
    spawned: bool,
    pub first_frame_ms: Option<f32>,
}

#[derive(Default)]
pub struct Aero {
    /// Hero height / 2160: every length below is authored for 2160p.
    scale: f32,
    channeling: bool,
    lit_ns: u64,
    released_ns: Option<u64>,
    cancelled_ns: Option<u64>,
    head: [f32; 2],
    vel: [f32; 2],
    last: Option<[f32; 2]>,
    travel: f32,
    puffs: Vec<Puff>,
    pub burst: Option<Slash>,
    seed: u32,
    serial: u32,
    live: bool,
    pub trail_first_frame_ms: Option<f32>,
}

impl Aero {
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

    pub fn active(&self) -> bool {
        self.live
    }

    pub fn channeling(&self) -> bool {
        self.channeling
    }

    fn speed_norm(&self) -> f32 {
        ((self.vel[0].hypot(self.vel[1]) / self.k()) / FULL_SPEED).clamp(0.0, 1.0)
    }

    /// The smoke starts streaming (daemon `Sustain`).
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

    /// Wind Slash (daemon `CastOnset`): launched from `origin` along `angle`.
    pub fn slash(&mut self, t0_ns: u64, origin: [f32; 2], angle: f32, intensity: f32, seed: u32) {
        self.live = true;
        self.cancelled_ns = None;
        self.burst = Some(Slash { t0_ns, origin, dir: [angle.cos(), angle.sin()], intensity, seed, spawned: false, first_frame_ms: None });
    }

    pub fn cancel(&mut self, now: u64) {
        if self.live {
            self.channeling = false;
            self.cancelled_ns.get_or_insert(now);
        }
    }

    pub fn stop(&mut self) {
        *self = Aero { scale: self.scale, serial: self.serial, ..Default::default() };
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
        if step > 400.0 * self.k() {
            return;
        }
        self.travel += step;
        let n = self.speed_norm();
        let speed = self.vel[0].hypot(self.vel[1]);
        // A ribbon puff every 84 px, further apart when the stroke is so
        // fast that the instance budget would run out.
        let spacing = (84.0 * self.k()).max(speed * PUFF_MAX_LIFE_S / (MAX_PUFFS as f32 * 0.8));
        while self.travel >= spacing {
            self.travel -= spacing;
            let back = (self.travel / step.max(1e-3)).min(1.0);
            let at = [pos[0] - (pos[0] - last[0]) * back, pos[1] - (pos[1] - last[1]) * back];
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
        let dir = if speed > 1.0 { [self.vel[0] / speed, self.vel[1] / speed] } else { [1.0, 0.0] };
        // Puffs alternate to either side of the path, like shed vortices.
        let side = if self.serial % 2 == 0 { 1.0 } else { -1.0 };
        let off = (14.0 + 26.0 * hash(s, 1)) * k * side;
        self.puffs.push(Puff {
            born_ns: now,
            pos: [at[0] - dir[1] * off, at[1] + dir[0] * off],
            // Carried on by the stroke for a moment, then left to the air.
            drift: [dir[0] * speed * 0.07 + (hash(s, 3) - 0.5) * 24.0 * k, dir[1] * speed * 0.07 - 14.0 * k],
            half: (130.0 + 70.0 * n) * (0.75 + 0.5 * hash(s, 2)) * k,
            rotation: dir[1].atan2(dir[0]) + (hash(s, 6) - 0.5) * 1.3,
            spin: side * (0.25 + 0.5 * hash(s, 7)),
            // Every puff starts somewhere else in the ribbon: no repeated picture.
            frame0: 5.0 + hash(s, 4) * 13.0,
            life: 0.70 + 0.35 * hash(s, 5),
        });
    }

    /// Decide what the frame at `now` contains. `pool_head` is the next free
    /// slot of the particle ring; `ribbon_fps` and `slash_frames` describe the atlases.
    pub fn frame(&mut self, now: u64, pool_head: u32, ribbon_fps: f32, slash_frames: f32) -> Frame {
        let k = self.k();
        let n = self.speed_norm();
        let secs = |a: u64| now.saturating_sub(a) as f32 * 1e-9;
        let fade = match self.cancelled_ns {
            Some(c) => 1.0 - (secs(c) / 0.15).min(1.0),
            None => 1.0,
        };
        // The air keeps its eddies for a while: long velocity half-life, no
        // buoyancy, strong vorticity confinement. Debris rides the wind and
        // sinks slowly.
        let mut f = Frame {
            opacity: fade,
            half_life: [0.9, 0.70, 0.30],
            haze_dir: [1.0, 0.0],
            vorticity: 26.0,
            buoyancy: 0.0,
            particle_drag: 2.4,
            particle_gravity: 110.0,
            wind: true,
            ..Default::default()
        };
        if self.trail_first_frame_ms.is_none() && self.lit_ns != 0 {
            self.trail_first_frame_ms = Some(now.saturating_sub(self.lit_ns) as f32 * 1e-6);
        }

        // ---- smoke ribbon ----
        self.puffs.retain(|p| now.saturating_sub(p.born_ns) as f32 * 1e-9 < p.life);
        for p in &self.puffs {
            let age = secs(p.born_ns);
            let u = age / p.life;
            // The carried motion dies away in the first quarter second.
            let carried = 0.25 * (1.0 - (-age / 0.25).exp());
            let grow = 0.8 + 0.75 * ease(u * 1.4);
            f.sprites.push(FireSprite {
                pos: [p.pos[0] + p.drift[0] * carried, p.pos[1] + p.drift[1] * carried],
                half: [p.half * grow, p.half * grow],
                rotation: p.rotation + p.spin * age,
                frame: p.frame0 + age * ribbon_fps * 0.9,
                opacity: 0.7 * ease(age / 0.07) * (1.0 - ease((u - 0.4) / 0.6)) * fade,
                temp: 1.0,
            });
        }

        // ---- the stream into the fluid: momentum, mist, and a vortex pair ----
        let clock = (now % 64_000_000_000) as f64 * 1e-9;
        let speed = self.vel[0].hypot(self.vel[1]);
        if self.channeling && fade >= 1.0 && speed > 40.0 * k {
            let [x, y] = self.head;
            let dir = [self.vel[0] / speed, self.vel[1] / speed];
            f.impulses.push(Impulse {
                pos_radius: [x, y, (52.0 + 30.0 * n) * k, 0.0],
                force_density: [self.vel[0] * 3.0, self.vel[1] * 3.0, 1.5 + 1.8 * n, 0.0],
                extra: [0.0; 4],
            });
            // Counter-rotating swirl on either flank, its strength wandering
            // with time: the shear layer rolls up instead of smearing.
            let wob = (clock as f32 * 19.0 + self.seed as f32).sin();
            for side in [-1.0f32, 1.0] {
                let o = 64.0 * k * side;
                f.impulses.push(Impulse {
                    pos_radius: [x - dir[1] * o - dir[0] * 40.0 * k, y + dir[0] * o - dir[1] * 40.0 * k, 46.0 * k, side * speed * (2.4 + 1.4 * wob * side)],
                    force_density: [0.0, 0.0, 0.7, 0.0],
                    extra: [0.0; 4],
                });
            }
        }
        let lit = match (self.channeling, self.released_ns) {
            (true, _) => ease(secs(self.lit_ns) / 0.08),
            (false, Some(r)) => 1.0 - ease(secs(r) / 1.2),
            _ => 0.0,
        }
        .max(if self.puffs.is_empty() { 0.0 } else { 0.6 })
            * fade;
        f.light = Light { pos: [self.head[0] - 520.0 * k, self.head[1] - 760.0 * k], height: 420.0 * k, range: 2600.0 * k, color: [KEY[0] * lit, KEY[1] * lit, KEY[2] * lit], ambient: 0.16 * fade };

        // ---- Wind Slash ----
        let mut slash_done = true;
        if let Some(b) = self.burst.as_mut() {
            let t = now.saturating_sub(b.t0_ns) as f32 * 1e-9;
            if b.first_frame_ms.is_none() {
                b.first_frame_ms = Some(now.saturating_sub(b.t0_ns) as f32 * 1e-6);
            }
            let e = (b.intensity * 0.5).clamp(0.0, 1.0);
            if t < SLASH_CUT_S {
                slash_done = false;
                let u = t / SLASH_S;
                let (dx, dy) = (b.dir[0], b.dir[1]);
                // The arc is flung ahead and coasts to a stop.
                let travel = (300.0 + 120.0 * e) * k * (1.0 - (-t / 0.22).exp());
                let at = [b.origin[0] + dx * travel, b.origin[1] + dy * travel];
                let half = (330.0 + 60.0 * e) * (0.9 + 0.3 * ease(u * 1.6)) * k;
                f.burst = Some(FireSprite {
                    pos: at,
                    half: [half, half],
                    // The crescent bulges towards +X of its tile: point that along the stroke.
                    rotation: dy.atan2(dx),
                    frame: u * (slash_frames - 1.0),
                    opacity: (1.0 - ease((u - 0.78) / 0.2)) * fade,
                    temp: 1.0,
                });
                // Cool rim light from the condensation edge, over the daylight.
                let flash = (1.0 - ease(t / 0.55)) * fade;
                if flash > 0.0 {
                    let g = 0.55 * flash;
                    let w = 1.0 - flash;
                    f.light = Light {
                        pos: [at[0] - dx * 140.0 * k, at[1] - dy * 140.0 * k - 200.0 * k * w],
                        height: (200.0 + 220.0 * w) * k,
                        range: (900.0 + 1700.0 * w) * k,
                        color: [EDGE[0] * g + KEY[0] * w, EDGE[1] * g + KEY[1] * w, EDGE[2] * g + KEY[2] * w],
                        ambient: 0.16 * fade,
                    };
                } else {
                    f.light.color = [KEY[0] * fade, KEY[1] * fade, KEY[2] * fade];
                    f.light.pos = [at[0] - 520.0 * k, at[1] - 760.0 * k];
                }
                if fade >= 1.0 {
                    let (px, py) = (-dy, dx);
                    if t < 0.09 {
                        // The cleave: a jet along the stroke, from behind the
                        // launch point to ahead of it. `w` of the density pair
                        // is what the slipstream lensing follows.
                        let jet = (15000.0 + 6000.0 * e) * k;
                        for (along, r) in [(-260.0, 120.0), (-60.0, 150.0), (160.0, 150.0)] {
                            f.impulses.push(Impulse {
                                pos_radius: [b.origin[0] + dx * along * k, b.origin[1] + dy * along * k, r * k, 0.0],
                                force_density: [dx * jet, dy * jet, 1.6, 2.6],
                                extra: [0.0; 4],
                            });
                        }
                    } else if t < 0.75 {
                        // The wake behind the coasting arc rolls up into a
                        // pair of counter-rotating eddies.
                        let w = 1.0 - ease((t - 0.09) / 0.66);
                        f.impulses.push(Impulse {
                            pos_radius: [at[0] - dx * 120.0 * k, at[1] - dy * 120.0 * k, 150.0 * k, 0.0],
                            force_density: [dx * 2600.0 * k * w, dy * 2600.0 * k * w, 1.5 * w, 1.1 * w],
                            extra: [0.0; 4],
                        });
                        for side in [-1.0f32, 1.0] {
                            let o = 190.0 * k * side;
                            f.impulses.push(Impulse {
                                pos_radius: [at[0] + px * o - dx * 160.0 * k, at[1] + py * o - dy * 160.0 * k, 120.0 * k, -side * 5200.0 * k * w],
                                force_density: [0.0, 0.0, 0.5 * w, 0.0],
                                extra: [0.0; 4],
                            });
                        }
                    }
                    if !b.spawned {
                        b.spawned = true;
                        // 180..280 leaf slivers, thrown along the slash from the stroke's path.
                        f.spawn = Spawn {
                            start: pool_head,
                            count: debris_count(b.intensity),
                            origin: [b.origin[0] - dx * 170.0 * k, b.origin[1] - dy * 170.0 * k],
                            radii: [170.0 * k, 170.0 * k],
                            speed: (1500.0 + 700.0 * e) * k,
                            seed: b.seed,
                            life_scale: 1.1,
                            size_scale: 0.8 * k,
                            radial: 0.0,
                            cone: 1.5,
                            dir: b.dir,
                        };
                    }
                }
                // Drain the grid so it is still when the slash has played out.
                if t > 1.15 {
                    f.half_life = [0.08, 0.06, 0.04];
                } else if t > 0.95 {
                    f.half_life = [0.16, 0.12, 0.07];
                } else if t > 0.7 {
                    f.half_life = [0.4, 0.3, 0.16];
                }
                // Slipstream lensing along the stroke while the wake is young.
                f.haze_px = 11.0 * k * (1.0 - ease((t - 0.1) / 0.8)) * fade;
                f.haze_dir = b.dir;
                f.haze_scroll = (clock * 1.5) as f32;
            }
        }
        if slash_done {
            self.burst = None;
            if !self.channeling {
                // Released with no slash pending: the mist thins out.
                f.half_life = [0.3, 0.22, 0.12];
            }
        }
        if self.cancelled_ns.is_some() {
            f.half_life = [0.05, 0.04, 0.03];
        }

        let trail_gone = self.puffs.is_empty() && !self.channeling;
        f.finished = (trail_gone && slash_done) || fade <= 0.0;
        f
    }

    pub fn finish(&mut self) {
        self.stop();
    }
}

/// Leaf slivers thrown by one slash: 180..280.
pub fn debris_count(intensity: f32) -> u32 {
    (180.0 + 100.0 * (intensity * 0.5).clamp(0.0, 1.0)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use spell_ipc::windpath::{self, WindPath};

    const BASE: u64 = 1_000_000_000;

    /// Drive the replay gesture: 1000 Hz samples, 120 Hz frames.
    fn replay(mut each: impl FnMut(f32, &Frame, &Aero)) -> Aero {
        let path = WindPath::new(3840.0, 2160.0, 4401);
        let samples = path.samples();
        let mut a = Aero::default();
        a.set_scale(2160.0);
        let (mut next, mut slashed, mut out, mut head) = (0usize, false, false, 0u32);
        for i in 0..=260u64 {
            let now = BASE + i * 1_000_000_000 / 120;
            let t = (now - BASE) as f64 * 1e-9;
            if i == 0 {
                a.ignite(BASE, [samples[0].x, samples[0].y], 4401);
            }
            while next < samples.len() && samples[next].t <= t {
                let (s, q) = (samples[next], samples[next.saturating_sub(1)]);
                a.pointer(BASE + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * 1000.0, (s.y - q.y) * 1000.0]);
                next += 1;
            }
            if !slashed && t >= windpath::T_SLASH {
                slashed = true;
                let (e, d) = (path.slash_end(), path.slash_dir());
                a.slash(BASE + (windpath::T_SLASH * 1e9) as u64, [e.0, e.1], d.1.atan2(d.0), 1.6, 4401);
            }
            if !out && t >= windpath::T_RELEASE + 0.25 {
                out = true;
                a.extinguish(now);
            }
            if a.active() {
                let f = a.frame(now, head, 30.0, 64.0);
                head = (head + f.spawn.count) % 512;
                each(t as f32, &f, &a);
                if f.finished {
                    a.finish();
                }
            }
        }
        a
    }

    #[test]
    fn the_sweep_lays_a_ribbon_and_feeds_the_fluid() {
        let (mut most, mut impulses) = (0usize, 0usize);
        replay(|t, f, _| {
            if t < 0.48 {
                most = most.max(f.sprites.len());
                impulses += f.impulses.len();
                assert!(f.burst.is_none());
            }
            assert!(f.sprites.len() < MAX_FIRE_SPRITES - 1);
            assert!(f.impulses.len() <= crate::render::MAX_IMPULSES);
            assert!(f.wind && f.buoyancy == 0.0 && f.vorticity > 6.0);
        });
        assert!(most >= 6, "only {most} ribbon puffs");
        assert!(impulses > 100);
    }

    #[test]
    fn the_slash_flies_along_the_stroke_and_throws_180_to_280_slivers() {
        let (mut first, mut last_frame, mut spawned, mut far) = (None, 0.0f32, 0u32, 0.0f32);
        let path = WindPath::new(3840.0, 2160.0, 4401);
        let (e, d) = (path.slash_end(), path.slash_dir());
        replay(|t, f, _| {
            if let Some(s) = f.burst {
                first.get_or_insert(t);
                assert!(s.frame >= last_frame, "slash frames run backwards");
                last_frame = s.frame;
                // On the stroke's line, ahead of the launch point.
                let (rx, ry) = (s.pos[0] - e.0, s.pos[1] - e.1);
                assert!((rx * d.1 - ry * d.0).abs() < 1.0);
                far = far.max(rx * d.0 + ry * d.1);
                assert!((s.rotation - d.1.atan2(d.0)).abs() < 1e-4);
            }
            if f.spawn.cone > 0.0 {
                spawned += f.spawn.count;
                assert!((f.spawn.dir[0] - d.0).abs() < 1e-4);
            }
        });
        assert!((first.unwrap() - 0.60).abs() < 0.01, "slash first drawn at {first:?}");
        assert!(last_frame > 61.0, "slash ends on frame {last_frame}");
        assert!((250.0..460.0).contains(&far), "arc travelled {far} px");
        assert!((180..=280).contains(&spawned), "{spawned} slivers");
        assert_eq!(debris_count(0.0), 180);
        assert_eq!(debris_count(9.0), 280);
    }

    #[test]
    fn everything_is_over_before_2_seconds() {
        let mut gone = 0.0f32;
        let a = replay(|t, f, _| {
            if !f.finished {
                gone = t;
            }
        });
        assert!(gone > 1.6 && gone < 2.0, "still drawing at {gone} s");
        assert!(!a.active());
    }

    #[test]
    fn cancel_fades_out_in_150_ms() {
        let mut a = Aero::default();
        a.set_scale(2160.0);
        a.ignite(BASE, [500.0, 500.0], 1);
        for i in 0..200u64 {
            a.pointer(BASE + i * 1_000_000, [500.0 + i as f32 * 1.2, 500.0], [1200.0, 0.0]);
        }
        assert!(!a.frame(BASE + 200_000_000, 0, 30.0, 64.0).finished);
        a.cancel(BASE + 200_000_000);
        assert!(!a.channeling());
        let f = a.frame(BASE + 280_000_000, 0, 30.0, 64.0);
        assert!(f.opacity > 0.0 && f.opacity < 1.0 && f.impulses.is_empty());
        assert!(a.frame(BASE + 351_000_000, 0, 30.0, 64.0).finished);
    }
}
