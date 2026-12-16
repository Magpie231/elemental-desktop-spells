//! 01_fire activation (SPEC 01 section 2): when the flame trail is being
//! channelled, when a whip sets off the Ignition Burst, and when the fire
//! goes out. Pure: fed pointer kinematics and a clock, returns what happened.

/// The trail ignites when the cursor has moved at least this fast ...
pub const SPEED_ON: f32 = 650.0;
/// ... for at least this long over bare desktop.
pub const ON_HOLD_S: f64 = 0.080;
/// Below this speed the cursor counts as dwelling.
pub const DWELL_SPEED: f32 = 60.0;
/// The fire goes out after this long without motion (or without samples).
pub const IDLE_DWELL_S: f64 = 0.250;
/// Jerk of a whip or flick that detonates the burst, px/s^3. A steady fast
/// stroke stays below 1e6; reversing a 2000 px/s stroke within a few
/// milliseconds exceeds 1e7.
pub const JERK_BURST: f32 = 1.2e7;
/// The flourish that lights the trail must not also detonate it.
pub const BURST_ARM_S: f64 = 0.150;
pub const BURST_COOLDOWN_S: f64 = 0.90;
/// Ignition Burst timeline, seconds after the burst.
pub const BURST_DECAY_S: f64 = 0.70;
pub const BURST_END_S: f64 = 1.30;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// The trail lights: start channelling.
    Ignite,
    /// A whip while channelling: Ignition Burst at the current position.
    Burst,
    /// Idle dwell elapsed: the trail goes out.
    Extinguish,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub t: f64,
    pub speed: f32,
    pub jerk: f32,
    /// Over bare desktop on the hero output with no other button held.
    pub eligible: bool,
    /// The fire stance chord (BTN_EXTRA) is held.
    pub chord: bool,
}

#[derive(Debug, Default)]
pub struct Channel {
    fast_since: Option<f64>,
    on_since: Option<f64>,
    last_active: f64,
    last_burst: Option<f64>,
}

impl Channel {
    pub fn channeling(&self) -> bool {
        self.on_since.is_some()
    }

    /// Forget everything (inhibitor, another spell took over, replay start).
    /// The burst cooldown is kept.
    pub fn reset(&mut self) {
        self.fast_since = None;
        self.on_since = None;
    }

    pub fn push(&mut self, s: Sample) -> Option<Action> {
        let driven = s.chord || (s.eligible && s.speed >= SPEED_ON);
        match self.on_since {
            None => {
                if !driven {
                    self.fast_since = None;
                    return None;
                }
                let since = *self.fast_since.get_or_insert(s.t);
                if s.chord || s.t - since >= ON_HOLD_S {
                    self.on_since = Some(s.t);
                    self.last_active = s.t;
                    self.fast_since = None;
                    return Some(Action::Ignite);
                }
                None
            }
            Some(on) => {
                // Burning: any motion over bare desktop keeps it alive, down
                // to smouldering; the chord keeps it alive at rest.
                if s.chord || (s.eligible && s.speed >= DWELL_SPEED) {
                    self.last_active = s.t;
                } else if s.t - self.last_active >= IDLE_DWELL_S {
                    self.on_since = None;
                    return Some(Action::Extinguish);
                }
                let armed = s.t - on >= BURST_ARM_S && self.last_burst.is_none_or(|b| s.t - b >= BURST_COOLDOWN_S);
                if armed && s.jerk >= JERK_BURST {
                    self.last_burst = Some(s.t);
                    return Some(Action::Burst);
                }
                None
            }
        }
    }

    /// Time passing with no samples (the pointer is at rest).
    pub fn tick(&mut self, t: f64) -> Option<Action> {
        if self.on_since.is_some() && t - self.last_active >= IDLE_DWELL_S {
            self.on_since = None;
            return Some(Action::Extinguish);
        }
        None
    }

    /// When `tick` next has something to say.
    pub fn deadline(&self) -> Option<f64> {
        self.on_since.map(|_| self.last_active + IDLE_DWELL_S)
    }

    pub fn in_cooldown(&self, t: f64) -> bool {
        self.last_burst.is_some_and(|b| t - b < BURST_COOLDOWN_S)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinematics::Kinematics;
    use spell_ipc::firepath::{self, FirePath};

    fn s(t: f64, speed: f32, jerk: f32) -> Sample {
        Sample { t, speed, jerk, eligible: true, chord: false }
    }

    #[test]
    fn ignites_after_80_ms_of_fast_motion_over_bare_desktop() {
        let mut c = Channel::default();
        for i in 0..79 {
            assert_eq!(c.push(s(i as f64 * 0.001, 900.0, 0.0)), None, "at {i} ms");
        }
        assert_eq!(c.push(s(0.080, 900.0, 0.0)), Some(Action::Ignite));
        assert!(c.channeling());
        // A slow or interrupted stroke does not.
        let mut c = Channel::default();
        for i in 0..400 {
            let speed = if i % 60 == 59 { 300.0 } else { 900.0 };
            assert_eq!(c.push(s(i as f64 * 0.001, speed, 0.0)), None);
        }
        // Nor does fast motion over a window.
        let mut c = Channel::default();
        for i in 0..400 {
            assert_eq!(c.push(Sample { eligible: false, ..s(i as f64 * 0.001, 2000.0, 0.0) }), None);
        }
    }

    #[test]
    fn the_chord_ignites_at_once_and_holds_the_fire_at_rest() {
        let mut c = Channel::default();
        assert_eq!(c.push(Sample { t: 1.0, chord: true, ..Default::default() }), Some(Action::Ignite));
        for i in 1..1000 {
            assert_eq!(c.push(Sample { t: 1.0 + i as f64 * 0.001, chord: true, ..Default::default() }), None);
        }
        // Released and at rest: out after the dwell.
        assert_eq!(c.push(Sample { t: 2.1, ..Default::default() }), None);
        assert_eq!(c.tick(2.2), None);
        assert_eq!(c.tick(2.25), Some(Action::Extinguish));
        assert!(!c.channeling());
    }

    #[test]
    fn smoulders_while_moving_slowly_and_goes_out_after_250_ms_of_dwell() {
        let mut c = Channel::default();
        for i in 0..=80 {
            c.push(s(i as f64 * 0.001, 900.0, 0.0));
        }
        assert!(c.channeling());
        // Decelerated to a crawl: still burning.
        for i in 81..600 {
            assert_eq!(c.push(s(i as f64 * 0.001, 100.0, 0.0)), None);
        }
        // Stopped.
        let mut out = None;
        for i in 600..900 {
            if let Some(a) = c.push(s(i as f64 * 0.001, 0.0, 0.0)) {
                out = Some((i, a));
                break;
            }
        }
        assert_eq!(out, Some((849, Action::Extinguish)));
        assert_eq!(c.deadline(), None);
    }

    #[test]
    fn a_whip_bursts_once_per_cooldown_and_not_while_the_trail_is_being_lit() {
        let mut c = Channel::default();
        let mut bursts = Vec::new();
        for i in 0..2500 {
            let t = i as f64 * 0.001;
            // A jerk spike every 100 ms, the first one right at ignition.
            let jerk = if i >= 80 && (i - 80) % 100 < 5 { 3.0e7 } else { 1.0e5 };
            if c.push(s(t, 1500.0, jerk)) == Some(Action::Burst) {
                bursts.push(i);
            }
        }
        // The first spike (at ignition) is ignored; then one burst per 0.9 s cooldown.
        assert_eq!(bursts.len(), 3, "{bursts:?}");
        assert_eq!(bursts[0], 280);
        assert!(bursts.windows(2).all(|w| (900..=902).contains(&(w[1] - w[0]))), "{bursts:?}");
        // Not channelling: no burst however hard the flick.
        let mut c = Channel::default();
        assert_eq!(c.push(Sample { eligible: false, ..s(0.0, 3000.0, 9.0e7) }), None);
    }

    /// The replay gesture through the real kinematics: lit by the chord on
    /// the first sample, one burst at the whip apex, out 250 ms after release.
    #[test]
    fn the_replay_gesture_bursts_at_the_whip_apex() {
        for (w, h) in [(3840.0, 2160.0), (1920.0, 1080.0)] {
            let path = FirePath::new(w, h, 4301);
            let (mut kin, mut c) = (Kinematics::new(), Channel::default());
            let (mut last, mut log, mut peak_before) = (None, Vec::new(), 0.0f32);
            for p in path.samples() {
                let (lx, ly) = last.replace((p.x, p.y)).unwrap_or((p.x, p.y));
                let d = kin.update((1.0e9 + p.t * 1e9) as u64, (p.x - lx) as f64, (p.y - ly) as f64);
                if p.t > 0.2 && p.t < firepath::T_SWEEP_END {
                    peak_before = peak_before.max(d.jerk);
                }
                if let Some(a) = c.push(Sample { t: p.t, speed: d.speed(), jerk: d.jerk, eligible: true, chord: p.buttons != 0 }) {
                    log.push((a, p.t));
                }
            }
            assert!(c.channeling() && c.tick(firepath::T_RELEASE + 0.2).is_none());
            let end = c.tick(firepath::T_PATH_END + IDLE_DWELL_S);
            assert_eq!(log.len(), 2, "{w}x{h}: {log:?}");
            assert_eq!(log[0], (Action::Ignite, 0.0));
            assert_eq!(log[1].0, Action::Burst);
            assert!((log[1].1 - firepath::T_BURST).abs() <= 0.006, "{w}x{h}: burst at {} s", log[1].1);
            assert!(peak_before < JERK_BURST * 0.25, "{w}x{h}: sweep jerk {peak_before}");
            assert_eq!(end, Some(Action::Extinguish));
        }
    }
}
