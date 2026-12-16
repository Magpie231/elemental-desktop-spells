//! 02_wind_smoke activation (SPEC 02 section 2): the Wind Slash. A crisp
//! straight stroke of at least 1800 px/s that lasts 80 to 280 ms launches
//! the slash when it ends, along the direction of the stroke. Pure: fed
//! pointer positions and speeds, returns the stroke that was recognised.
//! (The smoke channelling itself uses `fire::Channel`.)

/// Speed that makes a stroke a slash, px/s on a 2160p output.
pub const SLASH_SPEED: f32 = 1800.0;
/// The stroke has ended when the speed falls below this share of it.
pub const END_SHARE: f32 = 0.6;
pub const SLASH_MIN_S: f64 = 0.080;
pub const SLASH_MAX_S: f64 = 0.280;
pub const COOLDOWN_S: f64 = 0.75;
/// Chord over path length of the stroke: 1 is a straight line. A shallow
/// arc of 40 degrees still has 0.98; half a circle has 0.64.
pub const STRAIGHT_MIN: f32 = 0.95;
/// With no samples for this long the pointer has stopped.
pub const STALL_S: f64 = 0.012;
/// Wind Slash timeline, seconds after the launch.
pub const SLASH_DECAY_S: f64 = 0.85;
pub const SLASH_END_S: f64 = 1.40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Where the stroke began and ended, hero px.
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// Unit direction of the stroke.
    pub dir: (f32, f32),
    pub duration_s: f64,
    /// Mean speed, px/s on a 2160p output.
    pub speed: f32,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    t0: f64,
    from: (f32, f32),
    last: (f32, f32),
    last_t: f64,
    path: f32,
}

#[derive(Debug, Default)]
pub struct Slash {
    run: Option<Run>,
    last_hit: Option<f64>,
    /// 2160 / hero height: lengths and speeds are judged at 2160p.
    pub scale: f32,
}

impl Slash {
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
                if eligible && speed >= SLASH_SPEED {
                    self.run = Some(Run { t0: t, from: at, last: at, last_t: t, path: 0.0 });
                }
                None
            }
            Some(r) => {
                r.path += (at.0 - r.last.0).hypot(at.1 - r.last.1);
                r.last = at;
                r.last_t = t;
                if eligible && speed >= SLASH_SPEED * END_SHARE {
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
        if !(SLASH_MIN_S..=SLASH_MAX_S).contains(&duration_s) || chord < 1.0 || chord / r.path.max(1e-3) < STRAIGHT_MIN || self.in_cooldown(t) {
            return None;
        }
        self.last_hit = Some(t);
        let k = if self.scale > 0.0 { self.scale } else { 1.0 };
        Some(Hit { from: r.from, to: r.last, dir: (dx / chord, dy / chord), duration_s, speed: r.path * k / duration_s as f32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinematics::Kinematics;
    use spell_ipc::windpath::{self, WindPath};

    /// A stroke along +x at `speed` px/s for `ms`, sampled at 1000 Hz, then at rest.
    fn stroke(s: &mut Slash, t0: f64, speed: f32, ms: u32, bend: f32) -> Option<(f64, Hit)> {
        let mut hit = None;
        let (mut x, mut y) = (100.0f32, 500.0f32);
        for i in 0..ms + 30 {
            let t = t0 + i as f64 * 0.001;
            let v = if i < ms { speed } else { 0.0 };
            let ang = bend * i as f32 / ms as f32;
            x += v * 0.001 * ang.cos();
            y += v * 0.001 * ang.sin();
            if let Some(h) = s.push(t, (x, y), v, true) {
                hit.get_or_insert((t, h));
            }
        }
        hit
    }

    #[test]
    fn a_crisp_straight_stroke_launches_the_slash_when_it_ends() {
        let mut s = Slash::default();
        let (t, h) = stroke(&mut s, 1.0, 2600.0, 120, 0.0).expect("no slash");
        assert!((t - 1.120).abs() < 0.002, "launched at {t}");
        assert!((h.duration_s - 0.120).abs() < 0.003);
        assert!((h.dir.0 - 1.0).abs() < 1e-3 && h.dir.1.abs() < 1e-3);
        assert!((h.speed - 2600.0).abs() < 80.0, "mean speed {}", h.speed);
    }

    #[test]
    fn too_slow_too_short_too_long_or_curved_strokes_do_not() {
        assert!(stroke(&mut Slash::default(), 1.0, 1500.0, 150, 0.0).is_none(), "slow");
        assert!(stroke(&mut Slash::default(), 1.0, 2600.0, 60, 0.0).is_none(), "60 ms");
        assert!(stroke(&mut Slash::default(), 1.0, 2600.0, 320, 0.0).is_none(), "320 ms");
        // A half circle is a sweep, not a slash; a shallow arc still is one.
        assert!(stroke(&mut Slash::default(), 1.0, 2600.0, 150, std::f32::consts::PI).is_none(), "half circle");
        assert!(stroke(&mut Slash::default(), 1.0, 2600.0, 150, 0.6).is_some(), "shallow arc");
        // Not over a window.
        let mut s = Slash::default();
        assert!((0..200).all(|i| s.push(i as f64 * 0.001, (i as f32 * 3.0, 0.0), if i < 120 { 3000.0 } else { 0.0 }, false).is_none()));
    }

    #[test]
    fn cooldown_is_750_ms_and_a_dead_stop_is_seen_by_the_clock() {
        let mut s = Slash::default();
        assert!(stroke(&mut s, 1.0, 2600.0, 120, 0.0).is_some());
        assert!(stroke(&mut s, 1.5, 2600.0, 120, 0.0).is_none(), "inside the cooldown");
        assert!(s.in_cooldown(1.8) && !s.in_cooldown(1.9));
        assert!(stroke(&mut s, 2.0, 2600.0, 120, 0.0).is_some());
        // The pointer stops and sends nothing more: the stall timer ends the stroke.
        let mut s = Slash::default();
        for i in 0..100 {
            assert!(s.push(5.0 + i as f64 * 0.001, (i as f32 * 2.6, 0.0), 2600.0, true).is_none());
        }
        assert_eq!(s.tick(5.105), None);
        let d = s.deadline().unwrap();
        assert!((d - 5.111).abs() < 1e-6);
        let h = s.tick(d + 1e-6).expect("stall did not end the stroke");
        assert!((h.duration_s - 0.099).abs() < 1e-6);
    }

    /// The replay gesture through the real kinematics: no slash during the
    /// sweep, one at 0.60 s, pointing up-left, on a 4K and a 1080p output.
    #[test]
    fn replay_path_slashes_at_600_ms() {
        for (w, h) in [(3840.0f32, 2160.0f32), (1920.0, 1080.0)] {
            let path = WindPath::new(w, h, 4401);
            let mut kin = Kinematics::new();
            let mut s = Slash { scale: 2160.0 / h, ..Default::default() };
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
            assert!((t - windpath::T_SLASH).abs() < 0.004, "{w}x{h}: slash at {t}");
            let want = path.slash_dir();
            assert!((hit.dir.0 - want.0).abs() < 0.02 && (hit.dir.1 - want.1).abs() < 0.02, "direction {:?}", hit.dir);
            let end = path.slash_end();
            assert!((hit.to.0 - end.0).hypot(hit.to.1 - end.1) < 12.0 * h / 2160.0, "origin {:?} vs {end:?}", hit.to);
        }
    }
}
