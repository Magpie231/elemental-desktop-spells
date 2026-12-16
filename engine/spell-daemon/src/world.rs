//! Screens and windows as reported by the KWin bridge script.
//!
//! KWin speaks global logical coordinates. Everything sent over the IPC is in
//! "hero space": physical pixels with the origin at the top-left of the hero
//! output (DP-1). Windows on side outputs keep their place in that frame (so
//! their coordinates can be negative or beyond 3840) and carry their own
//! `output_id`.

use serde::Deserialize;
use spell_ipc::{fnv1a64, winflag, WindowRect, MAX_WINDOW_RECTS};

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Screen {
    #[serde(rename = "n")]
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(rename = "s")]
    pub scale: f64,
}

impl Screen {
    fn contains(&self, gx: f64, gy: f64) -> bool {
        gx >= self.x && gy >= self.y && gx < self.x + self.w && gy < self.y + self.h
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Win {
    pub id: String,
    #[serde(rename = "c")]
    pub class: String,
    #[serde(rename = "p", default)]
    pub pid: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(rename = "a", default)]
    pub active: bool,
    #[serde(rename = "f", default)]
    pub fullscreen: bool,
    #[serde(rename = "d", default)]
    pub dock: bool,
    #[serde(rename = "b", default)]
    pub no_border: bool,
    /// Kept below the other windows.
    #[serde(rename = "k", default)]
    pub keep_below: bool,
    #[serde(rename = "o", default)]
    pub output: String,
}

impl Win {
    fn contains(&self, gx: f64, gy: f64) -> bool {
        gx >= self.x && gy >= self.y && gx < self.x + self.w && gy < self.y + self.h
    }
}

/// One snapshot from the bridge; `wins` is in stacking order, bottom first.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Snapshot {
    pub screens: Vec<Screen>,
    /// Hero output work area (maximize area) in global logical coordinates.
    #[serde(default)]
    pub area: Option<[f64; 4]>,
    #[serde(default)]
    pub wins: Vec<Win>,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub snap: Snapshot,
    pub hero_name: String,
    pub connected: bool,
}

/// Bible section 5.1: 0 = DP-1 (hero), 1 = DP-2, 2 = HDMI-A-1.
pub fn output_id(name: &str, hero: &str) -> u8 {
    if name == hero {
        0
    } else if name == "DP-2" {
        1
    } else if name == "HDMI-A-1" {
        2
    } else {
        3
    }
}

impl World {
    pub fn new(hero_name: &str) -> World {
        World {
            hero_name: hero_name.into(),
            ..Default::default()
        }
    }

    pub fn update(&mut self, json: &str) -> Result<(), serde_json::Error> {
        self.snap = serde_json::from_str(json)?;
        self.connected = true;
        Ok(())
    }

    /// The hero screen: the named output, else the one with the most pixels.
    pub fn hero(&self) -> Option<&Screen> {
        self.snap
            .screens
            .iter()
            .find(|s| s.name == self.hero_name)
            .or_else(|| self.snap.screens.iter().max_by(|a, b| (a.w * a.h * a.scale).total_cmp(&(b.w * b.h * b.scale))))
    }

    /// Bounding box of all screens, global logical.
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let s = &self.snap.screens;
        if s.is_empty() {
            return None;
        }
        Some((
            s.iter().map(|a| a.x).fold(f64::MAX, f64::min),
            s.iter().map(|a| a.y).fold(f64::MAX, f64::min),
            s.iter().map(|a| a.x + a.w).fold(f64::MIN, f64::max),
            s.iter().map(|a| a.y + a.h).fold(f64::MIN, f64::max),
        ))
    }

    pub fn to_hero_px(&self, gx: f64, gy: f64) -> (f32, f32) {
        match self.hero() {
            Some(h) => (((gx - h.x) * h.scale) as f32, ((gy - h.y) * h.scale) as f32),
            None => (gx as f32, gy as f32),
        }
    }

    pub fn from_hero_px(&self, x: f32, y: f32) -> (f64, f64) {
        match self.hero() {
            Some(h) => (x as f64 / h.scale + h.x, y as f64 / h.scale + h.y),
            None => (x as f64, y as f64),
        }
    }

    /// Hero output size in physical pixels.
    pub fn hero_size_px(&self) -> (f32, f32) {
        self.hero()
            .map(|h| ((h.w * h.scale) as f32, (h.h * h.scale) as f32))
            .unwrap_or((3840.0, 2160.0))
    }

    pub fn output_at(&self, gx: f64, gy: f64) -> u8 {
        let hero = self.hero().map(|h| h.name.clone()).unwrap_or_default();
        self.snap
            .screens
            .iter()
            .find(|s| s.contains(gx, gy))
            .map(|s| output_id(&s.name, &hero))
            .unwrap_or(0)
    }

    /// True when nothing but the desktop is under the point. Without a bridge
    /// snapshot nothing is known, and the answer is the safe one: false.
    pub fn over_bare_desktop(&self, gx: f64, gy: f64) -> bool {
        self.connected && !self.snap.wins.iter().any(|w| w.contains(gx, gy))
    }

    pub fn active(&self) -> Option<&Win> {
        self.snap.wins.iter().find(|w| w.active)
    }

    /// Does the window cover the whole of the output it is on?
    pub fn covers_output(&self, w: &Win) -> bool {
        self.snap
            .screens
            .iter()
            .find(|s| s.name == w.output)
            .is_some_and(|s| w.x <= s.x && w.y <= s.y && w.x + w.w >= s.x + s.w && w.y + w.h >= s.y + s.h)
    }

    /// Hero work area in hero px (x0, y0, x1, y1).
    pub fn workarea_px(&self) -> (f32, f32, f32, f32) {
        let (w, h) = self.hero_size_px();
        match self.snap.area {
            Some([x, y, aw, ah]) => {
                let (x0, y0) = self.to_hero_px(x, y);
                let (x1, y1) = self.to_hero_px(x + aw, y + ah);
                (x0.max(0.0), y0.max(0.0), x1.min(w), y1.min(h))
            }
            None => (0.0, 0.0, w, h),
        }
    }

    /// Keep a spell origin inside the work area with `margin` px to spare.
    pub fn clamp_origin(&self, x: f32, y: f32, margin: f32) -> (f32, f32) {
        let (x0, y0, x1, y1) = self.workarea_px();
        let mx = margin.min((x1 - x0) * 0.5);
        let my = margin.min((y1 - y0) * 0.5);
        (x.clamp(x0 + mx, x1 - mx), y.clamp(y0 + my, y1 - my))
    }

    pub fn rects(&self, summon_target: u64) -> Vec<WindowRect> {
        let hero = self.hero().cloned();
        let hero_name = hero.as_ref().map(|h| h.name.clone()).unwrap_or_default();
        let scale = hero.as_ref().map(|h| h.scale).unwrap_or(1.0);
        // The top of the stack matters most if there are more than 128 windows.
        let skip = self.snap.wins.len().saturating_sub(MAX_WINDOW_RECTS);
        self.snap
            .wins
            .iter()
            .enumerate()
            .skip(skip)
            .map(|(z, w)| {
                let (x, y) = self.to_hero_px(w.x, w.y);
                let hash = fnv1a64(&w.id);
                let mut flags = winflag::COLLIDER_ENABLED;
                if w.active {
                    flags |= winflag::ACTIVE;
                }
                if w.fullscreen {
                    flags |= winflag::FULLSCREEN;
                }
                // A window kept below everything that covers the whole hero
                // output is a backdrop (a wallpaper window), not an obstacle:
                // as a collider it would leave the fluid nowhere to be.
                let (hw, hh) = hero.as_ref().map(|h| (h.w * h.scale, h.h * h.scale)).unwrap_or((0.0, 0.0));
                if w.keep_below && hw > 0.0 && x <= 0.5 && y <= 0.5 && x as f64 + w.w * scale >= hw - 0.5 && y as f64 + w.h * scale >= hh - 0.5 {
                    flags &= !winflag::COLLIDER_ENABLED;
                }
                if hash == summon_target {
                    // The window still materialising must not deflect its own rift.
                    flags = (flags | winflag::SUMMON_TARGET) & !winflag::COLLIDER_ENABLED;
                }
                WindowRect {
                    window_hash: hash,
                    x_px: x.round() as i32,
                    y_px: y.round() as i32,
                    w_px: (w.w * scale).round() as i32,
                    h_px: (w.h * scale).round() as i32,
                    flags,
                    z_order: z as u16,
                    output_id: output_id(&w.output, &hero_name),
                    reserved: 0,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real layout of the target machine.
    pub fn sample() -> World {
        let mut w = World::new("DP-1");
        w.update(
            r#"{"screens":[{"n":"DP-1","x":1920,"y":0,"w":3840,"h":2160,"s":1},
                           {"n":"DP-2","x":5760,"y":0,"w":1080,"h":1920,"s":1},
                           {"n":"HDMI-A-1","x":0,"y":0,"w":1920,"h":1080,"s":1}],
                "area":[1920,0,3840,2112],
                "wins":[{"id":"{k}","c":"org.kde.konsole","p":10,"x":2000,"y":100,"w":800,"h":600,"o":"DP-1"},
                        {"id":"{f}","c":"firefox-esr","p":11,"x":100,"y":100,"w":900,"h":700,"a":true,"o":"HDMI-A-1"},
                        {"id":"{p}","c":"plasmashell","p":12,"x":1920,"y":2112,"w":3840,"h":48,"d":true,"o":"DP-1"}]}"#,
        )
        .unwrap();
        w
    }

    #[test]
    fn hero_space_is_relative_to_dp1() {
        let w = sample();
        assert_eq!(w.to_hero_px(1920.0, 0.0), (0.0, 0.0));
        assert_eq!(w.to_hero_px(3840.0, 1080.0), (1920.0, 1080.0));
        assert_eq!(w.from_hero_px(1920.0, 1080.0), (3840.0, 1080.0));
        assert_eq!(w.output_at(3840.0, 1080.0), 0);
        assert_eq!(w.output_at(6000.0, 100.0), 1);
        assert_eq!(w.output_at(10.0, 10.0), 2);
    }

    #[test]
    fn a_backdrop_window_kept_below_is_not_a_collider() {
        let mut w = World::new("DP-1");
        w.update(
            r#"{"screens":[{"n":"DP-1","x":0,"y":0,"w":1920,"h":1080,"s":1}],
                "area":[0,0,1920,1080],
                "wins":[{"id":"{b}","c":"backdrop","p":1,"x":0,"y":0,"w":1920,"h":1080,"k":true,"b":true,"o":"DP-1"},
                        {"id":"{m}","c":"maximized","p":2,"x":0,"y":0,"w":1920,"h":1080,"o":"DP-1"},
                        {"id":"{s}","c":"small-below","p":3,"x":10,"y":10,"w":400,"h":300,"k":true,"o":"DP-1"}]}"#,
        )
        .unwrap();
        let r = w.rects(0);
        assert_eq!(r[0].flags & winflag::COLLIDER_ENABLED, 0);
        assert_ne!(r[1].flags & winflag::COLLIDER_ENABLED, 0, "an ordinary maximized window still collides");
        assert_ne!(r[2].flags & winflag::COLLIDER_ENABLED, 0);
    }

    #[test]
    fn bare_desktop_excludes_windows_and_panels() {
        let w = sample();
        assert!(w.over_bare_desktop(4000.0, 1200.0));
        assert!(!w.over_bare_desktop(2100.0, 200.0), "inside konsole");
        assert!(!w.over_bare_desktop(3000.0, 2130.0), "on the panel");
        assert!(!World::new("DP-1").over_bare_desktop(4000.0, 1200.0), "no bridge data");
    }

    #[test]
    fn rects_are_in_hero_px_with_stack_order() {
        let w = sample();
        let r = w.rects(fnv1a64("{k}"));
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].x_px, r[0].y_px, r[0].w_px, r[0].h_px), (80, 100, 800, 600));
        assert_eq!(r[0].flags, winflag::SUMMON_TARGET);
        assert_eq!((r[1].x_px, r[1].output_id), (-1820, 2));
        assert_eq!(r[1].flags, winflag::COLLIDER_ENABLED | winflag::ACTIVE);
        assert_eq!(r[2].z_order, 2);
    }

    #[test]
    fn origin_is_clamped_into_the_work_area() {
        let w = sample();
        assert_eq!(w.clamp_origin(10.0, 2150.0, 380.0), (380.0, 2112.0 - 380.0));
        assert_eq!(w.clamp_origin(1920.0, 1000.0, 380.0), (1920.0, 1000.0));
    }
}
