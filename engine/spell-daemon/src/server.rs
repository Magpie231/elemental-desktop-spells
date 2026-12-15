//! IPC listener: accepts overlay and tool connections on the seqpacket
//! socket and forwards what they send to the main loop.

use std::sync::mpsc::Sender;

use spell_ipc::sock::Listener;

use crate::Evt;

pub fn run(listener: Listener, tx: Sender<Evt>) {
    let mut next_id = 1u32;
    loop {
        let conn = match listener.accept() {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("spell-daemon: accept failed: {e}");
                return;
            }
        };
        let id = next_id;
        next_id += 1;
        let Ok(writer) = conn.try_clone() else { continue };
        if tx.send(Evt::NewClient(id, writer)).is_err() {
            return;
        }
        let tx = tx.clone();
        std::thread::Builder::new()
            .name(format!("client-{id}"))
            .spawn(move || {
                loop {
                    match conn.recv() {
                        Ok(Some(m)) => {
                            if tx.send(Evt::Client(id, m)).is_err() {
                                return;
                            }
                        }
                        // A malformed datagram is dropped; the connection stays.
                        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => continue,
                        _ => break,
                    }
                }
                let _ = tx.send(Evt::ClientGone(id));
            })
            .ok();
    }
}
