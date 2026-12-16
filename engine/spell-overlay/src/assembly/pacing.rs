//! Shed only the optional views between simulation steps. A slow acquire
//! or a blocked submission consumes the same budget as client work.
use super::STEP;

const SLOT: u64 = STEP / 2;
const RECOVERY: u8 = 45;

#[derive(Default)]
pub(super) struct Cadence {
    pressure: u8,
    healthy: u8,
    pub limited: bool,
}

impl Cadence {
    // Called only for auto mode on a 120 Hz Vulkan surface. The measured
    // work excludes time asleep waiting for the next scheduled slot.
    pub fn observe(&mut self, elapsed: u64, lag: Option<u64>, next: &mut u64, midpoint: &mut bool) -> bool {
        if self.limited {
            // A fast submit can still leave a queue of outstanding presents.
            // Use fresh monotonic feedback when the compositor offers it.
            self.healthy = if elapsed < SLOT / 2 && lag.is_none_or(|l| l < 3 * SLOT) {
                self.healthy + 1
            } else {
                0
            };
            if self.healthy < RECOVERY {
                return false;
            }
            // The next full tick is already scheduled. Start inserting
            // views again *after* it to preserve the simulation phase.
            *self = Self::default();
        } else {
            // Three consecutive stalls, or frequent shorter bursts. A lone
            // hitch at startup or during a scene change drains in three slots.
            self.pressure = if elapsed >= SLOT {
                self.pressure + 3
            } else {
                self.pressure.saturating_sub(1)
            };
            if self.pressure < 9 {
                return false;
            }
            self.limited = true;
            if *midpoint {
                *midpoint = false;
                *next += STEP - SLOT;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_stalls_leave_intermediate_views_enabled() {
        let mut cadence = Cadence::default();
        let (mut next, mut mid) = (SLOT, true);
        for elapsed in [STEP * 4, 100_000, SLOT - 1, 80_000].into_iter().cycle().take(1000) {
            assert!(!cadence.observe(elapsed, None, &mut next, &mut mid));
        }
        assert!(!cadence.limited && mid);
        assert_eq!(next, SLOT);
    }

    #[test]
    fn switching_either_side_of_a_tick_keeps_its_deadline() {
        for upcoming_half in [false, true] {
            let mut cadence = Cadence::default();
            let mut mid = upcoming_half;
            let mut next = if mid { SLOT } else { STEP };
            for elapsed in [SLOT, SLOT] {
                assert!(!cadence.observe(elapsed, None, &mut next, &mut mid));
            }
            assert!(cadence.observe(SLOT, None, &mut next, &mut mid));
            assert!(cadence.limited && !mid);
            assert_eq!(next, STEP);
            for _ in 1..RECOVERY {
                assert!(!cadence.observe(50_000, None, &mut next, &mut mid));
            }
            assert!(!cadence.observe(SLOT / 2, None, &mut next, &mut mid));
            for _ in 1..RECOVERY {
                assert!(!cadence.observe(50_000, None, &mut next, &mut mid));
            }
            assert!(!cadence.observe(50_000, Some(4 * SLOT), &mut next, &mut mid));
            for _ in 1..RECOVERY {
                assert!(!cadence.observe(50_000, Some(STEP), &mut next, &mut mid));
            }
            assert!(cadence.observe(50_000, None, &mut next, &mut mid));
            assert!(!cadence.limited && !mid);
            assert_eq!(next, STEP);
        }
    }
}
