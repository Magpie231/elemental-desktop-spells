//! `audio_manifest.json` (schema version 1) and the stems it indexes.

use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Rtpc {
    pub velocity_px_s_min: f32,
    pub velocity_px_s_max: f32,
    pub pitch_shift_semitones_range: [f32; 2],
    pub lpf_cutoff_hz_range: [f32; 2],
    pub pan_range: [f32; 2],
    pub haas_delay_max_ms: f32,
    pub round_robin_micro_pitch_pct: f32,
    pub round_robin_env_jitter_ms: f32,
    pub inhibitor_fade_out_ms: f32,
}

#[derive(Clone, Debug, Deserialize)]
struct Stem {
    file: String,
    channels: u16,
    #[serde(default)]
    loop_start_sample: Option<usize>,
    #[serde(default)]
    loop_end_sample: Option<usize>,
}

#[derive(Clone, Debug, Deserialize)]
struct Stems {
    onset: Vec<Stem>,
    sub_weight: Stem,
    loop_bed: Stem,
    accent_whoosh: Stem,
    tail_decay: Stem,
}

#[derive(Clone, Debug, Deserialize)]
struct AudioManifest {
    schema_version: u32,
    #[serde(default)]
    tier: String,
    sample_rate_hz: u32,
    rtpc_defaults: Rtpc,
    stems: Stems,
}

/// Decoded PCM, interleaved, in -1..1.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub ch: usize,
    pub rate: u32,
    pub frames: usize,
    pub data: Vec<f32>,
}

impl Sample {
    /// Linear-interpolated read of one channel; silence outside the sample.
    #[inline]
    pub fn at(&self, pos: f64, ch: usize) -> f32 {
        if pos < 0.0 {
            return 0.0;
        }
        let i = pos as usize;
        if i + 1 >= self.frames {
            return if i < self.frames { self.data[i * self.ch + ch.min(self.ch - 1)] } else { 0.0 };
        }
        let c = ch.min(self.ch - 1);
        let (a, b) = (self.data[i * self.ch + c], self.data[(i + 1) * self.ch + c]);
        a + (b - a) * (pos - i as f64) as f32
    }
}

#[derive(Clone, Debug)]
pub struct Bank {
    pub tier: String,
    pub rtpc: Rtpc,
    pub onset: Vec<Sample>,
    pub sub: Sample,
    pub bed: Sample,
    /// Loop region of `bed` in frames, `[start, end)`.
    pub bed_loop: (usize, usize),
    pub whoosh: Sample,
    pub tail: Sample,
}

fn read_wav(path: &Path, want_ch: u16) -> Result<Sample, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = r.spec();
    if spec.channels != want_ch {
        return Err(format!("{}: {} channel(s), manifest says {want_ch}", path.display(), spec.channels));
    }
    let data: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap_or(0.0)).collect(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|s| s.unwrap_or(0) as f32 * scale).collect()
        }
    };
    let ch = spec.channels as usize;
    Ok(Sample {
        ch,
        rate: spec.sample_rate,
        frames: data.len() / ch,
        data,
    })
}

/// Where the audio manifest for a spell lives under the assets root.
pub fn manifest_path(assets_root: &Path, spell: &str) -> PathBuf {
    let dir = assets_root.join(spell);
    // The spell manifest names it ("audio_manifest": "audio/audio_manifest.json").
    let named = std::fs::read_to_string(dir.join("manifest.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v["audio_manifest"].as_str().map(String::from));
    dir.join(named.unwrap_or_else(|| "audio/audio_manifest.json".into()))
}

pub fn load(manifest: &Path) -> Result<Bank, String> {
    let text = std::fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let m: AudioManifest = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
    if m.schema_version != 1 {
        return Err(format!("{}: schema_version {} (expected 1)", manifest.display(), m.schema_version));
    }
    let dir = manifest.parent().unwrap_or(Path::new("."));
    let get = |s: &Stem| -> Result<Sample, String> {
        let smp = read_wav(&dir.join(&s.file), s.channels)?;
        if smp.rate != m.sample_rate_hz {
            return Err(format!("{}: {} Hz, manifest says {}", s.file, smp.rate, m.sample_rate_hz));
        }
        if smp.frames < 2 {
            return Err(format!("{}: empty", s.file));
        }
        Ok(smp)
    };
    if m.stems.onset.is_empty() {
        return Err("manifest lists no onset stems".into());
    }
    let onset = m.stems.onset.iter().map(get).collect::<Result<Vec<_>, _>>()?;
    let bed = get(&m.stems.loop_bed)?;
    let start = m.stems.loop_bed.loop_start_sample.unwrap_or(0).min(bed.frames - 1);
    let end = m.stems.loop_bed.loop_end_sample.unwrap_or(bed.frames).clamp(start + 1, bed.frames);
    Ok(Bank {
        tier: m.tier,
        rtpc: m.rtpc_defaults,
        onset,
        sub: get(&m.stems.sub_weight)?,
        bed_loop: (start, end),
        bed,
        whoosh: get(&m.stems.accent_whoosh)?,
        tail: get(&m.stems.tail_decay)?,
    })
}
