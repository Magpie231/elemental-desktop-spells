//! Deterministic synthetic vertical-8 pointer paths, for the replay harness
//! and for the recognizer's own tests.

use std::f32::consts::PI;

/// The four stroke directions of SPEC section 2.1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Variant {
    /// Start top-centre, upper loop counter-clockwise first.
    TopCcw = 1,
    /// Start top-centre, upper loop clockwise first.
    TopCw = 2,
    /// Start at the central crossing, upper loop first.
    Centre = 3,
    /// Start bottom-centre, lower loop first.
    Bottom = 4,
}

impl Variant {
    pub fn from_index(i: u32) -> Variant {
        match i {
            2 => Variant::TopCw,
            3 => Variant::Centre,
            4 => Variant::Bottom,
            _ => Variant::TopCcw,
        }
    }

    /// (start angle, angle direction, x chirality) on the curve below.
    fn params(self) -> (f32, f32, f32) {
        match self {
            Variant::TopCcw => (0.0, 1.0, -1.0),
            Variant::TopCw => (0.0, 1.0, 1.0),
            Variant::Centre => (PI / 2.0, -1.0, 1.0),
            Variant::Bottom => (PI, 1.0, 1.0),
        }
    }
}

/// Point on a vertical figure 8 (lemniscate of Gerono) centred on the origin,
/// `u` in 0..1 along the stroke. Screen convention: +y is down.
pub fn eight(variant: Variant, u: f32, width: f32, height: f32) -> (f32, f32) {
    let (th0, dir, chir) = variant.params();
    let th = th0 + dir * 2.0 * PI * u;
    (chir * 0.5 * width * (2.0 * th).sin(), -0.5 * height * th.cos())
}

struct XorShift(u32);
impl XorShift {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[derive(Clone, Debug)]
pub struct Figure8 {
    pub cx: f32,
    pub cy: f32,
    pub height: f32,
    /// height / width
    pub aspect: f32,
    pub duration: f32,
    pub variant: Variant,
    pub seed: u32,
    pub rate_hz: f32,
    /// Hand wobble as a fraction of the height (0 draws the exact curve).
    pub wobble: f32,
    /// Scale of the upper loop relative to the lower one.
    pub upper_scale: f32,
    /// Tilt of the whole figure in radians.
    pub tilt: f32,
}

impl Figure8 {
    pub fn new(cx: f32, cy: f32, seed: u32) -> Figure8 {
        Figure8 {
            cx,
            cy,
            height: 560.0,
            aspect: 2.0,
            duration: 0.90,
            variant: Variant::TopCcw,
            seed,
            rate_hz: 1000.0,
            wobble: 0.010,
            upper_scale: 0.94,
            tilt: 0.0,
        }
    }

    /// Samples `(t_seconds, x, y)` at `rate_hz`, the same for a given seed.
    pub fn samples(&self) -> Vec<(f64, f32, f32)> {
        let mut rng = XorShift(self.seed.wrapping_mul(2654435761).max(1));
        let ph: Vec<f32> = (0..4).map(|_| rng.next() * 2.0 * PI).collect();
        let n = (self.duration * self.rate_hz).round().max(2.0) as usize;
        let width = self.height / self.aspect;
        let (sn, cs) = self.tilt.sin_cos();
        (0..=n)
            .map(|i| {
                let s = i as f32 / n as f32;
                // Hand-like speed profile: ease in and out, never fully still.
                let u = 0.25 * s + 0.75 * (3.0 * s * s - 2.0 * s * s * s);
                let (mut x, mut y) = eight(self.variant, u, width, self.height);
                if y < 0.0 {
                    x *= self.upper_scale;
                    y *= self.upper_scale;
                }
                let a = self.wobble * self.height;
                // The envelope keeps the endpoints on the curve so the stroke still closes.
                let env = (PI * s).sin();
                x += a * env * ((2.0 * PI * 1.3 * u + ph[0]).sin() + 0.5 * (2.0 * PI * 3.1 * u + ph[1]).sin());
                y += a * env * ((2.0 * PI * 1.7 * u + ph[2]).sin() + 0.5 * (2.0 * PI * 2.9 * u + ph[3]).sin());
                let (rx, ry) = (x * cs - y * sn, x * sn + y * cs);
                (i as f64 / self.rate_hz as f64, self.cx + rx, self.cy + ry)
            })
            .collect()
    }
}
