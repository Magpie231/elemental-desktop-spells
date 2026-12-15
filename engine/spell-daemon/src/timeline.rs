//! The choreographed phase schedule of a cast (SPEC section 3).
//!
//! Times are offsets from `CastOnset` in seconds. `Impact` is the moment the
//! summoned window locks into place: it is sent early if KWin reports
//! `SummonCompleted` before its nominal time.

use spell_ipc::phase;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub at: f64,
    pub phase: u8,
    pub duration: f32,
}

pub const KONSOLE_SUMMON: &[Step] = &[
    Step {
        at: 0.00,
        phase: phase::CAST_ONSET,
        duration: 0.20,
    },
    Step {
        at: 0.20,
        phase: phase::PORTAL_TEAR,
        duration: 0.30,
    },
    Step {
        at: 0.50,
        phase: phase::SUSTAIN,
        duration: 0.50,
    },
    Step {
        at: 0.95,
        phase: phase::IMPACT,
        duration: 0.10,
    },
    Step {
        at: 1.00,
        phase: phase::DECAY,
        duration: 1.00,
    },
];

/// End of the spell: the overlay and audio are expected to be idle by now.
pub const KONSOLE_SUMMON_END: f64 = 2.00;
pub const SUMMON_DURATION: f64 = 0.80;
pub const SUMMON_TTL: f64 = 3.0;
pub const SUMMON_EFFECT: &str = "arcane_rift_v1";

/// A running cast: hands out each step once its time has come.
#[derive(Debug)]
pub struct Running {
    pub t0_ns: u64,
    next: usize,
    impact_sent: bool,
}

impl Running {
    pub fn new(t0_ns: u64) -> Running {
        Running {
            t0_ns,
            next: 0,
            impact_sent: false,
        }
    }

    fn due_ns(&self, s: &Step) -> u64 {
        self.t0_ns + (s.at * 1e9) as u64
    }

    /// Steps whose time has come, in order.
    pub fn poll(&mut self, now_ns: u64) -> Vec<Step> {
        let mut out = Vec::new();
        while let Some(s) = KONSOLE_SUMMON.get(self.next) {
            if self.due_ns(s) > now_ns {
                break;
            }
            self.next += 1;
            if s.phase == phase::IMPACT {
                if self.impact_sent {
                    continue;
                }
                self.impact_sent = true;
            }
            out.push(*s);
        }
        out
    }

    /// KWin finished materialising the window: bring `Impact` forward.
    pub fn impact_now(&mut self) -> Option<Step> {
        if self.impact_sent {
            return None;
        }
        self.impact_sent = true;
        KONSOLE_SUMMON.iter().find(|s| s.phase == phase::IMPACT).copied()
    }

    pub fn next_deadline_ns(&self) -> Option<u64> {
        KONSOLE_SUMMON
            .get(self.next)
            .map(|s| self.due_ns(s))
            .or_else(|| (!self.finished_at(0)).then(|| self.end_ns()))
    }

    pub fn end_ns(&self) -> u64 {
        self.t0_ns + (KONSOLE_SUMMON_END * 1e9) as u64
    }

    pub fn finished_at(&self, now_ns: u64) -> bool {
        self.next >= KONSOLE_SUMMON.len() && now_ns >= self.end_ns()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_come_out_once_and_in_order() {
        let mut r = Running::new(1_000_000_000);
        let ph = |v: Vec<Step>| v.iter().map(|s| s.phase).collect::<Vec<_>>();
        assert_eq!(ph(r.poll(1_000_000_000)), vec![phase::CAST_ONSET]);
        assert!(r.poll(1_100_000_000).is_empty());
        assert_eq!(r.next_deadline_ns(), Some(1_200_000_000));
        assert_eq!(ph(r.poll(1_600_000_000)), vec![phase::PORTAL_TEAR, phase::SUSTAIN]);
        assert_eq!(ph(r.poll(2_100_000_000)), vec![phase::IMPACT, phase::DECAY]);
        assert!(!r.finished_at(2_100_000_000));
        assert!(r.finished_at(3_000_000_000));
    }

    #[test]
    fn early_summon_completion_moves_impact_forward_without_repeating_it() {
        let mut r = Running::new(0);
        r.poll(600_000_000);
        assert_eq!(r.impact_now().map(|s| s.phase), Some(phase::IMPACT));
        assert_eq!(r.impact_now(), None);
        let rest: Vec<u8> = r.poll(2_000_000_000).iter().map(|s| s.phase).collect();
        assert_eq!(rest, vec![phase::DECAY]);
    }
}
