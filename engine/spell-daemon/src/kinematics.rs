//! Velocity, acceleration, jerk and curl from timestamped pointer displacements.
//!
//! Every filter is a one-pole low-pass whose coefficient is derived from the
//! measured `dt`, so the result does not depend on the device report rate.

const TAU_V: f64 = 0.006;
const TAU_A: f64 = 0.010;
const TAU_J: f64 = 0.014;
/// A gap this long means the pointer rested; derivatives restart from zero.
const GAP_RESET_S: f64 = 0.050;
const CURL_MIN_SPEED: f64 = 30.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Derived {
    pub vx: f32,
    pub vy: f32,
    pub ax: f32,
    pub ay: f32,
    pub jerk: f32,
    pub curl: f32,
}

impl Derived {
    pub fn speed(&self) -> f32 {
        (self.vx * self.vx + self.vy * self.vy).sqrt()
    }
}

#[derive(Default)]
pub struct Kinematics {
    last_ns: Option<u64>,
    vx: f64,
    vy: f64,
    ax: f64,
    ay: f64,
    jerk: f64,
}

fn alpha(dt: f64, tau: f64) -> f64 {
    1.0 - (-dt / tau).exp()
}

impl Kinematics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed the displacement (`dx`, `dy` in px) accumulated since the previous call.
    pub fn update(&mut self, t_ns: u64, dx: f64, dy: f64) -> Derived {
        let dt = match self.last_ns {
            Some(l) if t_ns > l => (t_ns - l) as f64 * 1e-9,
            Some(_) => 0.0,
            None => f64::INFINITY,
        };
        self.last_ns = Some(t_ns);
        if dt > GAP_RESET_S {
            // First sample after rest: no time base for a velocity yet.
            self.rest();
            return self.get();
        }
        if dt <= 0.0 {
            return self.get();
        }
        let (pvx, pvy, pax, pay) = (self.vx, self.vy, self.ax, self.ay);
        let av = alpha(dt, TAU_V);
        self.vx += av * (dx / dt - self.vx);
        self.vy += av * (dy / dt - self.vy);
        let aa = alpha(dt, TAU_A);
        self.ax += aa * ((self.vx - pvx) / dt - self.ax);
        self.ay += aa * ((self.vy - pvy) / dt - self.ay);
        let jr = ((self.ax - pax).powi(2) + (self.ay - pay).powi(2)).sqrt() / dt;
        self.jerk += alpha(dt, TAU_J) * (jr - self.jerk);
        self.get()
    }

    /// The pointer stopped: zero the state (the caller emits one final sample).
    pub fn rest(&mut self) {
        self.vx = 0.0;
        self.vy = 0.0;
        self.ax = 0.0;
        self.ay = 0.0;
        self.jerk = 0.0;
    }

    pub fn get(&self) -> Derived {
        let s2 = self.vx * self.vx + self.vy * self.vy;
        let curl = if s2 > CURL_MIN_SPEED * CURL_MIN_SPEED {
            (self.vx * self.ay - self.vy * self.ax) / s2
        } else {
            0.0
        };
        Derived {
            vx: self.vx as f32,
            vy: self.vy as f32,
            ax: self.ax as f32,
            ay: self.ay as f32,
            jerk: self.jerk as f32,
            curl: curl as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uniform circular motion: |v| = R*w, |a| = R*w^2, curl = w.
    fn circle(rate_hz: f64) -> Derived {
        let (r, w) = (300.0, 9.0);
        let mut k = Kinematics::new();
        let mut d = Derived::default();
        let n = (rate_hz * 1.0) as u64;
        let (mut px, mut py) = (r, 0.0);
        for i in 1..=n {
            let t = i as f64 / rate_hz;
            let (x, y) = (r * (w * t).cos(), r * (w * t).sin());
            d = k.update((t * 1e9) as u64, x - px, y - py);
            px = x;
            py = y;
        }
        d
    }

    #[test]
    fn circular_motion_is_recovered_at_any_report_rate() {
        for rate in [500.0, 1000.0, 4000.0] {
            let d = circle(rate);
            let speed = d.speed();
            let acc = (d.ax * d.ax + d.ay * d.ay).sqrt();
            assert!((speed - 2700.0).abs() < 2700.0 * 0.03, "speed {speed} at {rate} Hz");
            assert!((acc - 24300.0).abs() < 24300.0 * 0.06, "accel {acc} at {rate} Hz");
            assert!((d.curl - 9.0).abs() < 0.5, "curl {} at {rate} Hz", d.curl);
        }
    }

    #[test]
    fn curl_sign_follows_turn_direction() {
        let mut k = Kinematics::new();
        let mut d = Derived::default();
        let (mut px, mut py) = (300.0f64, 0.0f64);
        for i in 1..=500u64 {
            let t = i as f64 / 1000.0;
            let (x, y) = (300.0 * (-9.0 * t).cos(), 300.0 * (-9.0 * t).sin());
            d = k.update(i * 1_000_000, x - px, y - py);
            px = x;
            py = y;
        }
        assert!(d.curl < -8.0);
    }

    #[test]
    fn a_pause_resets_instead_of_spiking() {
        let mut k = Kinematics::new();
        for i in 1..=100u64 {
            k.update(i * 1_000_000, 2.0, 0.0);
        }
        assert!(k.get().speed() > 1900.0);
        let d = k.update(100_000_000 + 400_000_000, 2.0, 0.0);
        assert_eq!(d.speed(), 0.0);
        assert_eq!(d.jerk, 0.0);
    }

    #[test]
    fn a_flick_reversal_produces_a_jerk_spike() {
        let mut k = Kinematics::new();
        let mut steady = 0.0f32;
        for i in 1..=200u64 {
            steady = k.update(i * 1_000_000, 2.0, 0.0).jerk;
        }
        let mut peak = 0.0f32;
        for i in 201..=230u64 {
            peak = peak.max(k.update(i * 1_000_000, -2.0, 0.0).jerk);
        }
        assert!(steady < 1.0e5, "steady jerk {steady}");
        assert!(peak > 5.0e6 && peak > 50.0 * steady, "reversal jerk {peak}");
    }
}
