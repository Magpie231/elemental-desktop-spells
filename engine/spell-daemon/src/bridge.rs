//! Session D-Bus: the service the KWin bridge script reports to, loading that
//! script, and the client side of the `kwin-summon-effect` contract
//! (PRODUCTION_BIBLE section 5.2).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use zbus::blocking::{connection, Connection, Proxy};

use crate::Evt;

pub const SERVICE: &str = "org.elementalspells.Daemon";
pub const SCRIPT_NAME: &str = "elemental-spells-bridge";
const SCRIPT_SRC: &str = include_str!("../kwin/spell-bridge.js");

const SUMMON_PATH: &str = "/Effects/ElementalSummon";
const SUMMON_IFACE: &str = "org.elementalspells.KWinSummon1";

pub enum BridgeEvt {
    Cursor(f64, f64),
    Windows(String),
    SummonStarted(String),
    SummonCompleted(String),
}

struct BridgeObj {
    tx: Sender<Evt>,
    cursor_wanted: Arc<AtomicBool>,
}

#[zbus::interface(name = "org.elementalspells.Bridge1")]
impl BridgeObj {
    fn cursor(&self, pos: &str) -> bool {
        if let Some((x, y)) = pos.split_once(',') {
            if let (Ok(x), Ok(y)) = (x.parse(), y.parse()) {
                let _ = self.tx.send(Evt::Bridge(BridgeEvt::Cursor(x, y)));
            }
        }
        self.cursor_wanted.load(Ordering::Relaxed)
    }

    fn windows(&self, json: String) -> bool {
        let _ = self.tx.send(Evt::Bridge(BridgeEvt::Windows(json)));
        self.cursor_wanted.load(Ordering::Relaxed)
    }
}

pub struct Bridge {
    conn: Connection,
    /// Cleared while inhibited so KWin stops reporting cursor motion.
    pub cursor_wanted: Arc<AtomicBool>,
    script_loaded: bool,
}

impl Bridge {
    pub fn connect(tx: Sender<Evt>) -> zbus::Result<Bridge> {
        let cursor_wanted = Arc::new(AtomicBool::new(true));
        let obj = BridgeObj {
            tx: tx.clone(),
            cursor_wanted: cursor_wanted.clone(),
        };
        let conn = connection::Builder::session()?.name(SERVICE)?.serve_at("/Bridge", obj)?.build()?;
        let b = Bridge {
            conn,
            cursor_wanted,
            script_loaded: false,
        };
        b.watch_summon_signals(tx);
        Ok(b)
    }

    /// Write the bridge script to the runtime dir and have KWin run it.
    pub fn load_script(&mut self, hero: &str) -> Result<(), String> {
        let dir = spell_ipc::sock::runtime_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("spell-bridge.js");
        std::fs::write(&path, SCRIPT_SRC.replace("%HERO%", hero)).map_err(|e| e.to_string())?;
        self.unload_script();
        let e = |e: zbus::Error| format!("KWin scripting: {e}");
        let reply = self
            .conn
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.to_string_lossy().as_ref(), SCRIPT_NAME),
            )
            .map_err(e)?;
        let id: i32 = reply.body().deserialize().map_err(e)?;
        if id < 0 {
            return Err("KWin refused to load the bridge script".into());
        }
        self.conn
            .call_method(
                Some("org.kde.KWin"),
                format!("/Scripting/Script{id}").as_str(),
                Some("org.kde.kwin.Script"),
                "run",
                &(),
            )
            .map_err(e)?;
        self.script_loaded = true;
        Ok(())
    }

    pub fn unload_script(&mut self) {
        let _ = self.conn.call_method(
            Some("org.kde.KWin"),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            "unloadScript",
            &(SCRIPT_NAME,),
        );
        self.script_loaded = false;
    }

    /// `GetVersion` of the summon effect, or None when it is not loaded.
    pub fn summon_version(&self) -> Option<u32> {
        let r = self
            .conn
            .call_method(Some("org.kde.KWin"), SUMMON_PATH, Some(SUMMON_IFACE), "GetVersion", &())
            .ok()?;
        r.body().deserialize().ok()
    }

    /// `ArmNextWindowSummon`; false when the effect is missing or declined.
    #[allow(clippy::too_many_arguments)]
    pub fn arm_next_window_summon(&self, class: &str, effect: &str, x: f64, y: f64, duration: f64, ttl: f64, seed: u32) -> bool {
        self.conn
            .call_method(
                Some("org.kde.KWin"),
                SUMMON_PATH,
                Some(SUMMON_IFACE),
                "ArmNextWindowSummon",
                &(class, effect, x, y, duration, ttl, seed),
            )
            .ok()
            .and_then(|r| r.body().deserialize::<bool>().ok())
            .unwrap_or(false)
    }

    fn watch_summon_signals(&self, tx: Sender<Evt>) {
        for (signal, started) in [("SummonStarted", true), ("SummonCompleted", false)] {
            let (conn, tx) = (self.conn.clone(), tx.clone());
            std::thread::Builder::new()
                .name(format!("sig-{signal}"))
                .spawn(move || {
                    let Ok(proxy) = Proxy::new(&conn, "org.kde.KWin", SUMMON_PATH, SUMMON_IFACE) else {
                        return;
                    };
                    let Ok(stream) = proxy.receive_signal(signal) else { return };
                    for msg in stream {
                        // Both signals start with the window UUID.
                        let body = msg.body();
                        let uuid = if started {
                            body.deserialize::<(String, String, f64, f64)>().map(|t| t.0).ok()
                        } else {
                            body.deserialize::<(String, String)>().map(|t| t.0).ok()
                        };
                        if let Some(u) = uuid {
                            let ev = if started {
                                BridgeEvt::SummonStarted(u)
                            } else {
                                BridgeEvt::SummonCompleted(u)
                            };
                            if tx.send(Evt::Bridge(ev)).is_err() {
                                return;
                            }
                        }
                    }
                })
                .ok();
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        if self.script_loaded {
            self.unload_script();
        }
    }
}
