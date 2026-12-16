//! 03_water_refraction activation (SPEC 03 section 2): the Crown Splash. A
//! fast stroke (at least 1800 px/s for 50 to 300 ms) sets it off where it
//! ends, if it was a plunge (pointing down) or ended in a sharp stop (from
//! full speed to under half of it within 20 ms). Pure, like `wind::Slash`,
//! and it reports the same `wind::Hit`. (The stream itself uses
//! `fire::Channel`.)

use crate::wind::Hit;

/// Speed that makes a stroke count, px/s on a 2160p output.
pub const STROKE_SPEED: f32 = 1800.0;
/// The stroke has ended when the speed falls below this share of it.
pub const END_SHARE: f32 = 0.5;
pub const STROKE_MIN_S: f64 = 0.050;
pub const STROKE_MAX_S: f64 = 0.300;
pub const COOLDOWN_S: f64 = 0.80;
/// Chord over path length of the stroke: 1 is a straight line.
pub const STRAIGHT_MIN: f32 = 0.90;
/// A plunge points down at least this much (y of the unit direction; 0.70
/// is within 45 degrees of straight down).
pub const PLUNGE_DOWN_MIN: f32 = 0.70;
/// A sharp stop: the stroke ends within this long of its last sample at full speed.
pub const SHARP_STOP_S: f64 = 0.020;
/// With no samples for this long the pointer has stopped.
pub const STALL_S: f64 = 0.012;
/// Crown Splash timeline, seconds after the impact (0.60 s of the replay):
/// Decay at 1.50 s, gone by 2.00 s.
pub const SPLASH_DECAY_S: f64 = 0.90;
pub const SPLASH_END_S: f64 = 1.40;
/// A splash this close above a window's top border (or this far inside
/// it), px at 2160p, lands on the border.
pub const SNAP_ABOVE_PX: f32 = 120.0;
pub const SNAP_BELOW_PX: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
struct Run {
    t0: f64,
    from: (f32, f32),
    last: (f32, f32),
    last_t: f64,
    /// Last sample at full stroke speed.
    fast_t: f64,
    path: f32,
}

#[derive(Debug, Default)]
pub struct Plunge {
    run: Option<Run>,
    last_hit: Option<f64>,
    /// 2160 / hero height: lengths and speeds are judged at 2160p.
    pub scale: f32,
}

impl Plunge {
    pub fn reset(&mut self) {
        self.run = None;
    }

    pub fn in_cooldown(&self, t: f64) -> bool {
        self.last_hit.is_some_and(|b| t - b < COOLDOWN_S)
    }

    /// One pointer sample. `speed` is in hero px/s; `eligible` says the
    /// stroke may count (bare desktop, or the stance chord).
    pub fn push(&mut self, t: f64, at: (f32, f32), speed: f32, eligible: bool) -> Option<Hit> {
        let speed = speed * if self.scale > 0.0 { self.scale } else { 1.0 };
        match self.run.as_mut() {
            None => {
                if eligible && speed >= STROKE_SPEED {
                    self.run = Some(Run { t0: t, from: at, last: at, last_t: t, fast_t: t, path: 0.0 });
                }
                None
            }
            Some(r) => {
                r.path += (at.0 - r.last.0).hypot(at.1 - r.last.1);
                r.last = at;
                r.last_t = t;
                if eligible && speed >= STROKE_SPEED {
                    r.fast_t = t;
                }
                if eligible && speed >= STROKE_SPEED * END_SHARE {
                    return None;
                }
                self.end(t)
            }
        }
    }

    /// Time passing with no samples: the pointer stopped dead.
    pub fn tick(&mut self, t: f64) -> Option<Hit> {
        match self.run {
            Some(r) if t - r.last_t >= STALL_S => self.end(r.last_t),
            _ => None,
        }
    }

    pub fn deadline(&self) -> Option<f64> {
        self.run.map(|r| r.last_t + STALL_S)
    }

    fn end(&mut self, t: f64) -> Option<Hit> {
        let r = self.run.take()?;
        let duration_s = t - r.t0;
        let (dx, dy) = (r.last.0 - r.from.0, r.last.1 - r.from.1);
        let chord = dx.hypot(dy);
        if !(STROKE_MIN_S..=STROKE_MAX_S).contains(&duration_s) || chord < 1.0 || chord / r.path.max(1e-3) < STRAIGHT_MIN || self.in_cooldown(t) {
            return None;
        }
        let plunge = dy / chord >= PLUNGE_DOWN_MIN;
        let sharp = t - r.fast_t <= SHARP_STOP_S;
        if !plunge && !sharp {
            return None;
        }
        self.last_hit = Some(t);
        let k = if self.scale > 0.0 { self.scale } else { 1.0 };
        Some(Hit { from: r.from, to: r.last, dir: (dx / chord, dy / chord), duration_s, speed: r.path * k / duration_s as f32 })
    }
}

/// Where a splash at `at` lands: on the top border of the window it was
/// struck just above (or just inside), else where it is. `rects` are
/// x, y, w, h in hero px, bottom of the stack first; `k` is hero height / 2160.
/// Returns the origin and whether it is on a border.
pub fn snap_to_top_border(at: (f32, f32), rects: &[[f32; 4]], k: f32) -> ((f32, f32), bool) {
    let mut best: Option<f32> = None;
    for r in rects {
        let top = r[1];
        if at.0 >= r[0] && at.0 <= r[0] + r[2] && at.1 >= top - SNAP_ABOVE_PX * k && at.1 <= top + SNAP_BELOW_PX * k && best.is_none_or(|b| (top - at.1).abs() < (b - at.1).abs()) {
            best = Some(top);
        }
    }
    match best {
        Some(top) => ((at.0, top), true),
        None => (at, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinematics::Kinematics;
    use spell_ipc::waterpath::{self, WaterPath};

    /// A stroke along `dir` at `speed` px/s for `ms`, then slowing to rest
    /// over `brake_ms` (0: a dead stop), sampled at 1000 Hz.
    fn stroke(p: &mut Plunge, t0: f64, dir: (f32, f32), speed: f32, ms: u32, brake_ms: u32) -> Option<(f64, Hit)> {
        let mut hit = None;
        let (mut x, mut y) = (800.0f32, 300.0f32);
        for i in 0..ms + brake_ms + 30 {
            let t = t0 + i as f64 * 0.001;
            let v = if i < ms {
                speed
            } else if i < ms + brake_ms {
                speed * (1.0 - (i - ms) as f32 / brake_ms as f32)
            } else {
                0.0
            };
            x += v * 0.001 * dir.0;
            y += v * 0.001 * dir.1;
            if let Some(h) = p.push(t, (x, y), v, true) {
                hit.get_or_insert((t, h));
            }
        }
        hit
    }

    #[test]
    fn a_plunge_splashes_where_it_ends() {
        let mut p = Plunge::default();
        let (t, h) = stroke(&mut p, 1.0, (0.0, 1.0), 3000.0, 100, 0).expect("no splash");
        assert!((t - 1.100).abs() < 0.002, "splashed at {t}");
        assert!(h.dir.1 > 0.999 && (h.to.1 - 600.0).abs() < 4.0);
        // A plunge may also ease out: it is the direction that counts.
        assert!(stroke(&mut Plunge::default(), 1.0, (0.3, 0.954), 3000.0, 100, 60).is_some());
    }

    #[test]
    fn a_sideways_stroke_needs_a_sharp_stop() {
        assert!(stroke(&mut Plunge::default(), 1.0, (1.0, 0.0), 3000.0, 100, 0).is_some(), "dead stop");
        assert!(stroke(&mut Plunge::default(), 1.0, (1.0, 0.0), 3000.0, 100, 12).is_some(), "12 ms brake");
        assert!(stroke(&mut Plunge::default(), 1.0, (1.0, 0.0), 3000.0, 100, 120).is_none(), "eased out");
        assert!(stroke(&mut Plunge::default(), 1.0, (0.0, -1.0), 3000.0, 100, 120).is_none(), "upward, eased out");
    }

    #[test]
    fn slow_long_short_or_ineligible_strokes_do_not_splash() {
        assert!(stroke(&mut Plunge::default(), 1.0, (0.0, 1.0), 1500.0, 100, 0).is_none(), "too slow");
        assert!(stroke(&mut Plunge::default(), 1.0, (0.0, 1.0), 3000.0, 30, 0).is_none(), "too short");
        assert!(stroke(&mut Plunge::default(), 1.0, (0.0, 1.0), 3000.0, 400, 0).is_none(), "too long");
        let mut p = Plunge::default();
        assert!((0..200).all(|i| p.push(i as f64 * 0.001, (0.0, i as f32 * 3.0), if i < 120 { 3000.0 } else { 0.0 }, false).is_none()));
    }

    #[test]
    fn cooldown_is_800_ms_and_a_dead_stop_is_seen_by_the_clock() {
        let mut p = Plunge::default();
        assert!(stroke(&mut p, 1.0, (0.0, 1.0), 3000.0, 100, 0).is_some());
        assert!(stroke(&mut p, 1.6, (0.0, 1.0), 3000.0, 100, 0).is_none(), "inside the cooldown");
        assert!(p.in_cooldown(1.85) && !p.in_cooldown(1.95));
        assert!(stroke(&mut p, 2.0, (0.0, 1.0), 3000.0, 100, 0).is_some());
        let mut p = Plunge::default();
        for i in 0..100 {
            assert!(p.push(5.0 + i as f64 * 0.001, (0.0, i as f32 * 3.0), 3000.0, true).is_none());
        }
        let d = p.deadline().unwrap();
        assert!((d - 5.111).abs() < 1e-6);
        assert!(p.tick(d + 1e-6).is_some(), "stall did not end the stroke");
    }

    #[test]
    fn a_splash_just_above_a_window_lands_on_its_top_border() {
        let rects = [[1000.0, 600.0, 800.0, 500.0], [200.0, 900.0, 300.0, 300.0]];
        assert_eq!(snap_to_top_border((1300.0, 592.0), &rects, 1.0), ((1300.0, 600.0), true));
        assert_eq!(snap_to_top_border((1300.0, 630.0), &rects, 1.0), ((1300.0, 600.0), true));
        assert_eq!(snap_to_top_border((1300.0, 400.0), &rects, 1.0), ((1300.0, 400.0), false), "too far above");
        assert_eq!(snap_to_top_border((900.0, 595.0), &rects, 1.0), ((900.0, 595.0), false), "beside it");
        assert_eq!(snap_to_top_border((1300.0, 530.0), &rects, 0.5), ((1300.0, 530.0), false), "the reach scales with the output");
    }

    /// The replay gesture through the real kinematics: nothing during the
    /// arc, one splash at 0.60 s just above the border, on 4K and 1080p.
    #[test]
    fn replay_path_splashes_at_600_ms() {
        for (w, h) in [(3840.0f32, 2160.0f32), (1920.0, 1080.0)] {
            let path = WaterPath::new(w, h, 4501);
            let mut kin = Kinematics::new();
            let mut s = Plunge { scale: 2160.0 / h, ..Default::default() };
            let mut hits = Vec::new();
            let mut prev = path.at(0.0);
            for p in path.samples() {
                let d = kin.update(1_000_000_000 + (p.t * 1e9) as u64, (p.x - prev.0) as f64, (p.y - prev.1) as f64);
                prev = (p.x, p.y);
                if let Some(hit) = s.push(1.0 + p.t, (p.x, p.y), d.speed(), true) {
                    hits.push((p.t, hit));
                }
            }
            assert_eq!(hits.len(), 1, "{w}x{h}: {hits:?}");
            let (t, hit) = hits[0];
            assert!((t - waterpath::T_SPLASH).abs() < 0.004, "{w}x{h}: splash at {t}");
            assert!(hit.dir.1 > 0.99, "direction {:?}", hit.dir);
            let n = path.neighbour_px();
            let rect = [n[0] as f32, n[1] as f32, n[2] as f32, n[3] as f32];
            let (origin, on_border) = snap_to_top_border(hit.to, &[rect], h / 2160.0);
            assert!(on_border);
            let want = path.splash_origin();
            assert!((origin.0 - want.0).abs() < 1.0 && origin.1 == want.1, "origin {origin:?} vs {want:?}");
        }
    }
}
