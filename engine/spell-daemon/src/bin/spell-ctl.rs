//! spell-ctl: status, manual pause, event monitor and deterministic gesture
//! replay for a running spell-daemon.

use std::time::{Duration, Instant};

use serde_json::{json, Value};
use spell_daemon::synth::{Figure8, Variant};
use spell_ipc::sock::{socket_path, Conn};
use spell_ipc::firepath::{self, FirePath};
use spell_ipc::waterpath::{self, WaterPath};
use spell_ipc::windpath::{self, WindPath};
use spell_ipc::{buttons, ctx, inhibit, now_ns, phase, Msg, PointerSamplePayload, SPELL_DIRS, SPELL_FIRE, SPELL_KONSOLE_SUMMON, SPELL_WATER, SPELL_WIND};

fn usage() -> ! {
    eprintln!(
        "spell-ctl <command>\n\
         \x20 status [--json] [--spell S] daemon, pointer, inhibitor and audio state (S: whose mixer to report)\n\
         \x20 pause | resume             manual inhibitor (reason manual_pause)\n\
         \x20 watch [--pointer]          print events as they happen\n\
         \x20 replay [--seed N] [--variant 1..4] [--x PX --y PX] [--height PX]\n\
         \x20        [--aspect R] [--duration S] [--respect-windows] [--json]\n\
         \x20                            draw a deterministic 1000 Hz vertical 8 into the daemon\n\
         \x20 replay --spell 02_wind_smoke [--seed N] [--json]\n\
         \x20                            the 02_wind_smoke sequence: curved smoke sweep, Wind Slash at 0.60 s\n\
         \x20 replay --spell 03_water_refraction [--seed N] [--json]\n\
         \x20                            the 03_water_refraction sequence: flowing arc, plunge, Crown Splash at 0.60 s\n\
         \x20 element fire|wind|water    what a channelled stroke conjures from now on\n\
         \x20 replay --spell 01_fire [--seed N] [--json]\n\
         \x20                            the 01_fire sequence: S-curve flame trail, whip, Ignition Burst at 0.70 s\n\
         \x20 sweep [--spell S] [--from X --to X] [--duration S]\n\
         \x20                            QA: horizontal pointer sweep (X in 0..1) with the spell's bed held\n\
         \x20 cast [--x PX --y PX]       trigger the spell without a gesture (debug)\n\
         \x20 reload-assets              re-read manifests (preview <-> hero swap)\n\
         \x20 debug-overlay on|off       overlay debug HUD"
    );
    std::process::exit(2)
}

fn connect() -> Conn {
    let path = socket_path();
    Conn::connect(&path).unwrap_or_else(|e| {
        eprintln!("spell-ctl: spell-daemon is not running ({}: {e})", path.display());
        std::process::exit(1)
    })
}

/// Send a command and wait for the Control message that answers it.
fn request(c: &Conn, cmd: Value, is_reply: impl Fn(&Value) -> bool) -> Value {
    c.send(&Msg::Control(cmd.to_string()), 0).expect("send");
    c.set_recv_timeout(2000);
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        match c.recv() {
            Ok(Some(Msg::Control(s))) => {
                if let Ok(v) = serde_json::from_str::<Value>(&s) {
                    if is_reply(&v) {
                        return v;
                    }
                }
            }
            Ok(Some(_)) => {}
            _ => break,
        }
    }
    eprintln!("spell-ctl: no reply from spell-daemon");
    std::process::exit(1)
}

fn status(json_out: bool, spell: u16) {
    let v = request(&connect(), json!({"cmd": "status", "spell": SPELL_DIRS[spell as usize]}), |v| v["status"] == "ok");
    if json_out {
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        return;
    }
    println!(
        "spell-daemon {}  up {:.0} s  cpu {:.2} s",
        v["version"].as_str().unwrap_or("?"),
        v["uptime_sec"].as_f64().unwrap_or(0.0),
        v["cpu_sec"].as_f64().unwrap_or(0.0)
    );
    println!(
        "inhibitor   {} (reasons: {}; poll {}; {} transitions)",
        if v["inhibited"] == true { "INHIBITED" } else { "active" },
        v["reasons"].as_str().unwrap_or("?"),
        v["poll"].as_str().unwrap_or("?"),
        v["inhibit_transitions"]
    );
    let p = &v["pointer"];
    println!(
        "pointer     source {}  {} evdev device(s){}  {} Hz  gain {:.3}",
        p["source"].as_str().unwrap_or("?"),
        p["evdev_devices"],
        if p["evdev_permission_denied"] == true {
            " (PERMISSION DENIED: see engine/README.md)"
        } else {
            ""
        },
        p["sample_rate_hz"],
        p["counts_to_px_gain"].as_f64().unwrap_or(0.0)
    );
    let k = &v["kwin"];
    println!(
        "kwin        bridge {}  hero {}  {} windows  active {}  summon effect {}",
        if k["bridge_connected"] == true { "connected" } else { "NOT connected" },
        k["hero"]["name"].as_str().unwrap_or("?"),
        k["windows"],
        k["active_class"].as_str().unwrap_or("-"),
        k["summon_effect_version"]
            .as_u64()
            .map(|n| format!("v{n}"))
            .unwrap_or_else(|| "not loaded".into())
    );
    println!(
        "spell       {} cast(s)  active {}  cooldown {}  clients {}",
        v["casts"], v["cast_active"], v["cooldown"], v["clients"]
    );
    println!("audio       {}", v["audio"]);
    if !v["last_cast"].is_null() {
        println!("last cast   {}", v["last_cast"]);
    }
}

fn watch(pointer: bool) {
    let c = connect();
    let t0 = now_ns();
    let rel = |ns: u64| (ns as i64 - t0 as i64) as f64 * 1e-9;
    let (mut n, mut last) = (0u32, Instant::now());
    loop {
        match c.recv() {
            Ok(Some(Msg::Pointer(p))) => {
                n += 1;
                if pointer {
                    println!(
                        "{:9.4} ptr  {:7.1},{:7.1}  v {:8.1},{:8.1}  jerk {:10.0}  curl {:6.2}  btn {:02x} ctx {:02x} out {}",
                        rel(p.timestamp_ns),
                        p.x_px,
                        p.y_px,
                        p.vx_px_s,
                        p.vy_px_s,
                        p.jerk_px_s3,
                        p.curl_rad_s,
                        p.buttons_mask,
                        p.context_flags,
                        p.output_id
                    );
                } else if last.elapsed() >= Duration::from_secs(1) {
                    println!(
                        "{:9.4} ptr  {n} samples/s  at {:.0},{:.0}  ctx {:02x}",
                        rel(p.timestamp_ns),
                        p.x_px,
                        p.y_px,
                        p.context_flags
                    );
                    n = 0;
                    last = Instant::now();
                }
            }
            Ok(Some(Msg::Windows { timestamp_ns, rects })) => println!("{:9.4} win  {} rects", rel(timestamp_ns), rects.len()),
            Ok(Some(Msg::Event(e))) => println!(
                "{:9.4} evt  {:<12} id {:#x} seed {} origin {:.0},{:.0} bbox {:.0}x{:.0} intensity {:.2} dur {:.2} conf {:.3} target {:#x}",
                rel(e.timestamp_ns),
                phase::name(e.phase),
                e.event_id,
                e.seed,
                e.origin_x_px,
                e.origin_y_px,
                e.bbox_w_px,
                e.bbox_h_px,
                e.intensity,
                e.duration_sec,
                e.param0,
                e.target_window_hash
            ),
            Ok(Some(Msg::Inhibitor(i))) => println!(
                "{:9.4} inh  inhibited={} reasons={}",
                rel(i.timestamp_ns),
                i.inhibited,
                inhibit::describe(i.reason_flags)
            ),
            Ok(Some(Msg::Control(s))) => println!("{:9.4} ctl  {s}", rel(now_ns())),
            Ok(None) => break,
            Err(e) => {
                eprintln!("spell-ctl: {e}");
                break;
            }
        }
    }
}

fn sleep_until(ns: u64) {
    let ts = libc::timespec {
        tv_sec: (ns / 1_000_000_000) as _,
        tv_nsec: (ns % 1_000_000_000) as _,
    };
    unsafe { libc::clock_nanosleep(libc::CLOCK_MONOTONIC, libc::TIMER_ABSTIME, &ts, std::ptr::null_mut()) };
}

/// QA: move the pointer in a straight horizontal line (eased in and out)
/// across the hero output with the trace bed held, so stereo pan and the bed's loop wrap can
/// be recorded. Never casts.
fn sweep(args: &[String], spell: u16) {
    let name = SPELL_DIRS[spell as usize];
    let (mut from, mut to, mut duration) = (0.10f32, 0.90f32, 3.2f32);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut num = || it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or_else(|| usage());
        match a.as_str() {
            "--from" => from = num(),
            "--to" => to = num(),
            "--duration" => duration = num().clamp(0.1, 20.0),
            "--json" => {}
            _ => usage(),
        }
    }
    let c = connect();
    request(&c, json!({"cmd": "subscribe", "pointer": false}), |v| v["reply"] == "subscribe");
    let st = request(&c, json!({"cmd": "status", "spell": name}), |v| v["status"] == "ok");
    let (w, h) = (st["kwin"]["hero"]["w"].as_f64().unwrap_or(3840.0) as f32, st["kwin"]["hero"]["h"].as_f64().unwrap_or(2160.0) as f32);
    let wraps_before = st["audio"]["bed_wraps"].as_u64().unwrap_or(0);
    let casts = |st: &Value| st["casts"].as_u64().unwrap_or(0) + st["fire"]["bursts"].as_u64().unwrap_or(0) + st["wind"]["slashes"].as_u64().unwrap_or(0) + st["water"]["splashes"].as_u64().unwrap_or(0);
    let casts_before = casts(&st);
    let r = request(&c, json!({"cmd": "inject_replay_start", "seed": 0, "force_bare": true, "spell": name}), |v| v["reply"] == "inject_replay_start");
    if r["ok"] != true {
        eprintln!("spell-ctl: daemon refused the sweep (inhibited: {})", st["reasons"]);
        std::process::exit(1);
    }
    // The rift's trace bed is held by request; the fire's roar by its stance chord.
    if spell == SPELL_KONSOLE_SUMMON {
        request(&c, json!({"cmd": "hold_preview", "duration": duration}), |v| v["reply"] == "hold_preview");
    }
    let held = if spell == SPELL_KONSOLE_SUMMON { 0 } else { buttons::SIDE_FWD };
    let start = now_ns() + 20_000_000;
    let n = (duration * 1000.0) as u64;
    let mut pans = Vec::new();
    for i in 0..=n {
        let ts = start + i * 1_000_000;
        sleep_until(ts);
        // Smootherstep in time: the pointer leaves and arrives at rest, so the
        // sweep itself has next to no jerk and fires no accent whoosh over the bed.
        let u = i as f32 / n as f32;
        let u = u * u * u * (u * (u * 6.0 - 15.0) + 10.0);
        let p = PointerSamplePayload {
            timestamp_ns: ts,
            x_px: (from + (to - from) * u) * w,
            y_px: h * 0.5,
            context_flags: ctx::REPLAY_SYNTHETIC | ctx::OVER_BARE_DESKTOP,
            buttons_mask: held,
            ..Default::default()
        };
        if c.send(&Msg::Pointer(p), i as u32 + 1).is_err() {
            break;
        }
        // Ten RTPC snapshots along the way.
        if i % (n / 10).max(1) == 0 {
            let s = request(&c, json!({"cmd": "status", "spell": name}), |v| v["status"] == "ok");
            pans.push(json!({"t_s": i as f64 * 0.001, "x_norm": from + (to - from) * u, "pan": s["audio"]["rtpc"]["pan"], "haas_ms": s["audio"]["rtpc"]["haas_ms"],
                "bed_gain": s["audio"]["rtpc"]["bed_gain"], "pitch_semitones": s["audio"]["rtpc"]["pitch_semitones"]}));
        }
    }
    let end = now_ns();
    let st = request(&c, json!({"cmd": "status", "spell": name}), |v| v["status"] == "ok");
    let _ = request(&c, json!({"cmd": "inject_replay_stop"}), |v| v["reply"] == "inject_replay_stop");
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let out = json!({
        "spell": name,
        "from_x_norm": from, "to_x_norm": to, "duration_s": duration, "mean_speed_px_s": (to - from).abs() * w / duration, "motion": "smootherstep (starts and ends at rest)",
        "start_ns": start, "end_ns": end, "start_unix": wall - (now_ns() - start) as f64 * 1e-9,
        "bed_wraps": st["audio"]["bed_wraps"].as_u64().unwrap_or(0) - wraps_before,
        "casts_during_sweep": casts(&st) - casts_before,
        "snapshots": pans,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

/// The 01_fire, 02_wind_smoke and 03_water_refraction replay sequences
/// (their SPEC section 3). Time zero of the timeline is the moment the
/// trail lights; the Ignition Burst follows at 0.70 s, the Wind Slash and
/// the Crown Splash at 0.60 s.
fn replay_element(args: &[String], spell: u16) {
    let (wind, water) = (spell == SPELL_WIND, spell == SPELL_WATER);
    let (mut seed, mut json_out) = (if water { 4501u32 } else if wind { 4401 } else { 4301 }, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--seed" => seed = it.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| usage()),
            "--json" => json_out = true,
            _ => usage(),
        }
    }
    let name = SPELL_DIRS[spell as usize];
    let c = connect();
    request(&c, json!({"cmd": "subscribe", "pointer": false}), |v| v["reply"] == "subscribe");
    let st = request(&c, json!({"cmd": "status", "spell": name}), |v| v["status"] == "ok");
    let (w, h) = (st["kwin"]["hero"]["w"].as_f64().unwrap_or(3840.0) as f32, st["kwin"]["hero"]["h"].as_f64().unwrap_or(2160.0) as f32);
    let r = request(&c, json!({"cmd": "inject_replay_start", "seed": seed, "force_bare": true, "spell": name}), |v| v["reply"] == "inject_replay_start");
    if r["ok"] != true {
        eprintln!("spell-ctl: daemon refused replay (inhibited: {})", st["reasons"]);
        std::process::exit(1);
    }
    let (fire_path, wind_path, water_path) = (FirePath::new(w, h, seed), WindPath::new(w, h, seed), WaterPath::new(w, h, seed));
    let samples = if water {
        water_path.samples()
    } else if wind {
        wind_path.samples()
    } else {
        fire_path.samples()
    };
    let (rate_hz, path_end) = if water {
        (water_path.rate_hz, waterpath::T_PATH_END)
    } else if wind {
        (wind_path.rate_hz, windpath::T_PATH_END)
    } else {
        (fire_path.rate_hz, firepath::T_PATH_END)
    };
    let cast_timeline = if water {
        "splash"
    } else if wind {
        "slash"
    } else {
        "burst"
    };
    let start = now_ns() + 20_000_000;
    let mut events = Vec::new();
    let (mut trail_t0, mut burst_t0, mut burst_at, mut burst_angle) = (None, None, [0.0f32; 2], 0.0f32);
    let mut take = |c: &Conn, events: &mut Vec<Value>| -> bool {
        match c.recv() {
            Ok(Some(Msg::Event(e))) if e.spell_id == spell => {
                let burst = e.param1 > 0.5;
                if e.phase == phase::SUSTAIN && trail_t0.is_none() {
                    trail_t0 = Some(e.timestamp_ns);
                }
                if e.phase == phase::CAST_ONSET && burst_t0.is_none() {
                    burst_t0 = Some(e.timestamp_ns);
                    burst_at = [e.origin_x_px, e.origin_y_px];
                    burst_angle = e.param0;
                }
                events.push(json!({"phase": phase::name(e.phase), "timeline": if burst { cast_timeline } else { "trail" }, "timestamp_ns": e.timestamp_ns,
                    "origin_px": [e.origin_x_px, e.origin_y_px], "intensity": e.intensity, "seed": e.seed}));
                true
            }
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(_) => true,
        }
    };
    c.set_recv_timeout(1);
    for (i, p) in samples.iter().enumerate() {
        let ts = start + (p.t * 1e9) as u64;
        sleep_until(ts);
        let m = PointerSamplePayload {
            timestamp_ns: ts,
            x_px: p.x,
            y_px: p.y,
            buttons_mask: p.buttons,
            context_flags: ctx::REPLAY_SYNTHETIC | ctx::OVER_BARE_DESKTOP,
            ..Default::default()
        };
        if c.send(&Msg::Pointer(m), i as u32 + 1).is_err() {
            break;
        }
    }
    // Follow the spell to the end of its timeline (2.0 s after ignition).
    c.set_recv_timeout(50);
    let end = start + 2_150_000_000;
    while now_ns() < end {
        if !take(&c, &mut events) {
            break;
        }
    }
    let _ = request(&c, json!({"cmd": "inject_replay_stop"}), |v| v["reply"] == "inject_replay_stop");
    let t0 = trail_t0.unwrap_or(start);
    for e in &mut events {
        let ts = e["timestamp_ns"].as_u64().unwrap_or(t0);
        e["t_rel_sec"] = json!((ts as i64 - t0 as i64) as f64 * 1e-9);
    }
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let unix = |ns: u64| wall - (now_ns() as i64 - ns as i64) as f64 * 1e-9;
    let apex = if water {
        water_path.strike()
    } else if wind {
        wind_path.slash_end()
    } else {
        fire_path.apex()
    };
    let mut out = json!({
        "spell": name, "seed": seed, "samples": samples.len(), "rate_hz": rate_hz, "hero_px": [w, h],
        "stroke_start_ns": start, "stroke_end_ns": start + (path_end * 1e9) as u64,
        "timeline_start_ns": trail_t0, "timeline_start_unix": trail_t0.map(unix),
        "cast": burst_t0.is_some(), "cast_onset_ns": burst_t0, "cast_onset_unix": burst_t0.map(unix),
        "burst_at_s": burst_t0.map(|b| (b as i64 - t0 as i64) as f64 * 1e-9),
        "burst_origin_px": burst_at, "path_apex_px": [apex.0, apex.1],
        "events": events,
    });
    if wind {
        // `burst_*` above are the Wind Slash; these spell it out.
        let d = wind_path.slash_dir();
        out["slash_at_s"] = out["burst_at_s"].clone();
        out["slash_origin_px"] = json!(burst_at);
        out["slash_direction"] = json!([burst_angle.cos(), burst_angle.sin()]);
        out["path_slash_direction"] = json!([d.0, d.1]);
        out["neighbour_window_px"] = json!(wind_path.neighbour_px());
    }
    if water {
        // `burst_*` above are the Crown Splash; these spell it out.
        let want = water_path.splash_origin();
        out["splash_at_s"] = out["burst_at_s"].clone();
        out["splash_origin_px"] = json!(burst_at);
        out["path_splash_origin_px"] = json!([want.0, want.1]);
        out["stroke_end_px"] = json!([apex.0, apex.1]);
        out["neighbour_window_px"] = json!(water_path.neighbour_px());
    }
    let cast_name = if water {
        "Crown Splash"
    } else if wind {
        "Wind Slash"
    } else {
        "Ignition Burst"
    };
    if json_out {
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else if let Some(b) = out["burst_at_s"].as_f64() {
        println!("trail lit at stroke +{:.3} s, {cast_name} at +{b:.3} s (seed {seed})", (t0 as i64 - start as i64) as f64 * 1e-9);
        for e in out["events"].as_array().unwrap() {
            println!("  {:<6} {:<10} t = {:+.3} s", e["timeline"].as_str().unwrap_or("?"), e["phase"].as_str().unwrap_or("?"), e["t_rel_sec"].as_f64().unwrap_or(0.0));
        }
    } else {
        println!("no {cast_name} (trail lit: {})", trail_t0.is_some());
    }
    if burst_t0.is_none() {
        std::process::exit(3);
    }
}

fn replay(args: &[String]) {
    let mut f = Figure8::new(1920.0, 1080.0, 4201);
    let (mut force_bare, mut json_out, mut centre_given) = (true, false, (false, false));
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut num = || it.next().and_then(|v| v.parse::<f32>().ok()).unwrap_or_else(|| usage());
        match a.as_str() {
            "--seed" => f.seed = num() as u32,
            "--variant" => f.variant = Variant::from_index(num() as u32),
            "--x" => {
                f.cx = num();
                centre_given.0 = true;
            }
            "--y" => {
                f.cy = num();
                centre_given.1 = true;
            }
            "--height" => f.height = num(),
            "--aspect" => f.aspect = num(),
            "--duration" => f.duration = num(),
            "--respect-windows" => force_bare = false,
            "--json" => json_out = true,
            _ => usage(),
        }
    }
    let c = connect();
    // The echo of our own 1000 Hz stream would only fill the socket queue.
    request(&c, json!({"cmd": "subscribe", "pointer": false}), |v| v["reply"] == "subscribe");
    // Centre on the hero output unless told otherwise.
    let st = request(&c, json!({"cmd": "status"}), |v| v["status"] == "ok");
    if let (Some(w), Some(h)) = (st["kwin"]["hero"]["w"].as_f64(), st["kwin"]["hero"]["h"].as_f64()) {
        if !centre_given.0 {
            f.cx = w as f32 * 0.5;
        }
        if !centre_given.1 {
            f.cy = h as f32 * 0.5;
        }
    }
    let r = request(&c, json!({"cmd": "inject_replay_start", "seed": f.seed, "force_bare": force_bare, "spell": SPELL_DIRS[SPELL_KONSOLE_SUMMON as usize]}), |v| {
        v["reply"] == "inject_replay_start"
    });
    if r["ok"] != true {
        eprintln!("spell-ctl: daemon refused replay (inhibited: {})", st["reasons"]);
        std::process::exit(1);
    }
    let path = f.samples();
    let flags = ctx::REPLAY_SYNTHETIC | if force_bare { ctx::OVER_BARE_DESKTOP } else { 0 };
    let start = now_ns() + 20_000_000;
    let mut seq = 1;
    for &(t, x, y) in &path {
        let ts = start + (t * 1e9) as u64;
        sleep_until(ts);
        let p = PointerSamplePayload {
            timestamp_ns: ts,
            x_px: x,
            y_px: y,
            context_flags: flags,
            ..Default::default()
        };
        if c.send(&Msg::Pointer(p), seq).is_err() {
            break;
        }
        seq += 1;
    }
    let stroke_end = now_ns();
    // Follow the cast to the end of its timeline (2 s), then release the pointer.
    let mut events = Vec::new();
    let mut cast_t0 = None;
    c.set_recv_timeout(100);
    let deadline = Instant::now() + Duration::from_millis(2600);
    while Instant::now() < deadline {
        match c.recv() {
            Ok(Some(Msg::Event(e))) => {
                if e.phase == phase::CAST_ONSET {
                    cast_t0 = Some(e.timestamp_ns);
                }
                events.push(json!({"phase": phase::name(e.phase), "timestamp_ns": e.timestamp_ns,
                    "origin_px": [e.origin_x_px, e.origin_y_px], "confidence": e.param0, "seed": e.seed}));
                if e.phase == phase::DECAY && cast_t0.is_some() {
                    break;
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => break,
            Err(_) => {
                if cast_t0.is_none() && now_ns() - stroke_end > 300_000_000 {
                    break;
                }
            }
        }
    }
    let _ = request(&c, json!({"cmd": "inject_replay_stop"}), |v| v["reply"] == "inject_replay_stop");
    // Cast-relative times; TracePreview comes before the onset and is negative.
    if let Some(t0) = cast_t0 {
        for e in &mut events {
            let ts = e["timestamp_ns"].as_u64().unwrap_or(t0);
            e["t_rel_sec"] = json!((ts as i64 - t0 as i64) as f64 * 1e-9);
        }
    }
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    let out = json!({
        "spell": SPELL_DIRS[SPELL_KONSOLE_SUMMON as usize], "timeline_start_ns": cast_t0,
        "seed": f.seed, "variant": f.variant as u32, "centre_px": [f.cx, f.cy], "height_px": f.height,
        "samples": path.len(), "rate_hz": f.rate_hz, "stroke_start_ns": start, "stroke_end_ns": stroke_end,
        "cast": cast_t0.is_some(), "cast_onset_ns": cast_t0,
        // Wall-clock time of the cast onset, for lining up an external recording.
        "cast_onset_unix": cast_t0.map(|t0| wall - (now_ns() as i64 - t0 as i64) as f64 * 1e-9),
        "events": events,
    });
    if json_out {
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else if let Some(t0) = cast_t0 {
        println!("cast at stroke +{:.3} s (seed {})", (t0 as i64 - start as i64) as f64 * 1e-9, f.seed);
        for e in &events {
            println!(
                "  {:<12} t = {:+.3} s",
                e["phase"].as_str().unwrap_or("?"),
                e["t_rel_sec"].as_f64().unwrap_or(0.0)
            );
        }
    } else {
        println!("no cast (the gesture was not recognised)");
    }
    if cast_t0.is_none() {
        std::process::exit(3);
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // --spell NAME applies to several commands; take it out of the list.
    let mut spell = SPELL_KONSOLE_SUMMON;
    if let Some(i) = args.iter().position(|a| a == "--spell") {
        spell = args.get(i + 1).and_then(|n| spell_ipc::spell_from_name(n)).unwrap_or_else(|| usage());
        args.drain(i..=i + 1);
    }
    let Some(cmd) = args.first() else { usage() };
    let flag = |name: &str| args.iter().any(|a| a == name);
    let num = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<f64>().ok())
    };
    match cmd.as_str() {
        "status" => status(flag("--json"), spell),
        "pause" | "resume" => {
            let v = request(&connect(), json!({"cmd": cmd}), |v| v["reply"] == "pause");
            println!("{}", if v["ok"] == true { "ok" } else { "failed" });
        }
        "watch" => watch(flag("--pointer")),
        "replay" if spell == SPELL_FIRE || spell == SPELL_WIND || spell == SPELL_WATER => replay_element(&args[1..], spell),
        "element" => {
            let v = request(&connect(), json!({"cmd": "set_element", "element": args.get(1).cloned().unwrap_or_default()}), |v| v["reply"] == "set_element");
            if v["ok"] != true {
                usage();
            }
            println!("ok");
        }
        "replay" => replay(&args[1..]),
        "sweep" => sweep(&args[1..], spell),
        "cast" => {
            let mut c = json!({"cmd": "cast"});
            if let (Some(x), Some(y)) = (num("--x"), num("--y")) {
                c["x"] = json!(x);
                c["y"] = json!(y);
            }
            let v = request(&connect(), c, |v| v["reply"] == "cast");
            println!(
                "{}",
                if v["ok"] == true {
                    "cast"
                } else {
                    "refused (inhibited or a cast is already running)"
                }
            );
        }
        "reload-assets" => {
            let _ = connect().send(&Msg::Control(json!({"cmd": "reload_assets"}).to_string()), 0);
        }
        "debug-overlay" => {
            let on = args.get(1).map(|s| s == "on").unwrap_or_else(|| usage());
            let _ = connect().send(&Msg::Control(json!({"cmd": "set_debug_overlay", "enabled": on}).to_string()), 0);
        }
        _ => usage(),
    }
}
