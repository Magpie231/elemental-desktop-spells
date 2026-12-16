//! The deterministic `01_fire` replay gesture (SPEC 01 section 3): an
//! S-curve channelling sweep for 0.65 s, then a whip-flick whose apex sets
//! off the Ignition Burst at 0.70 s. Shared by `spell-ctl replay` (which
//! feeds it to the daemon at 1000 Hz) and `spell-overlay --offscreen` (which
//! renders the same motion on a virtual clock).

use crate::buttons;

/// End of the S-curve sweep, seconds.
pub const T_SWEEP_END: f64 = 0.65;
/// The whip reverses here; the daemon detects the burst within a few ms.
pub const T_APEX: f64 = 0.695;
/// Nominal burst time of the replay sequence.
pub const T_BURST: f64 = 0.70;
/// The fire chord is released and the pointer rests from here on.
pub const T_RELEASE: f64 = 0.715;
/// Samples (at rest) are sent until here so that consumers see the stop.
pub const T_PATH_END: f64 = 0.80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub x: f32,
    pub y: f32,
    /// `buttons::SIDE_FWD` (BTN_EXTRA, the fire stance chord) while channelling.
    pub buttons: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct FirePath {
    pub w: f32,
    pub h: f32,
    pub seed: u32,
    pub rate_hz: f64,
}

fn unit(seed: u32, salt: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

impl FirePath {
    pub fn new(w: f32, h: f32, seed: u32) -> FirePath {
        FirePath { w, h, seed, rate_hz: 1000.0 }
    }

    /// Position at time `t` (seconds), in hero px.
    pub fn at(&self, t: f64) -> (f32, f32) {
        let (w, h) = (self.w, self.h);
        // The seed nudges the amplitude and height a little; the timing is fixed.
        let amp = h * (0.125 + 0.015 * unit(self.seed, 1));
        let y0 = h * (0.535 + 0.02 * (unit(self.seed, 2) - 0.5));
        let (x0, x1) = (w * 0.20, w * 0.555);
        let om = std::f64::consts::TAU / T_SWEEP_END;
        let sweep = |t: f64| -> (f64, f64) {
            let u = t / T_SWEEP_END;
            (x0 as f64 + (x1 - x0) as f64 * u, y0 as f64 - amp as f64 * (om * t).sin())
        };
        if t <= T_SWEEP_END {
            let (x, y) = sweep(t.max(0.0));
            return (x as f32, y as f32);
        }
        // The whip leaves the sweep with its velocity, accelerates up and to
        // the right, and snaps back at the apex.
        let (xe, ye) = sweep(T_SWEEP_END);
        let (vx, vy) = ((x1 - x0) as f64 / T_SWEEP_END, -(amp as f64) * om);
        let out = |d: f64| -> (f64, f64) {
            let k = d / (T_APEX - T_SWEEP_END);
            (xe + vx * d + w as f64 * 0.016 * k * k, ye + vy * d - h as f64 * 0.045 * k * k)
        };
        if t <= T_APEX {
            let (x, y) = out(t - T_SWEEP_END);
            return (x as f32, y as f32);
        }
        let (xa, ya) = out(T_APEX - T_SWEEP_END);
        let k = ((t - T_APEX) / (T_RELEASE - T_APEX)).min(1.0);
        // Snap back along the stroke and come to rest (ease-out).
        let back = 1.0 - (1.0 - k) * (1.0 - k);
        ((xa - w as f64 * 0.018 * back) as f32, (ya + h as f64 * 0.034 * back) as f32)
    }

    /// Where the whip reverses: the origin of the Ignition Burst.
    pub fn apex(&self) -> (f32, f32) {
        self.at(T_APEX)
    }

    pub fn samples(&self) -> Vec<Sample> {
        let n = (T_PATH_END * self.rate_hz) as usize;
        (0..=n)
            .map(|i| {
                let t = i as f64 / self.rate_hz;
                let (x, y) = self.at(t);
                Sample { t, x, y, buttons: if t < T_RELEASE { buttons::SIDE_FWD } else { 0 } }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_is_deterministic_and_continuous() {
        let p = FirePath::new(3840.0, 2160.0, 4301);
        let (a, b) = (p.samples(), FirePath::new(3840.0, 2160.0, 4301).samples());
        assert_eq!(a, b);
        assert_eq!(a.len(), 801);
        // No jump larger than a fast stroke allows (12 px per ms = 12000 px/s).
        for w in a.windows(2) {
            let d = ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2)).sqrt();
            assert!(d < 12.0, "jump of {d} px at t = {}", w[1].t);
        }
        assert_ne!(FirePath::new(3840.0, 2160.0, 4302).at(0.3), p.at(0.3));
    }

    #[test]
    fn sweep_runs_left_to_right_and_stays_on_the_output() {
        let p = FirePath::new(3840.0, 2160.0, 4301);
        let mut last_x = 0.0;
        for s in p.samples().iter().filter(|s| s.t <= T_APEX) {
            assert!(s.x >= last_x, "x goes back at t = {}", s.t);
            last_x = s.x;
            assert!(s.x > 0.0 && s.x < 3840.0 && s.y > 0.0 && s.y < 2160.0);
        }
        // Fast enough to channel on speed alone (650 px/s), even at 1080p.
        let q = FirePath::new(1920.0, 1080.0, 4301);
        let (a, b) = (q.at(0.30), q.at(0.31));
        assert!(((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() / 0.01 > 650.0);
    }

    #[test]
    fn the_whip_reverses_at_the_apex_and_then_rests() {
        let p = FirePath::new(3840.0, 2160.0, 4301);
        let (before, apex, after) = (p.at(T_APEX - 0.005), p.apex(), p.at(T_APEX + 0.005));
        assert!(apex.0 > before.0 && after.0 < apex.0, "x reverses");
        assert!(apex.1 < before.1 && after.1 > apex.1, "y reverses");
        assert_eq!(p.at(T_RELEASE), p.at(T_PATH_END));
        let s = p.samples();
        assert!(s.iter().filter(|s| s.t < T_RELEASE).all(|s| s.buttons == buttons::SIDE_FWD));
        assert!(s.iter().filter(|s| s.t >= T_RELEASE).all(|s| s.buttons == 0));
    }
}
