//! Glue between the main loop and the realtime audio engine (`engine/audio`).

use serde_json::Value;
use spell_audio::mixer::Profile;
use spell_audio::Engine;
use spell_ipc::{SPELL_CONFLUENCE, SPELL_DIRS, SPELL_FIRE, SPELL_KONSOLE_SUMMON, SPELL_WATER, SPELL_WIND};

pub struct Sfx {
    engine: Engine,
}

impl Sfx {
    /// Loads the stems of every spell; the engine's spell index is the `spell_id`.
    pub fn new(assets_dir: &std::path::Path, enabled: bool) -> Sfx {
        let spells = [
            (SPELL_DIRS[SPELL_KONSOLE_SUMMON as usize], Profile::RIFT),
            (SPELL_DIRS[SPELL_FIRE as usize], Profile::FIRE),
            (SPELL_DIRS[SPELL_WIND as usize], Profile::WIND),
            (SPELL_DIRS[SPELL_WATER as usize], Profile::WATER),
        ];
        Sfx {
            engine: Engine::new(assets_dir, &spells, enabled),
        }
    }
    /// Live pointer telemetry, called at the pointer sample rate.
    pub fn pointer(&mut self, speed_px_s: f32, jerk_px_s3: f32, x_norm: f32, eligible: bool) {
        self.engine.pointer(speed_px_s, jerk_px_s3, x_norm, eligible);
    }
    pub fn preview(&mut self) {
        self.engine.preview(SPELL_KONSOLE_SUMMON as usize);
    }
    /// Onset, sub, bed, the accent and the tail are all scheduled inside the
    /// spell's mixer from this one call, in output frames.
    pub fn cast(&mut self, spell: u16, x_norm: f32, seed: u32, intensity: f32) {
        if spell == SPELL_CONFLUENCE {
            for id in [SPELL_FIRE, SPELL_WIND, SPELL_WATER] {
                self.engine.cast(id as usize, x_norm, seed, intensity.max(0.95) * 0.5);
            }
        } else {
            self.engine.cast(spell as usize, x_norm, seed, intensity);
        }
    }
    /// The flame trail's roar: on while the fire is being channelled.
    pub fn channel(&mut self, spell: u16, on: bool) {
        self.engine.channel(if spell == SPELL_CONFLUENCE { SPELL_WIND } else { spell } as usize, on);
    }
    pub fn cancel(&mut self, spell: u16) {
        if spell == SPELL_CONFLUENCE {
            for id in [SPELL_FIRE, SPELL_WIND, SPELL_WATER] {
                self.engine.cancel(id as usize);
            }
        } else {
            self.engine.cancel(spell as usize);
        }
    }
    pub fn set_inhibited(&mut self, inhibited: bool) {
        self.engine.set_inhibited(inhibited);
    }
    pub fn reload(&mut self) {
        self.engine.reload();
    }
    pub fn status(&self, spell: u16) -> Value {
        self.engine.status(if spell == SPELL_CONFLUENCE { SPELL_WIND } else { spell } as usize)
    }
}
