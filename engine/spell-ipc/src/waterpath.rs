//! The deterministic `03_water_refraction` replay gesture (SPEC 03 section
//! 3): a flowing arc across the middle of the output, then a crisp plunge
//! straight down that stops right on the top border of a neighbouring
//! window, where the Crown Splash goes off at 0.60 s. Shared by
//! `spell-ctl replay` and `spell-overlay --offscreen`, like `windpath`.

use crate::buttons;
use crate::firepath::Sample;

/// End of the arc, seconds.
pub const T_SWEEP_END: f64 = 0.48;
/// The plunge runs from here ...
pub const T_PLUNGE_START: f64 = 0.49;
/// ... to here, where it stops dead.
pub const T_STROKE_END: f64 = 0.592;
/// The Crown Splash: the daemon's velocity filter sees the stop about 8 ms
/// after it happened.
pub const T_SPLASH: f64 = 0.60;
/// The stance chord is released and the pointer rests from here on.
pub const T_RELEASE: f64 = 0.62;
pub const T_PATH_END: f64 = 0.80;

/// The neighbouring window whose top border is struck, as fractions of the
/// output: x, y, width, height. The harness opens a window there (or hands
/// this rect to the offscreen renderer).
pub const NEIGHBOUR: [f32; 4] = [0.50, 0.56, 0.32, 0.36];
/// Where along the window's width the plunge comes down.
pub const STRIKE_X: f32 = 0.28;
/// The plunge stops this far above the border (px at 2160p): the pointer
/// never enters the window; the daemon snaps the splash onto the border.
pub const STOP_ABOVE_PX: f64 = 8.0;
pub const PLUNGE_PX: f64 = 380.0;
pub const ARC_PX: f64 = 620.0;

#[derive(Clone, Copy, Debug)]
pub struct WaterPath {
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

impl WaterPath {
    pub fn new(w: f32, h: f32, seed: u32) -> WaterPath {
        WaterPath { w, h, seed, rate_hz: 1000.0 }
    }

    /// Lengths are authored for 2160p.
    fn k(&self) -> f64 {
        self.h as f64 / 2160.0
    }

    /// Where the plunge stops: just above the window's top border.
    pub fn strike(&self) -> (f32, f32) {
        let x = (NEIGHBOUR[0] + NEIGHBOUR[2] * STRIKE_X) * self.w;
        let y = (NEIGHBOUR[1] * self.h) as f64 - STOP_ABOVE_PX * self.k();
        (x, y as f32)
    }

    /// The point on the border under the strike: where the splash belongs.
    pub fn splash_origin(&self) -> (f32, f32) {
        (self.strike().0, (NEIGHBOUR[1] * self.h).round())
    }

    /// Position at time `t` (seconds), in hero px.
    pub fn at(&self, t: f64) -> (f32, f32) {
        let k = self.k();
        let (sx, sy) = self.strike();
        let (sx, sy) = (sx as f64, sy as f64);
        let top = sy - PLUNGE_PX * k;
        if t <= T_SWEEP_END {
            // Arc: 620 px to the right, bulging up by about 90 px. Its
            // speed stays below 1500 px/s (at 2160p), well under the plunge
            // threshold. The seed nudges the bulge a little.
            let u = t.max(0.0) / T_SWEEP_END;
            let amp = (84.0 + 12.0 * unit(self.seed, 1) as f64) * k;
            return ((sx + ARC_PX * k * (u - 1.0)) as f32, (top - amp * (std::f64::consts::PI * u).sin()) as f32);
        }
        // Plunge: 380 px in 102 ms at constant speed (3700 px/s at 2160p), stopping dead.
        let u = ((t - T_PLUNGE_START) / (T_STROKE_END - T_PLUNGE_START)).clamp(0.0, 1.0);
        (sx as f32, (top + PLUNGE_PX * k * u) as f32)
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
    fn arc_is_slow_and_the_plunge_fast_and_straight_down() {
        for (w, h) in [(3840.0f32, 2160.0f32), (1920.0, 1080.0)] {
            let p = WaterPath::new(w, h, 4501);
            let s = p.samples();
            assert_eq!(s.len(), 801);
            let k = 2160.0 / h;
            let speed = |i: usize| ((s[i].x - s[i - 1].x).hypot(s[i].y - s[i - 1].y)) * 1000.0 * k;
            let arc_max = (1..480).map(speed).fold(0.0f32, f32::max);
            assert!(arc_max < 1500.0, "arc peaks at {arc_max} px/s");
            let plunge_min = (492..592).map(speed).fold(f32::MAX, f32::min);
            assert!(plunge_min > 3300.0, "plunge dips to {plunge_min} px/s");
            assert!((601..800).all(|i| speed(i) == 0.0));
            assert!((491..=600).all(|i| s[i].x == s[490].x && s[i].y >= s[i - 1].y));
            // The arc crosses the middle of the output (the backdrop's split).
            assert!(s[0].x < w * 0.5 && s[480].x > w * 0.5);
        }
    }

    #[test]
    fn the_plunge_stops_just_above_the_window_border() {
        let p = WaterPath::new(3840.0, 2160.0, 4501);
        let [x, y, w, h] = p.neighbour_px();
        for s in p.samples() {
            let inside = s.x >= x as f32 && s.x < (x + w) as f32 && s.y >= y as f32 && s.y < (y + h) as f32;
            assert!(!inside, "inside the window at t = {}", s.t);
        }
        let end = p.at(T_SPLASH);
        assert!(end.0 > x as f32 + 100.0 && end.0 < (x + w) as f32 - 100.0);
        assert!((y as f32 - end.1 - 8.0).abs() < 0.5);
        assert_eq!(p.splash_origin(), (end.0, y as f32));
    }
}
