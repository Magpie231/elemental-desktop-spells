//! Realtime audio for Elemental Desktop Spells.
//!
//! `manifest` loads the mastered stems, `mixer` is the DSP graph, `stream`
//! owns the output stream (ALSA, which PipeWire serves through pipewire-alsa)
//! and corks it whenever nothing can sound.

pub mod manifest;
pub mod mixer;
pub mod stream;

pub use stream::Engine;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::manifest;

    fn write_wav(path: &Path, ch: u16, secs: f32, rate: u32) {
        let spec = hound::WavSpec {
            channels: ch,
            sample_rate: rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..(secs * rate as f32) as u32 {
            let v = ((i as f32 * 0.05).sin() * 4_000_000.0) as i32;
            for _ in 0..ch {
                w.write_sample(v).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    /// The manifest text is the example frozen in PRODUCTION_BIBLE section 4.5.
    const MANIFEST: &str = r#"{
      "schema_version": 1, "spell_id": "00_konsole_summon", "tier": "preview", "seed": 4201,
      "sample_rate_hz": 48000, "bit_depth": 24, "loudness_standard": "EBU_R128", "target_lufs": -14.0, "true_peak_dbtp": -1.0,
      "rtpc_defaults": { "velocity_px_s_min": 150.0, "velocity_px_s_max": 3200.0, "pitch_shift_semitones_range": [-2.0, 3.0],
        "lpf_cutoff_hz_range": [400.0, 18000.0], "pan_range": [-0.75, 0.75], "haas_delay_max_ms": 12.0,
        "round_robin_micro_pitch_pct": 5.0, "round_robin_env_jitter_ms": 8.0, "inhibitor_fade_out_ms": 50.0 },
      "stems": {
        "onset": [
          { "file": "onset_01.wav", "channels": 1, "duration_sec": 0.45, "integrated_lufs": -14.0, "true_peak_dbtp": -1.1, "attack_ms": 2.4, "sha256": "x" },
          { "file": "onset_02.wav", "channels": 1, "duration_sec": 0.44, "integrated_lufs": -13.9, "true_peak_dbtp": -1.1, "attack_ms": 2.1, "sha256": "x" },
          { "file": "onset_03.wav", "channels": 1, "duration_sec": 0.46, "integrated_lufs": -14.1, "true_peak_dbtp": -1.0, "attack_ms": 2.6, "sha256": "x" } ],
        "sub_weight": { "file": "sub_weight.wav", "channels": 1, "duration_sec": 0.85, "phase_correlation": 1.0, "sha256": "x" },
        "loop_bed": { "file": "loop_bed.wav", "channels": 2, "duration_sec": 2.40, "seamless_loop": true, "loop_start_sample": 0, "loop_end_sample": 115200, "xfade_ms": 250.0, "sha256": "x" },
        "accent_whoosh": { "file": "accent_whoosh.wav", "channels": 1, "duration_sec": 0.35, "sha256": "x" },
        "tail_decay": { "file": "tail_decay.wav", "channels": 2, "duration_sec": 1.60, "sha256": "x" } } }"#;

    fn fixture(name: &str, bed_rate: u32) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("spell-audio-test-{}-{name}", std::process::id()));
        let dir = root.join("00_konsole_summon/audio");
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["onset_01.wav", "onset_02.wav", "onset_03.wav"] {
            write_wav(&dir.join(f), 1, 0.45, 48000);
        }
        write_wav(&dir.join("sub_weight.wav"), 1, 0.85, 48000);
        write_wav(&dir.join("loop_bed.wav"), 2, 2.4, bed_rate);
        write_wav(&dir.join("accent_whoosh.wav"), 1, 0.35, 48000);
        write_wav(&dir.join("tail_decay.wav"), 2, 1.6, 48000);
        std::fs::write(dir.join("audio_manifest.json"), MANIFEST).unwrap();
        std::fs::write(
            root.join("00_konsole_summon/manifest.json"),
            r#"{"schema_version":1,"audio_manifest":"audio/audio_manifest.json"}"#,
        )
        .unwrap();
        root
    }

    #[test]
    fn loads_the_frozen_manifest_schema_and_24_bit_stems() {
        let root = fixture("ok", 48000);
        let b = manifest::load(&manifest::manifest_path(&root, "00_konsole_summon")).unwrap();
        assert_eq!(b.tier, "preview");
        assert_eq!(b.onset.len(), 3, "onset_04 is optional");
        assert_eq!((b.bed.ch, b.bed_loop), (2, (0, 115200)));
        assert_eq!((b.sub.ch, b.sub.frames), (1, 40800));
        assert_eq!(b.rtpc.haas_delay_max_ms, 12.0);
        let peak = b.sub.data.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!((peak - 4_000_000.0 / 8_388_608.0).abs() < 0.01, "24-bit scaling, peak {peak}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_stem_that_contradicts_the_manifest_is_an_error() {
        let root = fixture("badrate", 44100);
        let e = manifest::load(&manifest::manifest_path(&root, "00_konsole_summon")).unwrap_err();
        assert!(e.contains("44100"), "{e}");
        std::fs::remove_dir_all(&root).unwrap();
        let e = manifest::load(&manifest::manifest_path(&root, "00_konsole_summon")).unwrap_err();
        assert!(e.contains("audio_manifest.json"), "{e}");
    }
}
