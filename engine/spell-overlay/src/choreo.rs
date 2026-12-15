//! What is on screen as a function of time since the cast onset
//! (SPEC section 3). Pure: no GPU, no clock. Every curve is a function of
//! absolute spell time, so the result is the same at any frame rate.

use crate::render::{Impulse, Light, RiftDraw, SigilDraw};

pub const T_IGNITE_END: f32 = 0.20;
pub const T_RIFT_START: f32 = 0.20;
pub const T_SPARKS_END: f32 = 0.50;
/// The sigil starts eroding a little before Decay, so the burn-out is under
/// way (not about to start) at t = 1.0 s.
pub const T_SIGIL_OUT: f32 = 0.90;
pub const T_DECAY: f32 = 1.00;
pub const T_COLLAPSE_END: f32 = 1.20;
pub const T_END: f32 = 2.00;

/// SPEC palette: inner rift plasma core, scene-referred linear Rec.709.
const CORE: [f32; 3] = [1.8, 7.5, 14.0];

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ramp(t: f32, t0: f32, t1: f32) -> f32 {
    ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Cast {
    pub origin: [f32; 2],
    pub bbox_h: f32,
    pub intensity: f32,
    pub rotation: f32,
    pub seed: u32,
}

impl Cast {
    /// Sigil height: the gesture height, 420..760 px.
    pub fn sigil_h(&self) -> f32 {
        self.bbox_h.clamp(420.0, 760.0)
    }

    /// Shards for the whole cast: 180..320 with kinematic energy.
    pub fn shard_total(&self) -> u32 {
        (180.0 + 140.0 * (self.intensity * 0.5).clamp(0.0, 1.0)).round() as u32
    }

    /// Shards that should exist by time `t`.
    pub fn shards_by(&self, t: f32) -> u32 {
        (self.shard_total() as f32 * ramp(t, T_RIFT_START, T_SPARKS_END)).floor() as u32
    }

    pub fn sigil(&self, t: f32) -> Option<SigilDraw> {
        if !(0.0..T_COLLAPSE_END).contains(&t) {
            return None;
        }
        // The erosion mask is 1 at the central crossing and 0 at the outer
        // tips: lowering the threshold burns the rune in from the centre,
        // raising it again erodes the tips first and the centre last.
        let (threshold, burn_gain) = if t < T_IGNITE_END {
            (1.02 - 1.04 * ease(t / T_IGNITE_END), 1.0)
        } else if t < T_SIGIL_OUT {
            (-0.02, 0.0)
        } else {
            (-0.02 + 1.04 * ease((t - T_SIGIL_OUT) / (T_COLLAPSE_END - T_SIGIL_OUT)), 1.0)
        };
        let half = self.sigil_h() * 0.5;
        Some(SigilDraw { centre: self.origin, half: [half, half], rotation: self.rotation, threshold, burn_gain, opacity: 1.0 })
    }

    /// Frames 0..47 play out to the start of Decay, 48..63 are the collapse.
    pub fn rift(&self, t: f32, frame_count: f32) -> Option<RiftDraw> {
        if !(T_RIFT_START..T_COLLAPSE_END).contains(&t) {
            return None;
        }
        let split = (frame_count * 0.75).floor();
        let frame = if t < T_DECAY {
            ramp(t, T_RIFT_START, T_DECAY) * (split - 1.0)
        } else {
            split - 1.0 + ramp(t, T_DECAY, T_COLLAPSE_END) * (frame_count - split)
        };
        let half = self.sigil_h() * 0.95;
        Some(RiftDraw { centre: self.origin, half: [half, half], frame: frame.min(frame_count - 1.0), opacity: ramp(t, T_RIFT_START, T_RIFT_START + 0.04) })
    }

    pub fn light(&self, t: f32) -> Light {
        let k = if t < T_IGNITE_END {
            0.25 * ease(t / T_IGNITE_END)
        } else if t < 0.55 {
            0.25 + 0.75 * ease(ramp(t, T_IGNITE_END, 0.55))
        } else if t < 0.85 {
            1.0
        } else {
            1.0 - ease(ramp(t, 0.85, T_COLLAPSE_END))
        };
        Light { pos: self.origin, height: 130.0, range: self.sigil_h() * 0.8, color: [CORE[0] * k, CORE[1] * k, CORE[2] * k], ambient: 0.05 * k }
    }

    /// Forces and dye the rift puts into the fluid grid at time `t`.
    pub fn impulses(&self, t: f32) -> Vec<Impulse> {
        let h = self.sigil_h();
        let [x, y] = self.origin;
        let e = 0.6 + 0.4 * (self.intensity * 0.5).clamp(0.0, 1.0);
        let mut v = Vec::new();
        if (0.0..0.06).contains(&t) {
            // CastOnset: radial swirl impulse.
            v.push(Impulse { pos_radius: [x, y, 0.5 * h, 9000.0 * e], force_density: [0.0; 4], extra: [2500.0 * e, 0.0, 0.0, 0.0] });
        }
        if (T_RIFT_START..T_DECAY).contains(&t) {
            let heat = if t < T_SPARKS_END { 1.5 } else { 0.4 };
            // Two lobes, one per loop of the 8, turning in opposite senses.
            // Smoke is fed from a point orbiting each lobe centre, so the
            // swirl draws it out into spiral arms instead of a flat disc.
            for (i, (dy, hand)) in [(-0.22f32, 1.0f32), (0.22, -1.0)].into_iter().enumerate() {
                let cy = y + dy * h;
                v.push(Impulse { pos_radius: [x, cy, 0.2 * h, 2600.0 * e * hand], force_density: [0.0; 4], extra: [350.0 * e, 0.0, 0.0, 0.0] });
                let a = hand * t * 19.0 + i as f32 * 2.1 + (self.seed % 628) as f32 * 0.01;
                let (ex, ey) = (x + a.cos() * 0.085 * h, cy + a.sin() * 0.085 * h);
                v.push(Impulse { pos_radius: [ex, ey, 0.055 * h, 0.0], force_density: [0.0, 0.0, 7.0, heat * 2.0], extra: [0.0; 4] });
            }
        }
        v
    }

    /// Half-lives of velocity, density and heat. After Decay begins the
    /// smoke is drained so the grid is still by the end of the spell.
    pub fn half_life(&self, t: f32) -> [f32; 3] {
        if t < T_DECAY {
            [0.9, 0.7, 0.15]
        } else if t < T_COLLAPSE_END {
            [0.4, 0.25, 0.1]
        } else {
            [0.15, 0.11, 0.06]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cast() -> Cast {
        Cast { origin: [1920.0, 1080.0], bbox_h: 560.0, intensity: 1.2, rotation: 0.0, seed: 4201 }
    }

    #[test]
    fn sigil_burns_in_from_the_core_and_erodes_tips_first() {
        let c = cast();
        let t0 = c.sigil(0.0).unwrap();
        assert!(t0.threshold > 1.0, "nothing visible at the onset");
        assert!(c.sigil(0.1).unwrap().threshold < t0.threshold);
        let held = c.sigil(0.6).unwrap();
        assert!(held.threshold < 0.0 && held.burn_gain == 0.0, "fully visible, no burn front while held");
        let at_decay = c.sigil(1.0).unwrap();
        assert!(at_decay.threshold > 0.15 && at_decay.threshold < 0.4 && at_decay.burn_gain == 1.0, "erosion is visibly under way at t = 1.0 s");
        assert!(c.sigil(0.89).unwrap().burn_gain == 0.0);
        let out = c.sigil(1.1).unwrap();
        assert!(out.threshold > 0.3 && out.threshold < 0.8 && out.burn_gain == 1.0);
        assert!(c.sigil(1.2).is_none() && c.sigil(-0.01).is_none());
    }

    #[test]
    fn sigil_height_is_clamped_to_the_spec_range() {
        let mut c = cast();
        c.bbox_h = 200.0;
        assert_eq!(c.sigil_h(), 420.0);
        c.bbox_h = 1500.0;
        assert_eq!(c.sigil_h(), 760.0);
    }

    #[test]
    fn rift_reaches_frame_48_at_decay_and_63_at_collapse() {
        let c = cast();
        assert!(c.rift(0.19, 64.0).is_none());
        assert_eq!(c.rift(0.2, 64.0).unwrap().frame, 0.0);
        assert!((c.rift(0.9999, 64.0).unwrap().frame - 47.0).abs() < 0.05);
        assert!((c.rift(1.1, 64.0).unwrap().frame - 55.0).abs() < 0.05);
        assert!(c.rift(1.1999, 64.0).unwrap().frame <= 63.0);
        assert!(c.rift(1.2, 64.0).is_none());
    }

    #[test]
    fn frame_index_is_continuous_so_playback_is_rate_independent() {
        let c = cast();
        // Sampled at 120 Hz and at 60 Hz, the frame index at a shared time is identical.
        for i in 0..60 {
            let t = 0.2 + i as f32 / 60.0;
            let a = c.rift(t, 64.0).map(|r| r.frame);
            let b = c.rift(0.2 + (i * 2) as f32 / 120.0, 64.0).map(|r| r.frame);
            assert_eq!(a, b);
        }
        let mut prev = 0.0;
        for i in 0..=120 {
            let f = c.rift(0.2 + i as f32 / 120.0 * 0.999, 64.0).unwrap().frame;
            assert!(f >= prev && f - prev < 1.0, "frame jumps from {prev} to {f}");
            prev = f;
        }
    }

    #[test]
    fn shard_count_is_180_to_320_and_all_spawn_during_the_tear() {
        let mut c = cast();
        c.intensity = 0.0;
        assert_eq!(c.shard_total(), 180);
        c.intensity = 2.0;
        assert_eq!(c.shard_total(), 320);
        assert_eq!(c.shards_by(0.19), 0);
        assert!((159..=160).contains(&c.shards_by(0.35)));
        assert_eq!(c.shards_by(0.5), 320);
        assert_eq!(c.shards_by(1.5), 320);
    }

    #[test]
    fn light_peaks_during_sustain_and_is_out_by_the_collapse() {
        let c = cast();
        assert_eq!(c.light(0.0).color, [0.0; 3]);
        assert_eq!(c.light(0.7).color, CORE);
        assert!(c.light(0.3).color[2] < CORE[2]);
        assert_eq!(c.light(1.2).color, [0.0; 3]);
    }

    #[test]
    fn fluid_gets_an_onset_swirl_then_two_counter_rotating_lobes() {
        let c = cast();
        assert_eq!(c.impulses(0.03).len(), 1);
        assert!(c.impulses(0.1).is_empty());
        let lobes = c.impulses(0.4);
        assert_eq!(lobes.len(), 4, "a swirl and a smoke emitter per lobe");
        assert!(lobes[0].pos_radius[3] * lobes[2].pos_radius[3] < 0.0);
        assert!(lobes[0].pos_radius[1] < 1080.0 && lobes[2].pos_radius[1] > 1080.0);
        assert!(lobes[1].force_density[2] > 0.0 && lobes[0].force_density[2] == 0.0);
        assert!(c.impulses(1.0).is_empty());
        assert!(c.half_life(1.5)[1] < c.half_life(0.5)[1]);
    }
}
