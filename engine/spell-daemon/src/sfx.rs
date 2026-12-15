//! Glue between the main loop and the realtime audio engine (`engine/audio`).

use serde_json::Value;
use spell_audio::Engine;

pub const SPELL_DIR: &str = "00_konsole_summon";

pub struct Sfx {
    engine: Engine,
}

impl Sfx {
    pub fn new(assets_dir: &std::path::Path, enabled: bool) -> Sfx {
        Sfx {
            engine: Engine::new(assets_dir, SPELL_DIR, enabled),
        }
    }
    /// Live pointer telemetry, called at the pointer sample rate.
    pub fn pointer(&mut self, speed_px_s: f32, jerk_px_s3: f32, x_norm: f32, eligible: bool) {
        self.engine.pointer(speed_px_s, jerk_px_s3, x_norm, eligible);
    }
    pub fn preview(&mut self) {
        self.engine.preview();
    }
    /// Onset, sub, bed, the 0.18 s accent and the tail are all scheduled
    /// inside the mixer from this one call, in output frames.
    pub fn cast(&mut self, x_norm: f32, seed: u32, intensity: f32) {
        self.engine.cast(x_norm, seed, intensity);
    }
    pub fn cancel(&mut self) {
        self.engine.cancel();
    }
    pub fn set_inhibited(&mut self, inhibited: bool) {
        self.engine.set_inhibited(inhibited);
    }
    pub fn reload(&mut self) {
        self.engine.reload();
    }
    pub fn status(&self) -> Value {
        self.engine.status()
    }
}
