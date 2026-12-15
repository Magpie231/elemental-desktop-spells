//! Absolute cursor position at device rate.
//!
//! evdev gives relative counts at 1000 Hz or more but no position; KWin gives
//! the true position, but only at compositor rate and a few ms late. Counts
//! are integrated with an estimated counts-to-pixels gain and pulled towards
//! each KWin anchor. Velocity is taken from the counts alone, so corrections
//! never show up as fake motion.

use std::collections::VecDeque;

/// Typical delay between KWin sampling the cursor and the anchor arriving.
const ANCHOR_LATENCY_NS: u64 = 6_000_000;
/// With no device motion for this long, an anchor is simply the truth.
const SNAP_IDLE_NS: u64 = 30_000_000;
const PULL: f64 = 0.35;

pub struct Fusion {
    pub x: f64,
    pub y: f64,
    pub gain: f64,
    init: bool,
    last_rel_ns: u64,
    hist: VecDeque<(u64, f64, f64)>,
    raw_x: f64,
    raw_y: f64,
    prev_anchor: Option<(f64, f64)>,
    bounds: Option<(f64, f64, f64, f64)>,
}

impl Default for Fusion {
    fn default() -> Self {
        Fusion {
            x: 0.0,
            y: 0.0,
            gain: 1.0,
            init: false,
            last_rel_ns: 0,
            hist: VecDeque::with_capacity(64),
            raw_x: 0.0,
            raw_y: 0.0,
            prev_anchor: None,
            bounds: None,
        }
    }
}

impl Fusion {
    pub fn is_init(&self) -> bool {
        self.init
    }

    /// Desktop bounding box (x0, y0, x1, y1): the cursor cannot leave it.
    pub fn set_bounds(&mut self, b: (f64, f64, f64, f64)) {
        self.bounds = Some(b);
    }

    /// Relative device motion in counts. Returns the displacement applied in px.
    pub fn on_rel(&mut self, t_ns: u64, dx: i32, dy: i32) -> (f64, f64) {
        let (mx, my) = (dx as f64 * self.gain, dy as f64 * self.gain);
        self.raw_x += dx as f64;
        self.raw_y += dy as f64;
        self.x += mx;
        self.y += my;
        if let Some((x0, y0, x1, y1)) = self.bounds {
            self.x = self.x.clamp(x0, x1 - 1.0);
            self.y = self.y.clamp(y0, y1 - 1.0);
        }
        self.last_rel_ns = t_ns;
        if self.hist.len() == 64 {
            self.hist.pop_front();
        }
        self.hist.push_back((t_ns, self.x, self.y));
        (mx, my)
    }

    /// True cursor position from KWin, received at `t_ns`.
    pub fn on_anchor(&mut self, t_ns: u64, ax: f64, ay: f64) {
        let idle = t_ns.saturating_sub(self.last_rel_ns) > SNAP_IDLE_NS;
        if !self.init || idle {
            self.x = ax;
            self.y = ay;
            self.init = true;
            self.hist.clear();
        } else {
            // Compare against where we believed the cursor was when KWin sampled it.
            let then = t_ns.saturating_sub(ANCHOR_LATENCY_NS);
            let (ex, ey) = self
                .hist
                .iter()
                .rev()
                .find(|(t, _, _)| *t <= then)
                .map(|&(_, x, y)| (x, y))
                .unwrap_or((self.x, self.y));
            let (cx, cy) = ((ax - ex) * PULL, (ay - ey) * PULL);
            self.x += cx;
            self.y += cy;
            for h in self.hist.iter_mut() {
                h.1 += cx;
                h.2 += cy;
            }
        }
        // Gain: compare anchor travel with device counts over a stretch long
        // enough (30 counts) for the ratio to mean something.
        match self.prev_anchor {
            None => {
                self.prev_anchor = Some((ax, ay));
                self.raw_x = 0.0;
                self.raw_y = 0.0;
            }
            Some((px, py)) => {
                let raw = (self.raw_x * self.raw_x + self.raw_y * self.raw_y).sqrt();
                if raw > 30.0 || idle {
                    let moved = ((ax - px).powi(2) + (ay - py).powi(2)).sqrt();
                    let at_edge = self
                        .bounds
                        .is_some_and(|(x0, y0, x1, y1)| ax <= x0 || ay <= y0 || ax >= x1 - 1.0 || ay >= y1 - 1.0);
                    let g = moved / raw.max(1e-9);
                    if raw > 30.0 && !at_edge && (0.05..20.0).contains(&g) {
                        self.gain += 0.2 * (g - self.gain);
                    }
                    self.prev_anchor = Some((ax, ay));
                    self.raw_x = 0.0;
                    self.raw_y = 0.0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converges_on_the_true_gain_and_position() {
        // Device moves 1 count/ms; the compositor applies a 1.7x gain.
        let mut f = Fusion::default();
        f.on_anchor(0, 100.0, 100.0);
        let mut true_x = 100.0;
        for ms in 1..=2000u64 {
            let t = ms * 1_000_000;
            f.on_rel(t, 1, 0);
            true_x += 1.7;
            if ms % 8 == 0 {
                // Anchor describes the position 6 ms ago.
                f.on_anchor(t, true_x - 6.0 * 1.7, 100.0);
            }
        }
        assert!((f.gain - 1.7).abs() < 0.02, "gain {}", f.gain);
        assert!((f.x - true_x).abs() < 3.0, "x {} vs {}", f.x, true_x);
    }

    #[test]
    fn idle_anchor_snaps() {
        let mut f = Fusion::default();
        f.on_anchor(0, 10.0, 10.0);
        f.on_rel(1_000_000, 5, 5);
        f.on_anchor(500_000_000, 900.0, 400.0);
        assert_eq!((f.x, f.y), (900.0, 400.0));
    }
}
