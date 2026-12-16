//! Output stream ownership and the handle the daemon talks to.
//!
//! The stream is opened through ALSA's default device, which on the target
//! system is PipeWire (pipewire-alsa). It runs only while something can
//! sound: it is started when a stroke begins to look like a gesture, and
//! corked (paused, no callbacks, no DSP) after a few silent seconds or 50 ms
//! after the fullscreen inhibitor engages.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde_json::{json, Value};

use crate::manifest::{self, Bank};
use crate::mixer::{Cmd, Inputs, Mixer, Profile, Telemetry};

/// Most spells one engine mixes at once.
pub const MAX_SPELLS: usize = 4;

/// Cork the stream after this long with nothing sounding and nothing armed.
const IDLE_CORK: Duration = Duration::from_secs(3);
const WARM_INTERVAL_NS: u64 = 250_000_000;
const WANT_RATE: u32 = 48000;
const WANT_FRAMES: u32 = 128;

fn now_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

#[derive(Default)]
struct Shared {
    speed: AtomicU32,
    jerk_peak: AtomicU32,
    x: AtomicU32,
    last_warm_ns: AtomicU64,
    tele: Mutex<([Telemetry; MAX_SPELLS], u64)>,
    callbacks: AtomicU64,
    broken: AtomicBool,
    state: Mutex<State>,
}

#[derive(Clone, Debug, Default)]
struct State {
    stream: &'static str,
    error: Option<String>,
    /// Per spell, in the order given to `Engine::new`.
    tiers: Vec<Option<String>>,
    manifests: Vec<String>,
    spells: Vec<String>,
    rate: u32,
    buffer_frames: Option<u32>,
    starts: u64,
    corks: u64,
}

enum Ctl {
    Mix(usize, Cmd),
    Warm,
    Inhibit(bool),
    Reload,
}

/// Handle to the audio engine. Cheap calls; nothing here blocks on audio.
pub struct Engine {
    tx: Option<Sender<Ctl>>,
    shared: Arc<Shared>,
}

impl Engine {
    /// `enabled = false` gives an inert engine (daemon `--no-audio`).
    ///
    /// Each spell is its asset directory name and its cast timeline; the
    /// index in `spells` is what the other calls take as `spell`.
    pub fn new(assets_root: &Path, spells: &[(&str, Profile)], enabled: bool) -> Engine {
        assert!(!spells.is_empty() && spells.len() <= MAX_SPELLS);
        let shared = Arc::new(Shared::default());
        {
            let mut st = shared.state.lock().unwrap();
            st.spells = spells.iter().map(|(n, _)| n.to_string()).collect();
            st.tiers = vec![None; spells.len()];
            st.manifests = vec![String::new(); spells.len()];
        }
        shared.x.store(0.5f32.to_bits(), Ordering::Relaxed);
        shared.tele.lock().unwrap().0.iter_mut().for_each(|t| t.silent = true);
        if !enabled {
            shared.state.lock().unwrap().stream = "disabled";
            return Engine { tx: None, shared };
        }
        let (tx, rx) = mpsc::channel();
        let (sh, root) = (shared.clone(), assets_root.to_owned());
        let spells: Vec<(String, Profile)> = spells.iter().map(|(n, p)| (n.to_string(), *p)).collect();
        std::thread::Builder::new()
            .name("audio-ctl".into())
            .spawn(move || control_thread(rx, sh, root, spells))
            .expect("spawn audio-ctl");
        Engine { tx: Some(tx), shared }
    }

    fn send(&self, c: Ctl) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    /// Live telemetry at the pointer rate. `eligible` means the motion could
    /// be part of a gesture, which is the cue to have the stream running
    /// before a cast needs it.
    pub fn pointer(&self, speed_px_s: f32, jerk_px_s3: f32, x_norm: f32, eligible: bool) {
        let s = &self.shared;
        s.speed.store(speed_px_s.to_bits(), Ordering::Relaxed);
        s.x.store(x_norm.to_bits(), Ordering::Relaxed);
        // Keep the largest jerk until the audio callback collects it.
        let _ = s.jerk_peak.try_update(Ordering::Relaxed, Ordering::Relaxed, |old| {
            (jerk_px_s3 > f32::from_bits(old)).then(|| jerk_px_s3.to_bits())
        });
        if eligible && speed_px_s > 200.0 {
            let now = now_ns();
            if now.saturating_sub(s.last_warm_ns.load(Ordering::Relaxed)) > WARM_INTERVAL_NS {
                s.last_warm_ns.store(now, Ordering::Relaxed);
                self.send(Ctl::Warm);
            }
        }
    }

    pub fn preview(&self, spell: usize) {
        self.send(Ctl::Mix(spell, Cmd::Preview));
    }

    /// Continuous channelling of `spell` on or off (its bed sounds while on).
    pub fn channel(&self, spell: usize, on: bool) {
        self.send(Ctl::Mix(spell, Cmd::Channel(on)));
    }

    pub fn cast(&self, spell: usize, x_norm: f32, seed: u32, intensity: f32) {
        self.send(Ctl::Mix(
            spell,
            Cmd::Cast {
                x: x_norm,
                seed,
                intensity,
                t_cmd_ns: now_ns(),
            },
        ));
    }

    pub fn cancel(&self, spell: usize) {
        self.send(Ctl::Mix(spell, Cmd::Cancel));
    }

    pub fn set_inhibited(&self, on: bool) {
        self.send(Ctl::Inhibit(on));
    }

    /// Re-read the manifest and stems (preview <-> hero swap).
    pub fn reload(&self) {
        self.send(Ctl::Reload);
    }

    pub fn telemetry(&self, spell: usize) -> Telemetry {
        self.shared.tele.lock().unwrap().0[spell.min(MAX_SPELLS - 1)]
    }

    /// Stream state plus the telemetry of one spell's mixer.
    pub fn status(&self, spell: usize) -> Value {
        let st = self.shared.state.lock().unwrap().clone();
        let (all, out_delay_ns) = *self.shared.tele.lock().unwrap();
        let spell = spell.min(st.spells.len().saturating_sub(1));
        let t = all[spell];
        let silent = all.iter().take(st.spells.len().max(1)).all(|t| t.silent);
        json!({
            "engine": "spell-audio (Rust DSP graph, ALSA -> PipeWire)",
            "stream": st.stream,
            "error": st.error,
            "spell": st.spells.get(spell),
            "tier": st.tiers.get(spell).cloned().flatten(),
            "manifest": st.manifests.get(spell),
            "tiers": st.spells.iter().zip(&st.tiers).map(|(n, t)| (n.clone(), json!(t))).collect::<serde_json::Map<String, Value>>(),
            "sample_rate_hz": st.rate,
            "buffer_frames": st.buffer_frames,
            "stream_starts": st.starts,
            "stream_corks": st.corks,
            "requested_node_latency": std::env::var("PIPEWIRE_LATENCY").unwrap_or_else(|_| format!("{WANT_FRAMES}/{WANT_RATE}")),
            "bed_wraps": t.bed_wraps,
            "last_inhibit_fade_ms": t.inhibit_fade_ms,
            "last_inhibit_fade_peak": t.inhibit_fade_peak,
            "callbacks": self.shared.callbacks.load(Ordering::Relaxed),
            "casts": t.casts,
            "last_onset_latency_ms": t.onset_latency_ns as f64 * 1e-6,
            "output_delay_ms": out_delay_ns as f64 * 1e-6,
            "rtpc": {
                "velocity_norm": t.vel_norm,
                "pitch_semitones": t.pitch_semitones,
                "lpf_cutoff_hz": t.cutoff_hz,
                "pan": t.pan,
                "haas_ms": t.haas_ms,
                "bed_gain": t.bed_gain,
                "whoosh_bus_gain": t.whoosh_bus_gain,
                "round_robin_index": t.rr_index,
                "onset_pitch_ratio": t.onset_rate,
                "accent_whooshes": t.whooshes,
            },
            "voices": t.voices,
            "silent": silent,
        })
    }
}

struct Out {
    stream: cpal::Stream,
    cmd: Sender<(usize, Cmd)>,
    playing: bool,
}

type Banks = Vec<(Option<Arc<Bank>>, Profile)>;

fn open(banks: &Banks, shared: Arc<Shared>) -> Result<(Out, u32, Option<u32>), String> {
    // Ask for a 128-frame (2.67 ms) node latency unless the user chose one.
    // The variable covers a native pipewire-alsa default device; where the
    // ALSA default is the PulseAudio plug-in (pipewire-pulse) the same request
    // travels as the fixed buffer size below and shows up as the stream's
    // node.latency. Either way it is only a request: the graph never runs
    // below the system's clock.min-quantum.
    if std::env::var_os("PIPEWIRE_LATENCY").is_none() {
        std::env::set_var("PIPEWIRE_LATENCY", format!("{WANT_FRAMES}/{WANT_RATE}"));
    }
    let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
    let build = |buffer: cpal::BufferSize| -> Result<(cpal::Stream, Sender<(usize, Cmd)>), String> {
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: cpal::SampleRate(WANT_RATE),
            buffer_size: buffer,
        };
        let (tx, rx): (Sender<(usize, Cmd)>, Receiver<(usize, Cmd)>) = mpsc::channel();
        // One mixer per spell that has stems; their outputs are summed.
        let mut mixers: Vec<Option<Mixer>> = banks.iter().map(|(b, p)| b.as_ref().map(|b| Mixer::with_profile(b.clone(), WANT_RATE, *p))).collect();
        let mut scratch = vec![0.0f32; 16384];
        let (sh, sh_err) = (shared.clone(), shared.clone());
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    while let Ok((i, c)) = rx.try_recv() {
                        if let Some(Some(m)) = mixers.get_mut(i) {
                            m.command(c);
                        }
                    }
                    let inp = Inputs {
                        speed_px_s: f32::from_bits(sh.speed.load(Ordering::Relaxed)),
                        jerk_peak: f32::from_bits(sh.jerk_peak.swap(0, Ordering::Relaxed)),
                        x_norm: f32::from_bits(sh.x.load(Ordering::Relaxed)),
                    };
                    let now = now_ns();
                    let mut first = true;
                    for m in mixers.iter_mut().flatten() {
                        if first {
                            m.render(data, inp, now);
                            first = false;
                        } else if data.len() <= scratch.len() {
                            let tmp = &mut scratch[..data.len()];
                            m.render(tmp, inp, now);
                            if !m.tele.silent {
                                for (o, t) in data.iter_mut().zip(tmp.iter()) {
                                    *o = (*o + *t).clamp(-1.0, 1.0);
                                }
                            }
                        }
                    }
                    sh.callbacks.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut t) = sh.tele.try_lock() {
                        let ts = info.timestamp();
                        let delay = ts.playback.duration_since(&ts.callback).map(|d| d.as_nanos() as u64).unwrap_or(0);
                        for (slot, m) in t.0.iter_mut().zip(&mixers) {
                            if let Some(m) = m {
                                *slot = m.tele;
                            }
                        }
                        t.1 = delay;
                    }
                },
                move |e| {
                    sh_err.broken.store(true, Ordering::Relaxed);
                    sh_err.state.lock().unwrap().error = Some(e.to_string());
                },
                None,
            )
            .map_err(|e| e.to_string())?;
        Ok((stream, tx))
    };
    let (stream, cmd, frames) = match build(cpal::BufferSize::Fixed(WANT_FRAMES)) {
        Ok((s, c)) => (s, c, Some(WANT_FRAMES)),
        Err(_) => {
            let (s, c) = build(cpal::BufferSize::Default)?;
            (s, c, None)
        }
    };
    Ok((Out { stream, cmd, playing: false }, WANT_RATE, frames))
}

fn control_thread(rx: Receiver<Ctl>, shared: Arc<Shared>, root: PathBuf, spells: Vec<(String, Profile)>) {
    let load = |shared: &Shared| -> Banks {
        let mut st = shared.state.lock().unwrap();
        let mut banks = Banks::new();
        let mut errors = Vec::new();
        for (i, (spell, profile)) in spells.iter().enumerate() {
            let path = manifest::manifest_path(&root, spell);
            st.manifests[i] = path.display().to_string();
            match manifest::load(&path) {
                Ok(b) => {
                    st.tiers[i] = Some(b.tier.clone());
                    banks.push((Some(Arc::new(b)), *profile));
                }
                Err(e) => {
                    st.tiers[i] = None;
                    errors.push(e);
                    banks.push((None, *profile));
                }
            }
        }
        st.error = if errors.is_empty() { None } else { Some(errors.join("; ")) };
        if banks.iter().all(|(b, _)| b.is_none()) {
            st.stream = "no stems";
        }
        banks
    };
    let any = |banks: &Banks| banks.iter().any(|(b, _)| b.is_some());
    let mut bank = load(&shared);
    let mut out: Option<Out> = None;
    let mut inhibited = false;
    let mut cork_at: Option<Instant> = None;
    let mut last_activity = Instant::now();
    if any(&bank) {
        shared.state.lock().unwrap().stream = "closed";
    }

    // Start (or resume) the stream; true when it is running afterwards.
    let ensure = |out: &mut Option<Out>, bank: &Banks, shared: &Arc<Shared>| -> bool {
        if !bank.iter().any(|(b, _)| b.is_some()) {
            return false;
        }
        if shared.broken.swap(false, Ordering::Relaxed) {
            *out = None;
        }
        if out.is_none() {
            match open(bank, shared.clone()) {
                Ok((o, rate, frames)) => {
                    let mut st = shared.state.lock().unwrap();
                    st.rate = rate;
                    st.buffer_frames = frames;
                    *out = Some(o);
                }
                Err(e) => {
                    let mut st = shared.state.lock().unwrap();
                    st.error = Some(e);
                    st.stream = "failed";
                    return false;
                }
            }
        }
        let o = out.as_mut().unwrap();
        if !o.playing {
            if let Err(e) = o.stream.play() {
                shared.state.lock().unwrap().error = Some(e.to_string());
                return false;
            }
            o.playing = true;
            let mut st = shared.state.lock().unwrap();
            st.stream = "running";
            st.starts += 1;
        }
        true
    };
    let cork = |out: &mut Option<Out>, shared: &Shared| {
        if let Some(o) = out.as_mut() {
            if o.playing {
                // ALSA devices that cannot pause are closed instead.
                if o.stream.pause().is_err() {
                    *out = None;
                } else {
                    o.playing = false;
                }
                let mut st = shared.state.lock().unwrap();
                st.stream = "corked";
                st.corks += 1;
            }
        }
    };

    loop {
        let wait = cork_at
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_millis(500));
        match rx.recv_timeout(wait) {
            Ok(Ctl::Warm) => {
                if !inhibited && ensure(&mut out, &bank, &shared) {
                    last_activity = Instant::now();
                }
            }
            Ok(Ctl::Mix(i, c)) => {
                let needs_stream = matches!(c, Cmd::Preview | Cmd::Cast { .. } | Cmd::Channel(true));
                if needs_stream && (inhibited || !ensure(&mut out, &bank, &shared)) {
                    continue;
                }
                last_activity = Instant::now();
                if let Some(o) = &out {
                    let _ = o.cmd.send((i, c));
                }
            }
            Ok(Ctl::Inhibit(on)) => {
                inhibited = on;
                if let Some(o) = &out {
                    for i in 0..bank.len() {
                        let _ = o.cmd.send((i, Cmd::Inhibit(on)));
                    }
                }
                if on {
                    // Let the 50 ms fade play out, then stop the callbacks.
                    let fade = bank.iter().filter_map(|(b, _)| b.as_ref()).map(|b| b.rtpc.inhibitor_fade_out_ms).fold(50.0f32, f32::max);
                    cork_at = Some(Instant::now() + Duration::from_micros((fade * 1000.0) as u64 + 30_000));
                } else {
                    cork_at = None;
                }
            }
            Ok(Ctl::Reload) => {
                let old: Vec<bool> = bank.iter().map(|(b, _)| b.is_some()).collect();
                bank = load(&shared);
                // A spell that gained or lost its stems needs a new set of mixers.
                if bank.iter().map(|(b, _)| b.is_some()).ne(old.iter().copied()) {
                    out = None;
                } else if let Some(o) = &out {
                    for (i, (b, _)) in bank.iter().enumerate() {
                        if let Some(b) = b {
                            let _ = o.cmd.send((i, Cmd::Swap(b.clone())));
                        }
                    }
                }
                if any(&bank) && out.is_none() {
                    shared.state.lock().unwrap().stream = "closed";
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if cork_at.is_some_and(|t| Instant::now() >= t) {
            cork_at = None;
            cork(&mut out, &shared);
        }
        let playing = out.as_ref().is_some_and(|o| o.playing);
        if playing && !inhibited && last_activity.elapsed() > IDLE_CORK && shared.tele.lock().unwrap().0.iter().take(bank.len()).all(|t| t.silent) {
            cork(&mut out, &shared);
        }
    }
}
