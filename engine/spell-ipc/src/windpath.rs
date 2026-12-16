//! The deterministic `02_wind_smoke` replay gesture (SPEC 02 section 3): a
//! curved channelling sweep that grazes the top-left corner of a
//! neighbouring window, then a crisp diagonal slash whose end launches the
//! Wind Slash at 0.60 s. Shared by `spell-ctl replay` and
//! `spell-overlay --offscreen`, like `firepath`.

use crate::buttons;
use crate::firepath::Sample;

/// End of the curved sweep, seconds.
pub const T_SWEEP_END: f64 = 0.48;
/// The slash stroke runs from here ...
pub const T_SLASH_START: f64 = 0.49;
/// ... to here, where it stops dead.
pub const T_STROKE_END: f64 = 0.592;
/// The Wind Slash launches: the daemon's velocity filter sees the stop
/// about 8 ms after it happened.
pub const T_SLASH: f64 = 0.60;
/// The stance chord is released and the pointer rests from here on.
pub const T_RELEASE: f64 = 0.62;
pub const T_PATH_END: f64 = 0.80;

/// The neighbouring window the sweep grazes, as fractions of the output:
/// x, y, width, height. The harness opens a window there (or hands this
/// rect to the offscreen renderer).
pub const NEIGHBOUR: [f32; 4] = [0.56, 0.48, 0.30, 0.42];

#[derive(Clone, Copy, Debug)]
pub struct WindPath {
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

impl WindPath {
    pub fn new(w: f32, h: f32, seed: u32) -> WindPath {
        WindPath { w, h, seed, rate_hz: 1000.0 }
    }

    /// Lengths are authored for 2160p.
    fn k(&self) -> f64 {
        self.h as f64 / 2160.0
    }

    /// Where the sweep ends and the slash starts: above the window's top
    /// edge, a little to the right of its corner.
    fn turn(&self) -> (f64, f64) {
        let k = self.k();
        let (cx, cy) = ((NEIGHBOUR[0] * self.w) as f64, (NEIGHBOUR[1] * self.h) as f64);
        (cx + 160.0 * k, cy - 77.0 * k)
    }

    /// Unit direction of the slash stroke: up and to the left, into open desktop.
    pub fn slash_dir(&self) -> (f32, f32) {
        (-std::f32::consts::FRAC_1_SQRT_2, -std::f32::consts::FRAC_1_SQRT_2)
    }

    /// Position at time `t` (seconds), in hero px.
    pub fn at(&self, t: f64) -> (f32, f32) {
        let k = self.k();
        let (bx, by) = self.turn();
        // Sweep: 560 px to the right and slightly up, with an S of +-60 px
        // across it. Its speed stays below 1500 px/s (at 2160p), well under
        // the slash threshold. The seed nudges the S a little.
        let (dx, dy) = (0.927, -0.375);
        let len = 560.0 * k;
        let amp = (56.0 + 8.0 * unit(self.seed, 1) as f64) * k;
        if t <= T_SWEEP_END {
            let u = (t.max(0.0)) / T_SWEEP_END;
            let along = len * (u - 1.0);
            let across = amp * (std::f64::consts::TAU * u).sin();
            return ((bx + dx * along + (-dy) * across) as f32, (by + dy * along + dx * across) as f32);
        }
        // Slash: 440 px in 102 ms at constant speed (4300 px/s at 2160p), stopping dead.
        let (sx, sy) = self.slash_dir();
        let u = ((t - T_SLASH_START) / (T_STROKE_END - T_SLASH_START)).clamp(0.0, 1.0);
        let along = 440.0 * k * u;
        ((bx + sx as f64 * along) as f32, (by + sy as f64 * along) as f32)
    }

    /// Where the slash stroke ends: the Wind Slash launches from here.
    pub fn slash_end(&self) -> (f32, f32) {
        self.at(T_SLASH)
    }

    /// The neighbouring window in px: x, y, w, h.
    pub fn neighbour_px(&self) -> [i32; 4] {
        [(NEIGHBOUR[0] * self.w).round() as i32, (NEIGHBOUR[1] * self.h).round() as i32, (NEIGHBOUR[2] * self.w).round() as i32, (NEIGHBOUR[3] * self.h).round() as i32]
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
    fn sweep_is_slow_and_curved_and_the_slash_fast_and_straight() {
        for (w, h) in [(3840.0f32, 2160.0f32), (1920.0, 1080.0)] {
            let p = WindPath::new(w, h, 4401);
            let s = p.samples();
            assert_eq!(s.len(), 801);
            let k = 2160.0 / h;
            let speed = |i: usize| ((s[i].x - s[i - 1].x).hypot(s[i].y - s[i - 1].y)) * 1000.0 * k;
            let sweep_max = (1..480).map(speed).fold(0.0f32, f32::max);
            assert!(sweep_max < 1500.0, "sweep peaks at {sweep_max} px/s");
            let slash_min = (492..592).map(speed).fold(f32::MAX, f32::min);
            assert!(slash_min > 3500.0, "slash dips to {slash_min} px/s");
            assert!((601..800).all(|i| speed(i) == 0.0));
            // The slash is a straight line.
            let (a, b) = (s[490], s[600]);
            let chord = (b.x - a.x).hypot(b.y - a.y);
            let path: f32 = (491..=600).map(|i| (s[i].x - s[i - 1].x).hypot(s[i].y - s[i - 1].y)).sum();
            assert!(chord / path > 0.999);
        }
    }

    #[test]
    fn the_pointer_never_enters_the_neighbouring_window() {
        let p = WindPath::new(3840.0, 2160.0, 4401);
        let [x, y, w, h] = p.neighbour_px();
        for s in p.samples() {
            let inside = s.x >= x as f32 && s.x < (x + w) as f32 && s.y >= y as f32 && s.y < (y + h) as f32;
            assert!(!inside, "inside the window at t = {}", s.t);
        }
        // ... and passes within 120 px of its top-left corner.
        let near = p.samples().iter().map(|s| (s.x - x as f32).hypot(s.y - y as f32)).fold(f32::MAX, f32::min);
        assert!(near < 120.0, "closest approach {near} px");
    }
}
