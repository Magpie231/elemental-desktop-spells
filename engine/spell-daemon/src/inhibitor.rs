//! Fullscreen 3D / game inhibitor rules (PRODUCTION_BIBLE section 5.3).

use spell_ipc::inhibit;

use crate::world::World;

/// Window classes that are never a reason to inhibit.
const OWN_CLASSES: &[&str] = &["spell-overlay", "plasmashell"];

/// Environment variables that mark a process as a game or a game launcher
/// child, used for the borderless-fullscreen (direct scanout candidate) rule.
const GAME_ENV: &[&str] = &[
    "SteamAppId=",
    "SteamGameId=",
    "STEAM_COMPAT_DATA_PATH=",
    "WINEPREFIX=",
    "GAMEMODERUNEXEC=",
    "MANGOHUD=",
    "LUTRIS_GAME_UUID=",
    "GAMESCOPE_WAYLAND_DISPLAY=",
];

/// What `/proc/<pid>/environ` says about a process.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ProcInfo {
    /// `SteamAppId` is set and non-zero.
    pub steam_app: bool,
    pub game_env: bool,
}

pub fn proc_info_from_environ(environ: &[u8]) -> ProcInfo {
    let mut p = ProcInfo::default();
    for var in environ.split(|b| *b == 0) {
        let Ok(s) = std::str::from_utf8(var) else { continue };
        if let Some(v) = s.strip_prefix("SteamAppId=") {
            p.steam_app |= !v.is_empty() && v != "0";
        }
        p.game_env |= GAME_ENV.iter().any(|g| s.starts_with(g));
    }
    p
}

pub fn proc_info(pid: u32) -> ProcInfo {
    if pid == 0 {
        return ProcInfo::default();
    }
    std::fs::read(format!("/proc/{pid}/environ"))
        .map(|e| proc_info_from_environ(&e))
        .unwrap_or_default()
}

/// Reason flags for the current world. `info` is looked up only for the
/// active window, and only when that window changes.
pub fn evaluate(world: &World, info: impl Fn(u32) -> ProcInfo, manual_pause: bool) -> u32 {
    let mut flags = if manual_pause { inhibit::MANUAL_PAUSE } else { 0 };
    let Some(w) = world.active() else { return flags };
    if OWN_CLASSES.contains(&w.class.as_str()) {
        return flags;
    }
    if w.fullscreen {
        flags |= inhibit::KWIN_FULLSCREEN;
    }
    let covers = world.covers_output(w);
    if w.class == "gamescope" || w.class.starts_with("gamescope") {
        flags |= inhibit::GAMESCOPE;
    }
    let is_steam_class = w.class.starts_with("steam_app_");
    if is_steam_class || w.fullscreen || covers {
        let p = info(w.pid);
        if is_steam_class || (p.steam_app && (w.fullscreen || covers)) {
            flags |= inhibit::STEAM_APP;
        }
        // KWin does not tell clients whether a surface is on direct scanout.
        // The closest observable is a borderless window from a game process
        // that covers its whole output without the fullscreen state set.
        if covers && !w.fullscreen && w.no_border && p.game_env {
            flags |= inhibit::VULKAN_DIRECT;
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(active: &str) -> World {
        let mut w = World::new("DP-1");
        w.update(&format!(
            r#"{{"screens":[{{"n":"DP-1","x":1920,"y":0,"w":3840,"h":2160,"s":1}}],"wins":[
                {{"id":"{{d}}","c":"org.kde.dolphin","p":5,"x":2000,"y":50,"w":800,"h":600,"o":"DP-1"}},{active}]}}"#
        ))
        .unwrap();
        w
    }
    const NONE: fn(u32) -> ProcInfo = |_| ProcInfo::default();

    #[test]
    fn normal_desktop_is_not_inhibited() {
        let w = world(r#"{"id":"{a}","c":"firefox-esr","p":7,"x":1920,"y":0,"w":3840,"h":2112,"a":true,"o":"DP-1"}"#);
        assert_eq!(evaluate(&w, NONE, false), 0);
    }

    #[test]
    fn fullscreen_active_window_inhibits_and_alt_tab_clears() {
        let fs = r#"{"id":"{a}","c":"mpv","p":7,"x":1920,"y":0,"w":3840,"h":2160,"f":true,"a":true,"o":"DP-1"}"#;
        assert_eq!(evaluate(&world(fs), NONE, false), inhibit::KWIN_FULLSCREEN);
        // Same fullscreen window, but focus has moved to another window.
        let unfocused = fs.replace(r#""a":true,"#, "");
        assert_eq!(evaluate(&world(&unfocused), NONE, false), 0);
    }

    #[test]
    fn steam_and_gamescope_windows() {
        let steam = r#"{"id":"{a}","c":"steam_app_209650","p":7,"x":2000,"y":0,"w":1280,"h":720,"a":true,"o":"DP-1"}"#;
        assert_eq!(evaluate(&world(steam), NONE, false), inhibit::STEAM_APP);
        let gs = r#"{"id":"{a}","c":"gamescope","p":7,"x":1920,"y":0,"w":3840,"h":2160,"f":true,"a":true,"o":"DP-1"}"#;
        assert_eq!(evaluate(&world(gs), NONE, false), inhibit::KWIN_FULLSCREEN | inhibit::GAMESCOPE);
        // A native game launched by Steam has an ordinary class but SteamAppId in its environment.
        let native = r#"{"id":"{a}","c":"factorio","p":7,"x":1920,"y":0,"w":3840,"h":2160,"f":true,"a":true,"o":"DP-1"}"#;
        let info = |_| proc_info_from_environ(b"HOME=/x\0SteamAppId=427520\0");
        assert_eq!(evaluate(&world(native), info, false), inhibit::KWIN_FULLSCREEN | inhibit::STEAM_APP);
    }

    #[test]
    fn borderless_game_window_counts_as_direct_scanout_candidate() {
        let bl = r#"{"id":"{a}","c":"game.exe","p":7,"x":1920,"y":0,"w":3840,"h":2160,"b":true,"a":true,"o":"DP-1"}"#;
        let wine = |_| proc_info_from_environ(b"WINEPREFIX=/home/x/pfx\0");
        assert_eq!(evaluate(&world(bl), wine, false), inhibit::VULKAN_DIRECT);
        // The same geometry from an ordinary app (a maximised browser on a panel-less output) is not.
        assert_eq!(evaluate(&world(bl), NONE, false), 0);
    }

    #[test]
    fn manual_pause_and_own_windows() {
        let own = r#"{"id":"{a}","c":"plasmashell","p":7,"x":1920,"y":0,"w":3840,"h":2160,"f":true,"a":true,"o":"DP-1"}"#;
        assert_eq!(evaluate(&world(own), NONE, false), 0);
        assert_eq!(evaluate(&world(own), NONE, true), inhibit::MANUAL_PAUSE);
    }

    #[test]
    fn steam_app_id_zero_is_not_a_game() {
        assert!(!proc_info_from_environ(b"SteamAppId=0\0").steam_app);
        assert!(proc_info_from_environ(b"SteamAppId=0\0").game_env);
    }
}
