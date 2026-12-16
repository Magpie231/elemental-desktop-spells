//! 03_water_refraction on screen (SPEC 03 section 3): the liquid stream the
//! channelled cursor trails, and the Crown Splash with its droplets and the
//! ripple reflection along the window border it struck. Pure, like `pyro`
//! and `aero`: every curve is a function of absolute time.

use crate::pyro::Frame;
use crate::render::{FireSprite, Light, Spawn, WaterDraw, MAX_FIRE_SPRITES};

/// The splash atlas (64 frames) is played over this window: set off at
/// 0.60 s of the replay sequence, it has cleared at 2.00 s.
pub const SPLASH_S: f32 = 1.40;
/// The last frames are empty; the splash ends here so that no frame is
/// produced at or after the deadline.
const SPLASH_CUT_S: f32 = SPLASH_S - 0.02;
/// Stream puffs live this long at most.
const PUFF_MAX_LIFE_S: f32 = 0.85;
/// Speed at which the stream is at full size, px/s at 2160p.
const FULL_SPEED: f32 = 1600.0;
const MAX_PUFFS: usize = MAX_FIRE_SPRITES - 4;
/// Daylight on the water, from the upper left.
const KEY: [f32; 3] = [1.00, 1.06, 1.12];
/// Largest refraction displacement, px at 2160p.
const REFRACT_PX: f32 = 68.0;
/// Droplet gravity, px/s^2 at 2160p: a drop thrown up at 2000 px/s is back
/// on the border within a second.
const GRAVITY: f32 = 4200.0;
/// Opacity of the liquid body: clear, so that what is behind it shows.
const BODY: f32 = 0.14;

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
    frame0: f32,
    life: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Splash {
    pub t0_ns: u64,
    pub origin: [f32; 2],
    pub intensity: f32,
    pub seed: u32,
    /// The window top border the splash stands on: x0, x1, y.
    pub border: Option<[f32; 3]>,
    spawned: bool,
    pub first_frame_ms: Option<f32>,
}

#[derive(Default)]
pub struct Hydro {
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
    /// Stream puffs laid since the last frame: they shed a few droplets.
    shed: u32,
    pub burst: Option<Splash>,
    seed: u32,
    serial: u32,
    live: bool,
    pub trail_first_frame_ms: Option<f32>,
}

impl Hydro {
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

    /// The water starts streaming (daemon `Sustain`).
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
        self.shed = 0;
        self.seed = seed;
    }

    /// Idle dwell elapsed (daemon `Decay` of the trail).
    pub fn extinguish(&mut self, now: u64) {
        if self.channeling {
            self.channeling = false;
            self.released_ns = Some(now);
        }
    }

    /// Crown Splash (daemon `CastOnset`) at `origin`. `rects` are the
    /// window colliders (x, y, w, h; bottom of the stack first): if the
    /// origin lies on the top border of one, that border gets the ripple
    /// reflection and the splash is kept out of the window below it.
    pub fn splash(&mut self, t0_ns: u64, origin: [f32; 2], intensity: f32, seed: u32, rects: &[[i32; 4]]) {
        self.live = true;
        self.cancelled_ns = None;
        let border = rects
            .iter()
            .rev()
            .find(|r| (origin[1] - r[1] as f32).abs() <= 2.0 && origin[0] >= r[0] as f32 && origin[0] <= (r[0] + r[2]) as f32)
            .map(|r| [r[0] as f32, (r[0] + r[2]) as f32, r[1] as f32]);
        self.burst = Some(Splash { t0_ns, origin, intensity, seed, border, spawned: false, first_frame_ms: None });
    }

    pub fn cancel(&mut self, now: u64) {
        if self.live {
            self.channeling = false;
            self.cancelled_ns.get_or_insert(now);
        }
    }

    pub fn stop(&mut self) {
        *self = Hydro { scale: self.scale, serial: self.serial, ..Default::default() };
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
        // A stream puff every 48 px, further apart when the stroke is so
        // fast that the instance budget would run out.
        let spacing = (48.0 * self.k()).max(speed * PUFF_MAX_LIFE_S / (MAX_PUFFS as f32 * 0.8));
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
        self.shed += 1;
        let (s, k) = (self.seed ^ self.serial.wrapping_mul(0x2545_F491), self.k());
        let speed = self.vel[0].hypot(self.vel[1]);
        let dir = if speed > 1.0 { [self.vel[0] / speed, self.vel[1] / speed] } else { [1.0, 0.0] };
        let off = (hash(s, 1) - 0.5) * 28.0 * k;
        self.puffs.push(Puff {
            born_ns: now,
            pos: [at[0] - dir[1] * off, at[1] + dir[0] * off],
            // Carried on by the stroke for a moment, then it sags.
            drift: [dir[0] * speed * 0.06, dir[1] * speed * 0.06 + 60.0 * k],
            half: (96.0 + 40.0 * n) * (0.8 + 0.4 * hash(s, 2)) * k,
            // The ribbon runs along +X of its tile: lay it along the stroke.
            rotation: dir[1].atan2(dir[0]) + (hash(s, 6) - 0.5) * 0.5,
            // Every puff starts somewhere else in the ribbon: no repeated picture.
            frame0: 3.0 + hash(s, 4) * 20.0,
            life: 0.55 + 0.30 * hash(s, 5),
        });
    }

    /// Decide what the frame at `now` contains. `pool_head` is the next free
    /// slot of the particle ring; `stream_fps` and `splash_frames` describe the atlases.
    pub fn frame(&mut self, now: u64, pool_head: u32, stream_fps: f32, splash_frames: f32) -> Frame {
        let k = self.k();
        let secs = |a: u64| now.saturating_sub(a) as f32 * 1e-9;
        let fade = match self.cancelled_ns {
            Some(c) => 1.0 - (secs(c) / 0.15).min(1.0),
            None => 1.0,
        };
        let clock = (now % 64_000_000_000) as f64 * 1e-9;
        let mut water = WaterDraw { refract_px: REFRACT_PX * k * fade, scroll: (clock * 0.35) as f32, caustic_gain: 0.10 * fade, body: BODY, clip: [0.0; 2], rim: None };
        // No fluid here: droplets are ballistic (no coupling to the grid),
        // fall fast and bounce off window tops with damped restitution.
        let mut f = Frame {
            opacity: fade,
            half_life: [0.05, 0.04, 0.03],
            haze_dir: [0.0, -1.0],
            particle_drag: 0.0,
            particle_gravity: GRAVITY * k,
            particle_bounce: [1.0, 420.0 * k],
            ..Default::default()
        };
        if self.trail_first_frame_ms.is_none() && self.lit_ns != 0 {
            self.trail_first_frame_ms = Some(now.saturating_sub(self.lit_ns) as f32 * 1e-6);
        }

        // ---- the stream ----
        self.puffs.retain(|p| now.saturating_sub(p.born_ns) as f32 * 1e-9 < p.life);
        for p in &self.puffs {
            let age = secs(p.born_ns);
            let u = age / p.life;
            let carried = 0.25 * (1.0 - (-age / 0.25).exp());
            let grow = 0.85 + 0.35 * ease(u * 1.4);
            f.sprites.push(FireSprite {
                pos: [p.pos[0] + p.drift[0] * carried, p.pos[1] + p.drift[1] * carried + 90.0 * k * u * u],
                half: [p.half * grow, p.half * grow],
                rotation: p.rotation,
                frame: p.frame0 + age * stream_fps,
                opacity: 0.7 * ease(age / 0.05) * (1.0 - ease((u - 0.35) / 0.65)) * fade,
                temp: 1.0,
            });
        }
        // The stream sheds a few droplets as it goes.
        let shed = std::mem::take(&mut self.shed);
        if shed > 0 && self.channeling && fade >= 1.0 {
            f.spawn = Spawn {
                start: pool_head,
                count: (shed * 2).min(8),
                origin: self.head,
                radii: [34.0 * k, 34.0 * k],
                speed: 300.0 * k,
                seed: self.seed ^ self.serial.wrapping_mul(0x9E37_79B9),
                life_scale: 0.6,
                size_scale: 0.34 * k,
                radial: 1.0,
                ..Default::default()
            };
        }
        let lit = match (self.channeling, self.released_ns) {
            (true, _) => ease(secs(self.lit_ns) / 0.08),
            (false, Some(r)) => 1.0 - ease(secs(r) / 1.2),
            _ => 0.0,
        }
        .max(if self.puffs.is_empty() { 0.0 } else { 0.6 })
            * fade;
        f.light = Light { pos: [self.head[0] - 520.0 * k, self.head[1] - 760.0 * k], height: 420.0 * k, range: 2600.0 * k, color: [KEY[0] * lit, KEY[1] * lit, KEY[2] * lit], ambient: 0.20 * fade };

        // ---- Crown Splash ----
        let mut splash_done = true;
        if let Some(b) = self.burst.as_mut() {
            let t = now.saturating_sub(b.t0_ns) as f32 * 1e-9;
            if b.first_frame_ms.is_none() {
                b.first_frame_ms = Some(now.saturating_sub(b.t0_ns) as f32 * 1e-6);
            }
            let e = (b.intensity * 0.5).clamp(0.0, 1.0);
            if t < SPLASH_CUT_S {
                splash_done = false;
                let u = t / SPLASH_S;
                let half = (400.0 + 80.0 * e) * k;
                // The impact point is a little below the middle of the tile.
                let at = [b.origin[0], b.origin[1] - 0.16 * half];
                let out = (1.0 - ease((u - 0.80) / 0.19)) * fade;
                f.burst = Some(FireSprite { pos: at, half: [half, half], rotation: 0.0, frame: u * (splash_frames - 1.0), opacity: out, temp: 1.0 });
                f.light = Light { pos: [at[0] - 420.0 * k, at[1] - 700.0 * k], height: 380.0 * k, range: 2600.0 * k, color: [KEY[0] * fade, KEY[1] * fade, KEY[2] * fade], ambient: 0.20 * fade };
                // Refraction dampens to nothing over the last half second.
                water.refract_px = REFRACT_PX * k * (1.0 - ease((t - 0.90) / 0.46)) * fade;
                water.caustic_gain = 0.10 * (1.0 - ease((t - 0.75) / 0.55)) * fade;
                if let Some([x0, x1, top]) = b.border {
                    // The crown stands on the border: it fades out just below it.
                    water.clip = [top + 4.0 * k, 64.0 * k];
                    // Ripples run out along the border while the droplets
                    // land on it, then the shimmer dies away.
                    let spread = (150.0 + 900.0 * ease(t / 0.7)) * k;
                    let glow = ease(t / 0.05) * (1.0 - ease((t - 0.30) / 1.0)) * fade * (0.8 + 0.4 * e);
                    water.rim = Some(([x0, x1, top, b.origin[0]], spread, glow));
                }
                if fade >= 1.0 && !b.spawned {
                    b.spawned = true;
                    // 200..320 droplets thrown up and out from the impact.
                    f.spawn = Spawn {
                        start: pool_head,
                        count: droplet_count(b.intensity),
                        origin: [b.origin[0], b.origin[1] - 22.0 * k],
                        radii: [110.0 * k, 12.0 * k],
                        speed: (1500.0 + 500.0 * e) * k,
                        seed: b.seed,
                        life_scale: 1.05,
                        size_scale: 0.42 * k,
                        // With a cone, `radial` switches the backwash off: nothing is thrown down.
                        radial: 1.0,
                        cone: 2.2,
                        dir: [0.0, -1.0],
                    };
                }
            }
        }
        if splash_done {
            self.burst = None;
            if self.puffs.is_empty() && !self.channeling {
                // Nothing wet is left: nothing is bent.
                water.refract_px = 0.0;
                water.caustic_gain = 0.0;
            }
        }
        f.water = Some(water);

        let trail_gone = self.puffs.is_empty() && !self.channeling;
        f.finished = (trail_gone && splash_done) || fade <= 0.0;
        f
    }

    pub fn finish(&mut self) {
        self.stop();
    }
}

/// Droplets thrown by one splash: 200..320.
pub fn droplet_count(intensity: f32) -> u32 {
    (200.0 + 120.0 * (intensity * 0.5).clamp(0.0, 1.0)).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use spell_ipc::waterpath::{self, WaterPath};

    const BASE: u64 = 1_000_000_000;

    /// Drive the replay gesture: 1000 Hz samples, 120 Hz frames.
    fn replay(mut each: impl FnMut(f32, &Frame, &Hydro)) -> Hydro {
        let path = WaterPath::new(3840.0, 2160.0, 4501);
        let samples = path.samples();
        let mut a = Hydro::default();
        a.set_scale(2160.0);
        let (mut next, mut splashed, mut out, mut head) = (0usize, false, false, 0u32);
        for i in 0..=260u64 {
            let now = BASE + i * 1_000_000_000 / 120;
            let t = (now - BASE) as f64 * 1e-9;
            if i == 0 {
                a.ignite(BASE, [samples[0].x, samples[0].y], 4501);
            }
            while next < samples.len() && samples[next].t <= t {
                let (s, q) = (samples[next], samples[next.saturating_sub(1)]);
                a.pointer(BASE + (s.t * 1e9) as u64, [s.x, s.y], [(s.x - q.x) * 1000.0, (s.y - q.y) * 1000.0]);
                next += 1;
            }
            if !splashed && t >= waterpath::T_SPLASH {
                splashed = true;
                let o = path.splash_origin();
                a.splash(BASE + (waterpath::T_SPLASH * 1e9) as u64, [o.0, o.1], 1.5, 4501, &[path.neighbour_px()]);
            }
            if !out && t >= waterpath::T_RELEASE + 0.25 {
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
    fn the_arc_lays_a_stream_that_refracts_and_sheds_droplets() {
        let (mut most, mut shed) = (0usize, 0u32);
        replay(|t, f, _| {
            let w = f.water.expect("not a water frame");
            if t < 0.48 {
                most = most.max(f.sprites.len());
                shed += f.spawn.count;
                assert!(f.burst.is_none() && w.rim.is_none());
                assert!((w.refract_px - REFRACT_PX).abs() < 1e-3);
            }
            assert!(f.sprites.len() < MAX_FIRE_SPRITES - 1);
            assert!(f.impulses.is_empty() && !f.wind);
            assert!(f.particle_gravity > 3000.0 && f.particle_bounce[0] > 0.0);
        });
        assert!(most >= 6, "only {most} stream puffs");
        assert!((10..120).contains(&shed), "{shed} droplets shed by the stream");
    }

    #[test]
    fn the_splash_stands_on_the_border_throws_200_to_320_droplets_and_lights_the_rim() {
        let path = WaterPath::new(3840.0, 2160.0, 4501);
        let [nx, ny, nw, _] = path.neighbour_px();
        let o = path.splash_origin();
        let (mut first, mut last_frame, mut thrown, mut rim_peak, mut spread_max) = (None, 0.0f32, 0u32, 0.0f32, 0.0f32);
        replay(|t, f, _| {
            let w = f.water.unwrap();
            if let Some(s) = f.burst {
                first.get_or_insert(t);
                assert!(s.frame >= last_frame, "splash frames run backwards");
                last_frame = s.frame;
                assert_eq!(s.pos[0], o.0);
                assert!(s.pos[1] < o.1 && s.rotation == 0.0);
                // Kept out of the window below the border.
                assert!(w.clip[0] >= ny as f32 && w.clip[0] < ny as f32 + 8.0 && w.clip[1] > 0.0);
                let (edge, spread, glow) = w.rim.expect("no rim reflection");
                assert_eq!(edge, [nx as f32, (nx + nw) as f32, ny as f32, o.0]);
                rim_peak = rim_peak.max(glow);
                spread_max = spread_max.max(spread);
            }
            if f.spawn.cone > 0.0 {
                thrown += f.spawn.count;
                assert_eq!(f.spawn.dir, [0.0, -1.0]);
                assert!(f.spawn.origin[1] < ny as f32, "droplets start inside the window");
            }
        });
        assert!((first.unwrap() - 0.60).abs() < 0.01, "splash first drawn at {first:?}");
        assert!(last_frame > 61.0, "splash ends on frame {last_frame}");
        assert!((200..=320).contains(&thrown), "{thrown} droplets");
        assert!(rim_peak > 0.8 && spread_max > 900.0);
        assert_eq!(droplet_count(0.0), 200);
        assert_eq!(droplet_count(9.0), 320);
    }

    #[test]
    fn refraction_and_the_rim_are_gone_before_2_seconds() {
        let (mut gone, mut late_refract, mut late_rim) = (0.0f32, 1.0f32, 1.0f32);
        let a = replay(|t, f, _| {
            if !f.finished {
                gone = t;
            }
            if t > 1.95 {
                let w = f.water.unwrap();
                late_refract = w.refract_px;
                late_rim = w.rim.map(|r| r.2).unwrap_or(0.0);
            }
        });
        assert!(gone > 1.6 && gone < 2.0, "still drawing at {gone} s");
        assert!(late_refract < 0.01 && late_rim < 0.01, "refraction {late_refract} px, rim {late_rim} at the end");
        assert!(!a.active());
    }

    #[test]
    fn a_splash_on_open_desktop_has_no_rim_and_no_clip() {
        let mut a = Hydro::default();
        a.set_scale(2160.0);
        a.splash(BASE, [900.0, 700.0], 1.0, 7, &[[1000, 800, 600, 400]]);
        let f = a.frame(BASE + 100_000_000, 0, 30.0, 64.0);
        let w = f.water.unwrap();
        assert!(w.rim.is_none() && w.clip == [0.0; 2] && f.burst.is_some());
    }

    #[test]
    fn cancel_fades_out_in_150_ms() {
        let mut a = Hydro::default();
        a.set_scale(2160.0);
        a.ignite(BASE, [500.0, 500.0], 1);
        for i in 0..200u64 {
            a.pointer(BASE + i * 1_000_000, [500.0 + i as f32 * 1.2, 500.0], [1200.0, 0.0]);
        }
        assert!(!a.frame(BASE + 200_000_000, 0, 30.0, 64.0).finished);
        a.cancel(BASE + 200_000_000);
        assert!(!a.channeling());
        let f = a.frame(BASE + 280_000_000, 0, 30.0, 64.0);
        assert!(f.opacity > 0.0 && f.opacity < 1.0 && f.spawn.count == 0);
        assert!(a.frame(BASE + 351_000_000, 0, 30.0, 64.0).finished);
    }
}
