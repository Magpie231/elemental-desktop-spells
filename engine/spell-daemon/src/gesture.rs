//! Vertical figure-8 recognition (SPEC section 2).
//!
//! There is no button to mark where a freehand stroke begins, so the recogniser
//! looks backwards from the newest pointer sample for a window of recent motion
//! that closes on itself and passes every gate in the SPEC, then scores it with
//! a $P point-cloud match against the four stroke-direction templates.

use std::collections::VecDeque;

use crate::synth::{eight, Variant};

pub const MODE_BARE: u8 = 1;
pub const MODE_CHORD: u8 = 2;

const N_STRUCT: usize = 64;
const N_CLOUD: usize = 32;
/// Mean per-point cloud distance (in units of the larger bbox side) at which
/// confidence reaches zero. Calibrated in `tests::calibration`.
const CONF_SCALE: f32 = 0.34;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub x: f32,
    pub y: f32,
}

fn dist(a: P2, b: P2) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

#[derive(Clone, Debug)]
pub struct Config {
    pub min_height_px: f32,
    pub aspect_min: f32,
    pub aspect_max: f32,
    pub cross_band: (f32, f32),
    pub dur_min: f64,
    pub dur_max: f64,
    pub min_conf: f32,
    pub cooldown: f64,
    pub min_mean_speed: f32,
    /// Start and end of the stroke must be within this fraction of its height.
    pub close_frac: f32,
    pub preview_conf: f32,
    /// A rest this long splits strokes.
    pub pause_split: f64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            min_height_px: 160.0,
            aspect_min: 1.30,
            aspect_max: 3.30,
            cross_band: (0.30, 0.70),
            dur_min: 0.22,
            dur_max: 1.80,
            min_conf: 0.82,
            cooldown: 1.20,
            min_mean_speed: 250.0,
            close_frac: 0.22,
            preview_conf: 0.60,
            pause_split: 0.25,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    pub t: f64,
    pub origin: P2,
    pub bbox_w: f32,
    pub bbox_h: f32,
    pub confidence: f32,
    /// Tilt of the figure's long axis from vertical, radians.
    pub rotation: f32,
    pub mean_speed: f32,
    pub duration: f32,
    /// 1..=4, the stroke direction of SPEC section 2.1 that was drawn.
    pub template: u8,
    pub mode: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Preview { t: f64, at: P2, confidence: f32 },
    Cast(Cast),
}

#[derive(Clone, Copy)]
struct HPt {
    p: P2,
    t: f64,
    mode: u8,
}

pub struct Recognizer {
    pub cfg: Config,
    hist: VecDeque<HPt>,
    cooldown_until: f64,
    preview_sent: bool,
    last_eval: f64,
}

impl Recognizer {
    pub fn new(cfg: Config) -> Self {
        Recognizer {
            cfg,
            hist: VecDeque::with_capacity(1024),
            cooldown_until: f64::NEG_INFINITY,
            preview_sent: false,
            last_eval: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.hist.clear();
        self.preview_sent = false;
        // Evaluation cadence restarts with the stroke, so a replayed path is
        // judged at the same samples every time.
        self.last_eval = f64::NEG_INFINITY;
    }

    pub fn in_cooldown(&self, t: f64) -> bool {
        t < self.cooldown_until
    }

    /// Feed one pointer sample. `mode` holds `MODE_BARE` when the pointer is
    /// over bare desktop with no button held and `MODE_CHORD` while the drag
    /// chord is held; 0 means the sample cannot belong to a stroke.
    pub fn push(&mut self, t: f64, x: f32, y: f32, mode: u8) -> Option<Outcome> {
        if t < self.cooldown_until {
            self.reset();
            return None;
        }
        let p = P2 { x, y };
        if mode == 0 {
            self.reset();
            return None;
        }
        if let Some(last) = self.hist.back() {
            if t - last.t > self.cfg.pause_split || last.mode & mode == 0 {
                self.reset();
            } else if dist(last.p, p) < 3.0 {
                return None;
            }
        }
        while self.hist.front().is_some_and(|f| t - f.t > self.cfg.dur_max + 0.1) {
            self.hist.pop_front();
        }
        self.hist.push_back(HPt { p, t, mode });
        if t - self.last_eval < 0.004 {
            return None;
        }
        self.last_eval = t;
        if let Some(c) = self.find_cast() {
            self.cooldown_until = t + self.cfg.cooldown;
            self.reset();
            return Some(Outcome::Cast(c));
        }
        if !self.preview_sent {
            if let Some(conf) = self.find_preview() {
                self.preview_sent = true;
                return Some(Outcome::Preview { t, at: p, confidence: conf });
            }
        }
        None
    }

    fn find_cast(&self) -> Option<Cast> {
        let cfg = &self.cfg;
        let h = self.hist.make_contiguous_view();
        let n = h.len();
        if n < 16 {
            return None;
        }
        let now = h[n - 1];
        let mut mask = now.mode;
        let (mut x0, mut x1, mut y0, mut y1) = (now.p.x, now.p.x, now.p.y, now.p.y);
        let mut len = 0.0f32;
        let mut best: Option<Cast> = None;
        let mut last_tried = usize::MAX;
        for s in (0..n - 1).rev() {
            let q = h[s];
            mask &= q.mode;
            let dur = now.t - q.t;
            if mask == 0 || dur > cfg.dur_max {
                break;
            }
            x0 = x0.min(q.p.x);
            x1 = x1.max(q.p.x);
            y0 = y0.min(q.p.y);
            y1 = y1.max(q.p.y);
            len += dist(q.p, h[s + 1].p);
            let (bw, bh) = (x1 - x0, y1 - y0);
            if dur < cfg.dur_min || bh < cfg.min_height_px {
                continue;
            }
            let aspect = bh / bw.max(1.0);
            if aspect < cfg.aspect_min || aspect > cfg.aspect_max {
                continue;
            }
            if dist(q.p, now.p) > cfg.close_frac * bh || len < 2.0 * bh || len / (dur as f32) < cfg.min_mean_speed {
                continue;
            }
            if last_tried != usize::MAX && last_tried - s < 3 {
                continue;
            }
            last_tried = s;
            let pts: Vec<P2> = h[s..].iter().map(|p| p.p).collect();
            if let Some((conf, rotation, template)) = score_eight(&pts, cfg) {
                if conf >= cfg.min_conf && best.is_none_or(|b| conf > b.confidence) {
                    best = Some(Cast {
                        t: now.t,
                        origin: P2 {
                            x: (x0 + x1) * 0.5,
                            y: (y0 + y1) * 0.5,
                        },
                        bbox_w: bw,
                        bbox_h: bh,
                        confidence: conf,
                        rotation,
                        mean_speed: len / dur as f32,
                        duration: dur as f32,
                        template,
                        mode: if mask & MODE_CHORD != 0 { MODE_CHORD } else { MODE_BARE },
                    });
                }
            }
        }
        best
    }

    /// "Partial upper loop + crossing": the newest segment has just crossed an
    /// earlier part of the stroke, closing one loop shaped like half an 8.
    fn find_preview(&self) -> Option<f32> {
        let cfg = &self.cfg;
        let h = self.hist.make_contiguous_view();
        let n = h.len();
        if n < 10 {
            return None;
        }
        // The crossing may have happened on any of the samples since the last
        // evaluation, so test the newest few segments.
        let mut hit = None;
        'outer: for m in (n.saturating_sub(7)..n - 1).rev() {
            let mut mask = h[n - 1].mode;
            for k in (0..m.saturating_sub(3)).rev() {
                mask &= h[k].mode;
                if mask == 0 || h[n - 1].t - h[k].t > 1.2 {
                    break;
                }
                if seg_x(h[m].p, h[m + 1].p, h[k].p, h[k + 1].p).is_some() {
                    hit = Some((k, m));
                    break 'outer;
                }
            }
        }
        let (k, m) = hit?;
        let b = h[m + 1].p;
        let lp: Vec<P2> = h[k + 1..=m + 1].iter().map(|p| p.p).collect();
        let (x0, x1, y0, y1) = bbox(&lp);
        let (bw, bh) = (x1 - x0, y1 - y0);
        if bh < 0.4 * cfg.min_height_px || h[n - 1].t - h[k].t < 0.08 || bw < 0.25 * bh || bw > 1.6 * bh {
            return None;
        }
        // Which end the crossing sits at tells upper loop from lower loop.
        let cross_low = b.y > (y0 + y1) * 0.5;
        let tmpl: Vec<P2> = (0..=48)
            .map(|i| {
                let u = i as f32 / 48.0 * 0.5;
                let (x, y) = eight(Variant::Centre, u, bw, bh * 2.0);
                P2 {
                    x,
                    y: if cross_low { y } else { -y },
                }
            })
            .collect();
        let conf = cloud_confidence(&normalize(&lp), &normalize(&tmpl));
        (conf >= cfg.preview_conf).then_some(conf)
    }
}

/// `VecDeque` as one slice without requiring `&mut`.
trait ContiguousView<T> {
    fn make_contiguous_view(&self) -> Vec<T>;
}
impl<T: Copy> ContiguousView<T> for VecDeque<T> {
    fn make_contiguous_view(&self) -> Vec<T> {
        self.iter().copied().collect()
    }
}

fn bbox(p: &[P2]) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for q in p {
        b.0 = b.0.min(q.x);
        b.1 = b.1.max(q.x);
        b.2 = b.2.min(q.y);
        b.3 = b.3.max(q.y);
    }
    b
}

fn path_len(p: &[P2]) -> f32 {
    p.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// `n` points equally spaced along the polyline.
pub fn resample(pts: &[P2], n: usize) -> Vec<P2> {
    let total = path_len(pts);
    if total <= 0.0 || pts.len() < 2 {
        return vec![pts[0]; n];
    }
    let step = total / (n - 1) as f32;
    let mut out = Vec::with_capacity(n);
    out.push(pts[0]);
    let (mut acc, mut prev, mut i) = (0.0f32, pts[0], 1usize);
    while i < pts.len() && out.len() < n {
        let cur = pts[i];
        let d = dist(prev, cur);
        if d > 0.0 && acc + d >= step {
            let t = (step - acc) / d;
            let q = P2 {
                x: prev.x + t * (cur.x - prev.x),
                y: prev.y + t * (cur.y - prev.y),
            };
            out.push(q);
            prev = q;
            acc = 0.0;
        } else {
            acc += d;
            prev = cur;
            i += 1;
        }
    }
    while out.len() < n {
        out.push(*pts.last().unwrap());
    }
    out
}

fn seg_x(a: P2, b: P2, c: P2, d: P2) -> Option<P2> {
    let (rx, ry, sx, sy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
    let den = rx * sy - ry * sx;
    if den.abs() < 1e-9 {
        return None;
    }
    let t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / den;
    let u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| P2 {
        x: a.x + t * rx,
        y: a.y + t * ry,
    })
}

/// Signed area and mean y of a polygon.
fn loop_stats(v: &[P2]) -> (f32, f32) {
    let mut a = 0.0;
    let mut cy = 0.0;
    for i in 0..v.len() {
        let (p, q) = (v[i], v[(i + 1) % v.len()]);
        a += p.x * q.y - q.x * p.y;
        cy += p.y;
    }
    (a * 0.5, cy / v.len() as f32)
}

/// The central self-intersection gate. The stroke is treated as closed and
/// must split, at a crossing inside the vertical band, into one loop above
/// and one loop below it. Returns the signed area of the loop drawn first
/// (in the split order) when the figure is a genuine 8.
fn two_loops(poly: &[P2], cfg: &Config) -> Option<()> {
    let n = poly.len();
    let (x0, x1, y0, y1) = bbox(poly);
    let (bw, bh) = (x1 - x0, y1 - y0);
    let band = |y: f32| {
        let yn = (y - y0) / bh;
        yn >= cfg.cross_band.0 && yn <= cfg.cross_band.1
    };
    let check = |i: usize, j: usize, x: P2, need_opposite: bool| -> bool {
        if !band(x.y) {
            return false;
        }
        let mut la = vec![x];
        la.extend_from_slice(&poly[i + 1..=j]);
        let mut lb = vec![x];
        lb.extend_from_slice(&poly[j + 1..]);
        lb.extend_from_slice(&poly[..=i]);
        if la.len() < 4 || lb.len() < 4 {
            return false;
        }
        let ((aa, ya), (ab, yb)) = (loop_stats(&la), loop_stats(&lb));
        // Each lobe of the ideal figure covers 1/6 of the bounding box.
        let min_area = 0.09 * bw * bh;
        if aa.abs() < min_area || ab.abs() < min_area || aa.abs().min(ab.abs()) < 0.25 * aa.abs().max(ab.abs()) {
            return false;
        }
        if need_opposite && aa * ab > 0.0 {
            return false;
        }
        let m = 0.10 * bh;
        (ya < x.y - m && yb > x.y + m) || (yb < x.y - m && ya > x.y + m)
    };
    // A true crossing of two stroke segments.
    for i in 0..n {
        for j in i + 3..n {
            if n - (j - i) < 3 {
                continue;
            }
            if let Some(x) = seg_x(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                if check(i, j, x, true) {
                    return Some(());
                }
            }
        }
    }
    // A stroke begun at the centre touches itself there instead of crossing.
    let touch = 0.07 * bh;
    for i in 0..n {
        for j in i + n / 5..n {
            if n - (j - i) < n / 5 {
                continue;
            }
            if dist(poly[i], poly[j]) < touch {
                let mid = P2 {
                    x: (poly[i].x + poly[j].x) * 0.5,
                    y: (poly[i].y + poly[j].y) * 0.5,
                };
                if check(i, j, mid, false) {
                    return Some(());
                }
            }
        }
    }
    None
}

/// How often the stroke's turning direction reverses. Each lobe of an 8 turns
/// one way throughout, so a clean stroke reverses twice (once per pass through
/// the centre); aimless motion reverses constantly. A reversal only counts
/// once the stroke has turned 0.35 rad the other way, which ignores hand wobble.
fn turn_reversals(poly: &[P2]) -> u32 {
    let (mut sign, mut against, mut flips) = (0.0f32, 0.0f32, 0u32);
    for w in poly.windows(3) {
        let (ax, ay, bx, by) = (w[1].x - w[0].x, w[1].y - w[0].y, w[2].x - w[1].x, w[2].y - w[1].y);
        let turn = (ax * by - ay * bx).atan2(ax * bx + ay * by);
        if sign == 0.0 {
            against += turn;
            if against.abs() > 0.35 {
                sign = against.signum();
                against = 0.0;
            }
        } else if turn * sign < 0.0 {
            against += turn.abs();
            if against > 0.35 {
                sign = -sign;
                against = 0.0;
                flips += 1;
            }
        } else {
            against = (against - turn.abs()).max(0.0);
        }
    }
    flips
}

/// $P normalisation: resample, scale uniformly by the larger bbox side, centre.
pub fn normalize(pts: &[P2]) -> Vec<P2> {
    let mut r = resample(pts, N_CLOUD);
    let (x0, x1, y0, y1) = bbox(&r);
    let s = (x1 - x0).max(y1 - y0).max(1e-6);
    let (mut cx, mut cy) = (0.0, 0.0);
    for p in &r {
        cx += p.x;
        cy += p.y;
    }
    cx /= r.len() as f32;
    cy /= r.len() as f32;
    for p in &mut r {
        p.x = (p.x - cx) / s;
        p.y = (p.y - cy) / s;
    }
    r
}

fn cloud_distance(a: &[P2], b: &[P2], start: usize) -> f32 {
    let n = a.len();
    let mut matched = [false; N_CLOUD];
    let mut sum = 0.0;
    let mut i = start;
    loop {
        let (mut best, mut idx) = (f32::MAX, 0);
        for (j, q) in b.iter().enumerate() {
            if !matched[j] {
                let d = dist(a[i], *q);
                if d < best {
                    best = d;
                    idx = j;
                }
            }
        }
        matched[idx] = true;
        let w = 1.0 - ((i + n - start) % n) as f32 / n as f32;
        sum += w * best;
        i = (i + 1) % n;
        if i == start {
            break;
        }
    }
    sum
}

/// $P greedy cloud match, normalised to a 0..1 confidence.
pub fn cloud_confidence(a: &[P2], b: &[P2]) -> f32 {
    let n = a.len();
    let step = (n as f32).sqrt().floor() as usize;
    let mut best = f32::MAX;
    for i in (0..n).step_by(step) {
        best = best.min(cloud_distance(a, b, i)).min(cloud_distance(b, a, i));
    }
    let weight_sum = (n as f32 + 1.0) * 0.5;
    (1.0 - (best / weight_sum) / CONF_SCALE).max(0.0)
}

/// One of the four stroke-direction templates, at the given height/width.
pub fn template(v: Variant, aspect: f32) -> Vec<P2> {
    let dense: Vec<P2> = (0..=128)
        .map(|i| {
            let (x, y) = eight(v, i as f32 / 128.0, 1.0 / aspect, 1.0);
            P2 { x, y }
        })
        .collect();
    normalize(&dense)
}

/// Which SPEC stroke direction a stroke was drawn in.
fn classify(pts: &[P2]) -> u8 {
    let (x0, x1, y0, y1) = bbox(pts);
    let yn = (pts[0].y - y0) / (y1 - y0).max(1.0);
    if yn > 0.75 {
        return 4;
    }
    if yn > 0.25 {
        return 3;
    }
    // Started at the top: the first sideways excursion gives the chirality.
    // In screen space (+y down), leaving the top towards -x is counter-clockwise.
    let cx = (x0 + x1) * 0.5;
    let thresh = 0.15 * (x1 - x0);
    for p in pts {
        if (p.x - cx).abs() > thresh {
            return if p.x < cx { 1 } else { 2 };
        }
    }
    1
}

/// Confidence, tilt and stroke direction if `pts` is structurally an 8.
pub fn score_eight(pts: &[P2], cfg: &Config) -> Option<(f32, f32, u8)> {
    let poly = resample(pts, N_STRUCT);
    two_loops(&poly, cfg)?;
    let (x0, x1, y0, y1) = bbox(pts);
    let aspect = ((y1 - y0) / (x1 - x0).max(1.0)).clamp(cfg.aspect_min, cfg.aspect_max);
    // An 8 is drawn in one smooth pass: its path length is close to the ideal
    // perimeter. Scribbles that merely cover the same area are far longer.
    let ideal: Vec<P2> = (0..=128)
        .map(|i| {
            let (x, y) = eight(Variant::TopCw, i as f32 / 128.0, x1 - x0, y1 - y0);
            P2 { x, y }
        })
        .collect();
    let ratio = path_len(&poly) / path_len(&ideal);
    if !(0.75..=1.30).contains(&ratio) {
        return None;
    }
    if turn_reversals(&poly) > 3 {
        return None;
    }
    let cloud = normalize(pts);
    let conf = [Variant::TopCcw, Variant::TopCw, Variant::Centre, Variant::Bottom]
        .into_iter()
        .map(|v| cloud_confidence(&cloud, &template(v, aspect)))
        .fold(0.0f32, f32::max);
    // Principal axis of the point cloud, measured from vertical.
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in &cloud {
        sxx += p.x * p.x;
        syy += p.y * p.y;
        sxy += p.x * p.y;
    }
    let major = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let mut rot = major - std::f32::consts::FRAC_PI_2;
    if rot <= -std::f32::consts::FRAC_PI_2 {
        rot += std::f32::consts::PI;
    }
    Some((conf, rot, classify(pts)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Figure8;

    fn feed(r: &mut Recognizer, t0: f64, path: &[(f64, f32, f32)], mode: u8) -> (Option<Cast>, bool) {
        let (mut cast, mut preview) = (None, false);
        for &(t, x, y) in path {
            match r.push(t0 + t, x, y, mode) {
                Some(Outcome::Cast(c)) => cast = cast.or(Some(c)),
                Some(Outcome::Preview { .. }) => preview = true,
                None => {}
            }
        }
        (cast, preview)
    }

    fn run(path: &[(f64, f32, f32)]) -> Option<Cast> {
        feed(&mut Recognizer::new(Config::default()), 10.0, path, MODE_BARE).0
    }

    fn param(dur: f32, f: impl Fn(f32) -> (f32, f32)) -> Vec<(f64, f32, f32)> {
        let n = (dur * 1000.0) as usize;
        (0..=n)
            .map(|i| {
                let (x, y) = f(i as f32 / n as f32);
                (i as f64 / 1000.0, x, y)
            })
            .collect()
    }

    #[test]
    #[ignore]
    fn calibration() {
        for v in 1..=4 {
            for aspect in [1.4, 2.0, 3.0] {
                for (wob, up, tilt) in [(0.0, 1.0, 0.0), (0.010, 0.94, 0.0), (0.02, 0.8, 0.12), (0.03, 0.7, -0.2)] {
                    let mut f = Figure8::new(1920.0, 1080.0, 7);
                    f.variant = Variant::from_index(v);
                    f.aspect = aspect;
                    f.wobble = wob;
                    f.upper_scale = up;
                    f.tilt = tilt;
                    let pts: Vec<P2> = f.samples().iter().map(|s| P2 { x: s.1, y: s.2 }).collect();
                    println!(
                        "v{v} aspect {aspect} wob {wob} up {up} tilt {tilt}: {:?}",
                        score_eight(&pts, &Config::default())
                    );
                }
            }
        }
    }

    #[test]
    fn all_four_stroke_directions_cast() {
        for v in 1..=4u32 {
            for aspect in [1.5f32, 2.0, 2.8] {
                for seed in [4201u32, 7, 99] {
                    let mut f = Figure8::new(1920.0, 1080.0, seed);
                    f.variant = Variant::from_index(v);
                    f.aspect = aspect;
                    let c = run(&f.samples()).unwrap_or_else(|| panic!("variant {v} aspect {aspect} seed {seed} not recognised"));
                    assert!(c.confidence >= 0.82);
                    assert_eq!(c.template as u32, v, "aspect {aspect} seed {seed}");
                    assert!((c.origin.x - 1920.0).abs() < 40.0 && (c.origin.y - 1080.0).abs() < 40.0, "{c:?}");
                    assert!((c.bbox_h - 560.0).abs() < 60.0, "{c:?}");
                    assert!(c.rotation.abs() < 0.15, "{c:?}");
                }
            }
        }
    }

    #[test]
    fn a_sloppier_hand_still_casts() {
        let mut f = Figure8::new(900.0, 700.0, 11);
        f.wobble = 0.02;
        f.upper_scale = 0.8;
        f.tilt = 0.12;
        f.height = 300.0;
        f.duration = 0.6;
        assert!(run(&f.samples()).is_some());
    }

    #[test]
    fn works_at_other_report_rates() {
        for rate in [125.0, 500.0, 8000.0] {
            let mut f = Figure8::new(1920.0, 1080.0, 3);
            f.rate_hz = rate;
            assert!(run(&f.samples()).is_some(), "{rate} Hz");
        }
    }

    #[test]
    fn size_and_duration_gates() {
        let mut f = Figure8::new(1920.0, 1080.0, 1);
        f.height = 130.0;
        f.duration = 0.4;
        assert!(run(&f.samples()).is_none(), "below 160 px");
        let mut f = Figure8::new(1920.0, 1080.0, 1);
        f.duration = 0.15;
        assert!(run(&f.samples()).is_none(), "faster than 0.22 s");
        let mut f = Figure8::new(1920.0, 1080.0, 1);
        f.duration = 2.6;
        assert!(run(&f.samples()).is_none(), "slower than 1.80 s");
    }

    #[test]
    fn aspect_gate_rejects_a_sideways_eight_and_a_fat_one() {
        let mut f = Figure8::new(1920.0, 1080.0, 1);
        f.tilt = std::f32::consts::FRAC_PI_2;
        assert!(run(&f.samples()).is_none(), "infinity sign");
        let mut f = Figure8::new(1920.0, 1080.0, 1);
        f.aspect = 1.0;
        assert!(run(&f.samples()).is_none(), "aspect 1.0");
    }

    #[test]
    fn other_shapes_do_not_cast() {
        use std::f32::consts::PI;
        let shapes: Vec<(&str, Vec<(f64, f32, f32)>)> = vec![
            (
                "ellipse",
                param(0.8, |u| (800.0 + 140.0 * (2.0 * PI * u).sin(), 600.0 - 280.0 * (2.0 * PI * u).cos())),
            ),
            (
                "double ellipse",
                param(1.2, |u| (800.0 + 140.0 * (4.0 * PI * u).sin(), 600.0 - 280.0 * (4.0 * PI * u).cos())),
            ),
            (
                "vertical scrub",
                param(0.9, |u| (800.0 + 20.0 * (6.0 * PI * u).sin(), 600.0 - 280.0 * (4.0 * PI * u).cos())),
            ),
            ("s curve", param(0.7, |u| (800.0 + 140.0 * (2.0 * PI * u).sin(), 320.0 + 560.0 * u))),
            ("zigzag", param(0.9, |u| (800.0 + 140.0 * (10.0 * PI * u).sin(), 320.0 + 560.0 * u))),
            ("line there and back", param(0.8, |u| (800.0, 600.0 - 280.0 * (2.0 * PI * u).cos()))),
            // Two loops on the same side of a stem, like a cursive "B".
            (
                "b shape",
                param(1.0, |u| {
                    let th = 2.0 * PI * u;
                    (800.0 + 140.0 * (2.0 * th).sin().abs(), 600.0 - 280.0 * th.cos())
                }),
            ),
            // A loop-the-loop: crossing in the middle but both lobes on one level.
            (
                "pretzel",
                param(1.0, |u| {
                    let th = 2.0 * PI * u;
                    (800.0 + 100.0 * (2.0 * th).cos() * th.cos(), 600.0 + 280.0 * (2.0 * th).cos() * th.sin())
                }),
            ),
        ];
        for (name, path) in shapes {
            assert!(run(&path).is_none(), "{name} was recognised as an 8");
        }
    }

    #[test]
    fn random_wandering_rarely_casts() {
        // Twenty minutes of continuous pseudo-random scribbling. Such motion
        // does occasionally trace a shape that is an 8 by every gate in the
        // SPEC, so the bound is a rate, not zero: at most one per 20 minutes.
        let mut casts = 0;
        for seed in [0x1234_5678u32, 0xdead_beef, 77, 4201] {
            let mut s = seed;
            let mut rnd = || {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            };
            let mut r = Recognizer::new(Config::default());
            let (mut x, mut y, mut vx, mut vy) = (1920.0f32, 1080.0f32, 0.0f32, 0.0f32);
            for i in 0..300_000u32 {
                vx = vx * 0.995 + rnd() * 90.0;
                vy = vy * 0.995 + rnd() * 90.0;
                x += vx * 0.001;
                y += vy * 0.001;
                if !(0.0..3840.0).contains(&x) {
                    vx = -vx;
                    x = x.clamp(0.0, 3839.0);
                }
                if !(0.0..2160.0).contains(&y) {
                    vy = -vy;
                    y = y.clamp(0.0, 2159.0);
                }
                if let Some(Outcome::Cast(_)) = r.push(i as f64 * 0.001, x, y, MODE_BARE) {
                    casts += 1;
                }
            }
        }
        assert!(casts <= 1, "{casts} false casts in 20 minutes");
    }

    #[test]
    fn buttons_or_windows_under_the_pointer_block_freehand() {
        let f = Figure8::new(1920.0, 1080.0, 5);
        let mut r = Recognizer::new(Config::default());
        assert!(feed(&mut r, 1.0, &f.samples(), 0).0.is_none());
        // Leaving bare desktop halfway through splits the stroke.
        let s = f.samples();
        let mut r = Recognizer::new(Config::default());
        let mut cast = false;
        for (i, &(t, x, y)) in s.iter().enumerate() {
            let mode = if (400..430).contains(&i) { 0 } else { MODE_BARE };
            cast |= matches!(r.push(1.0 + t, x, y, mode), Some(Outcome::Cast(_)));
        }
        assert!(!cast);
    }

    #[test]
    fn chord_mode_casts_and_reports_its_mode() {
        let f = Figure8::new(1920.0, 1080.0, 5);
        let mut r = Recognizer::new(Config::default());
        let c = feed(&mut r, 1.0, &f.samples(), MODE_CHORD).0.unwrap();
        assert_eq!(c.mode, MODE_CHORD);
    }

    #[test]
    fn cooldown_blocks_a_second_cast_for_1_2_seconds() {
        let f = Figure8::new(1920.0, 1080.0, 5);
        let s = f.samples();
        let mut r = Recognizer::new(Config::default());
        let first = feed(&mut r, 1.0, &s, MODE_BARE).0.unwrap();
        assert!(feed(&mut r, first.t + 0.05, &s, MODE_BARE).0.is_none(), "second cast inside cooldown");
        assert!(feed(&mut r, first.t + 1.25, &s, MODE_BARE).0.is_some(), "cast after cooldown");
    }

    #[test]
    fn preview_fires_before_the_cast() {
        let f = Figure8::new(1920.0, 1080.0, 5);
        let mut r = Recognizer::new(Config::default());
        let (mut preview_t, mut cast_t) = (None, None);
        for &(t, x, y) in &f.samples() {
            match r.push(1.0 + t, x, y, MODE_BARE) {
                Some(Outcome::Preview { t, confidence, .. }) => {
                    assert!(confidence >= 0.60);
                    preview_t = Some(t);
                }
                Some(Outcome::Cast(c)) => cast_t = Some(c.t),
                None => {}
            }
        }
        let (p, c) = (preview_t.expect("no preview"), cast_t.expect("no cast"));
        assert!(p < c - 0.10, "preview {p} cast {c}");
    }
}
