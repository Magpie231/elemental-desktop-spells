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
use crate::mixer::{Cmd, Inputs, Mixer, Telemetry};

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
    tele: Mutex<(Telemetry, u64)>,
    callbacks: AtomicU64,
    broken: AtomicBool,
    state: Mutex<State>,
}

#[derive(Clone, Debug, Default)]
struct State {
    stream: &'static str,
    error: Option<String>,
    tier: Option<String>,
    manifest: String,
    rate: u32,
    buffer_frames: Option<u32>,
    starts: u64,
    corks: u64,
}

enum Ctl {
    Mix(Cmd),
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
    pub fn new(assets_root: &Path, spell: &str, enabled: bool) -> Engine {
        let shared = Arc::new(Shared::default());
        shared.x.store(0.5f32.to_bits(), Ordering::Relaxed);
        if !enabled {
            shared.state.lock().unwrap().stream = "disabled";
            return Engine { tx: None, shared };
        }
        let (tx, rx) = mpsc::channel();
        let (sh, root, spell) = (shared.clone(), assets_root.to_owned(), spell.to_owned());
        std::thread::Builder::new()
            .name("audio-ctl".into())
            .spawn(move || control_thread(rx, sh, root, spell))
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

    pub fn preview(&self) {
        self.send(Ctl::Mix(Cmd::Preview));
    }

    pub fn cast(&self, x_norm: f32, seed: u32, intensity: f32) {
        self.send(Ctl::Mix(Cmd::Cast {
            x: x_norm,
            seed,
            intensity,
            t_cmd_ns: now_ns(),
        }));
    }

    pub fn cancel(&self) {
        self.send(Ctl::Mix(Cmd::Cancel));
    }

    pub fn set_inhibited(&self, on: bool) {
        self.send(Ctl::Inhibit(on));
    }

    /// Re-read the manifest and stems (preview <-> hero swap).
    pub fn reload(&self) {
        self.send(Ctl::Reload);
    }

    pub fn telemetry(&self) -> Telemetry {
        self.shared.tele.lock().unwrap().0
    }

    pub fn status(&self) -> Value {
        let st = self.shared.state.lock().unwrap().clone();
        let (t, out_delay_ns) = *self.shared.tele.lock().unwrap();
        json!({
            "engine": "spell-audio (Rust DSP graph, ALSA -> PipeWire)",
            "stream": st.stream,
            "error": st.error,
            "tier": st.tier,
            "manifest": st.manifest,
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
            "silent": t.silent,
        })
    }
}

struct Out {
    stream: cpal::Stream,
    cmd: Sender<Cmd>,
    playing: bool,
}

fn open(bank: Arc<Bank>, shared: Arc<Shared>) -> Result<(Out, u32, Option<u32>), String> {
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
    let build = |buffer: cpal::BufferSize| -> Result<(cpal::Stream, Sender<Cmd>), String> {
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: cpal::SampleRate(WANT_RATE),
            buffer_size: buffer,
        };
        let (tx, rx): (Sender<Cmd>, Receiver<Cmd>) = mpsc::channel();
        let mut mixer = Mixer::new(bank.clone(), WANT_RATE);
        let (sh, sh_err) = (shared.clone(), shared.clone());
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    while let Ok(c) = rx.try_recv() {
                        mixer.command(c);
                    }
                    let inp = Inputs {
                        speed_px_s: f32::from_bits(sh.speed.load(Ordering::Relaxed)),
                        jerk_peak: f32::from_bits(sh.jerk_peak.swap(0, Ordering::Relaxed)),
                        x_norm: f32::from_bits(sh.x.load(Ordering::Relaxed)),
                    };
                    mixer.render(data, inp, now_ns());
                    sh.callbacks.fetch_add(1, Ordering::Relaxed);
                    if let Ok(mut t) = sh.tele.try_lock() {
                        let ts = info.timestamp();
                        let delay = ts.playback.duration_since(&ts.callback).map(|d| d.as_nanos() as u64).unwrap_or(0);
                        *t = (mixer.tele, delay);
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

fn control_thread(rx: Receiver<Ctl>, shared: Arc<Shared>, root: PathBuf, spell: String) {
    let load = |shared: &Shared| -> Option<Arc<Bank>> {
        let path = manifest::manifest_path(&root, &spell);
        let mut st = shared.state.lock().unwrap();
        st.manifest = path.display().to_string();
        match manifest::load(&path) {
            Ok(b) => {
                st.tier = Some(b.tier.clone());
                st.error = None;
                Some(Arc::new(b))
            }
            Err(e) => {
                st.tier = None;
                st.error = Some(e);
                st.stream = "no stems";
                None
            }
        }
    };
    let mut bank = load(&shared);
    let mut out: Option<Out> = None;
    let mut inhibited = false;
    let mut cork_at: Option<Instant> = None;
    let mut last_activity = Instant::now();
    if bank.is_some() {
        shared.state.lock().unwrap().stream = "closed";
    }

    // Start (or resume) the stream; true when it is running afterwards.
    let ensure = |out: &mut Option<Out>, bank: &Option<Arc<Bank>>, shared: &Arc<Shared>| -> bool {
        let Some(bank) = bank else { return false };
        if shared.broken.swap(false, Ordering::Relaxed) {
            *out = None;
        }
        if out.is_none() {
            match open(bank.clone(), shared.clone()) {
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
            Ok(Ctl::Mix(c)) => {
                let needs_stream = matches!(c, Cmd::Preview | Cmd::Cast { .. });
                if needs_stream && (inhibited || !ensure(&mut out, &bank, &shared)) {
                    continue;
                }
                last_activity = Instant::now();
                if let Some(o) = &out {
                    let _ = o.cmd.send(c);
                }
            }
            Ok(Ctl::Inhibit(on)) => {
                inhibited = on;
                if let Some(o) = &out {
                    let _ = o.cmd.send(Cmd::Inhibit(on));
                }
                if on {
                    // Let the 50 ms fade play out, then stop the callbacks.
                    let fade = bank.as_ref().map(|b| b.rtpc.inhibitor_fade_out_ms).unwrap_or(50.0);
                    cork_at = Some(Instant::now() + Duration::from_micros((fade * 1000.0) as u64 + 30_000));
                } else {
                    cork_at = None;
                }
            }
            Ok(Ctl::Reload) => {
                bank = load(&shared);
                match (&bank, &out) {
                    (Some(b), Some(o)) => {
                        let _ = o.cmd.send(Cmd::Swap(b.clone()));
                    }
                    (None, _) => out = None,
                    _ => {}
                }
                if bank.is_some() && out.is_none() {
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
        if playing && !inhibited && last_activity.elapsed() > IDLE_CORK && shared.tele.lock().unwrap().0.silent {
            cork(&mut out, &shared);
        }
    }
}
