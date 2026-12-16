//! Wire format shared by `spell-daemon`, `spell-overlay` and the tools.
//!
//! Every struct here is the C layout frozen in `docs/PRODUCTION_BIBLE.md`
//! section 5.1. Sizes are asserted at compile time; do not reorder fields.

use bytemuck::{Pod, Zeroable};

pub mod firepath;
pub mod sock;
pub mod windpath;

pub const MAGIC: u32 = 0x5350_454C; // "SPEL"
pub const VERSION: u16 = 1;
pub const MAX_WINDOW_RECTS: usize = 128;
/// Largest datagram either side will send (header + ControlJson body).
pub const MAX_MSG: usize = 64 * 1024;

pub const MSG_POINTER_SAMPLE: u16 = 1;
pub const MSG_WINDOW_LIST: u16 = 2;
pub const MSG_SPELL_EVENT: u16 = 3;
pub const MSG_INHIBITOR_STATE: u16 = 4;
pub const MSG_CONTROL_JSON: u16 = 5;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct MsgHeader {
    pub magic: u32,
    pub version: u16,
    pub msg_type: u16,
    pub payload_len: u32,
    pub seq: u32,
}

pub mod buttons {
    pub const LMB: u32 = 1 << 0;
    pub const RMB: u32 = 1 << 1;
    pub const MMB: u32 = 1 << 2;
    pub const SIDE_BACK: u32 = 1 << 3;
    pub const SIDE_FWD: u32 = 1 << 4;
}

pub mod ctx {
    pub const OVER_BARE_DESKTOP: u32 = 1 << 0;
    pub const CHORD_ACTIVE: u32 = 1 << 1;
    pub const CHANNELING: u32 = 1 << 2;
    pub const REPLAY_SYNTHETIC: u32 = 1 << 3;
}

/// The C struct has 52 bytes of fields and 8-byte alignment, so it is 56 bytes
/// on the wire. The tail padding is spelled out to keep the type `Pod`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct PointerSamplePayload {
    pub timestamp_ns: u64,
    pub x_px: f32,
    pub y_px: f32,
    pub vx_px_s: f32,
    pub vy_px_s: f32,
    pub ax_px_s2: f32,
    pub ay_px_s2: f32,
    pub jerk_px_s3: f32,
    pub curl_rad_s: f32,
    pub buttons_mask: u32,
    pub context_flags: u32,
    pub output_id: u8,
    pub reserved: [u8; 3],
    pub tail_pad: u32,
}

pub mod winflag {
    pub const ACTIVE: u32 = 1 << 0;
    pub const FULLSCREEN: u32 = 1 << 1;
    pub const MINIMIZED: u32 = 1 << 2;
    pub const COLLIDER_ENABLED: u32 = 1 << 3;
    pub const SUMMON_TARGET: u32 = 1 << 4;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct WindowRect {
    pub window_hash: u64,
    pub x_px: i32,
    pub y_px: i32,
    pub w_px: i32,
    pub h_px: i32,
    pub flags: u32,
    pub z_order: u16,
    pub output_id: u8,
    pub reserved: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct WindowListHeader {
    pub timestamp_ns: u64,
    pub count: u32,
    pub reserved: u32,
}

pub mod phase {
    pub const TRACE_PREVIEW: u8 = 0;
    pub const CAST_ONSET: u8 = 1;
    pub const SUSTAIN: u8 = 2;
    pub const PORTAL_TEAR: u8 = 3;
    pub const IMPACT: u8 = 4;
    pub const DECAY: u8 = 5;
    pub const CANCEL: u8 = 6;

    pub fn name(p: u8) -> &'static str {
        match p {
            0 => "TracePreview",
            1 => "CastOnset",
            2 => "Sustain",
            3 => "PortalTear",
            4 => "Impact",
            5 => "Decay",
            6 => "Cancel",
            _ => "?",
        }
    }
}

pub const SPELL_KONSOLE_SUMMON: u16 = 0;
pub const SPELL_FIRE: u16 = 1;
pub const SPELL_WIND: u16 = 2;
pub const SPELL_WATER: u16 = 3;
pub const SPELL_CONFLUENCE: u16 = 4;

/// Asset directory of each spell, indexed by `spell_id`.
pub const SPELL_DIRS: [&str; 5] = ["00_konsole_summon", "01_fire", "02_wind_smoke", "03_water_refraction", "04_confluence"];

/// `spell_id` for an asset directory name or a bare number.
pub fn spell_from_name(name: &str) -> Option<u16> {
    SPELL_DIRS
        .iter()
        .position(|d| *d == name)
        .map(|i| i as u16)
        .or_else(|| name.parse::<u16>().ok().filter(|i| (*i as usize) < SPELL_DIRS.len()))
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SpellEventPayload {
    pub event_id: u64,
    pub timestamp_ns: u64,
    pub target_window_hash: u64,
    pub spell_id: u16,
    pub phase: u8,
    pub output_id: u8,
    pub seed: u32,
    pub origin_x_px: f32,
    pub origin_y_px: f32,
    pub bbox_w_px: f32,
    pub bbox_h_px: f32,
    pub intensity: f32,
    pub duration_sec: f32,
    pub param0: f32,
    pub param1: f32,
}

pub mod inhibit {
    pub const KWIN_FULLSCREEN: u32 = 1 << 0;
    pub const GAMESCOPE: u32 = 1 << 1;
    pub const STEAM_APP: u32 = 1 << 2;
    pub const VULKAN_DIRECT: u32 = 1 << 3;
    pub const MANUAL_PAUSE: u32 = 1 << 4;

    pub fn describe(flags: u32) -> String {
        let names = [
            (KWIN_FULLSCREEN, "kwin_fullscreen"),
            (GAMESCOPE, "gamescope"),
            (STEAM_APP, "steam_app"),
            (VULKAN_DIRECT, "vulkan_direct"),
            (MANUAL_PAUSE, "manual_pause"),
        ];
        let v: Vec<&str> = names.iter().filter(|(b, _)| flags & b != 0).map(|(_, n)| *n).collect();
        if v.is_empty() {
            "none".into()
        } else {
            v.join("|")
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct InhibitorStatePayload {
    pub timestamp_ns: u64,
    pub inhibited: u8,
    pub reserved: [u8; 3],
    pub reason_flags: u32,
}

const _: () = {
    assert!(std::mem::size_of::<MsgHeader>() == 16);
    assert!(std::mem::size_of::<PointerSamplePayload>() == 56);
    assert!(std::mem::size_of::<WindowRect>() == 32);
    assert!(std::mem::size_of::<WindowListHeader>() == 16);
    assert!(std::mem::size_of::<SpellEventPayload>() == 64);
    assert!(std::mem::size_of::<InhibitorStatePayload>() == 16);
};

/// A decoded message. The wire is little-endian; so is every supported host.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Pointer(PointerSamplePayload),
    Windows { timestamp_ns: u64, rects: Vec<WindowRect> },
    Event(SpellEventPayload),
    Inhibitor(InhibitorStatePayload),
    Control(String),
}

impl Msg {
    pub fn msg_type(&self) -> u16 {
        match self {
            Msg::Pointer(_) => MSG_POINTER_SAMPLE,
            Msg::Windows { .. } => MSG_WINDOW_LIST,
            Msg::Event(_) => MSG_SPELL_EVENT,
            Msg::Inhibitor(_) => MSG_INHIBITOR_STATE,
            Msg::Control(_) => MSG_CONTROL_JSON,
        }
    }

    /// Serialise to one datagram: header followed by the payload.
    pub fn encode(&self, seq: u32) -> Vec<u8> {
        let mut body: Vec<u8> = Vec::with_capacity(64);
        match self {
            Msg::Pointer(p) => body.extend_from_slice(bytemuck::bytes_of(p)),
            Msg::Windows { timestamp_ns, rects } => {
                let n = rects.len().min(MAX_WINDOW_RECTS);
                let h = WindowListHeader {
                    timestamp_ns: *timestamp_ns,
                    count: n as u32,
                    reserved: 0,
                };
                body.extend_from_slice(bytemuck::bytes_of(&h));
                body.extend_from_slice(bytemuck::cast_slice(&rects[..n]));
            }
            Msg::Event(e) => body.extend_from_slice(bytemuck::bytes_of(e)),
            Msg::Inhibitor(i) => body.extend_from_slice(bytemuck::bytes_of(i)),
            Msg::Control(s) => body.extend_from_slice(s.as_bytes()),
        }
        let h = MsgHeader {
            magic: MAGIC,
            version: VERSION,
            msg_type: self.msg_type(),
            payload_len: body.len() as u32,
            seq,
        };
        let mut out = Vec::with_capacity(16 + body.len());
        out.extend_from_slice(bytemuck::bytes_of(&h));
        out.extend_from_slice(&body);
        out
    }

    /// Parse one datagram. Returns the header sequence number with the message.
    pub fn decode(buf: &[u8]) -> Result<(u32, Msg), DecodeError> {
        if buf.len() < 16 {
            return Err(DecodeError::Short);
        }
        let h: MsgHeader = bytemuck::pod_read_unaligned(&buf[..16]);
        if h.magic != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        if h.version != VERSION {
            return Err(DecodeError::BadVersion(h.version));
        }
        let body = &buf[16..];
        if body.len() != h.payload_len as usize {
            return Err(DecodeError::BadLength);
        }
        fn fixed<T: Pod>(b: &[u8]) -> Result<T, DecodeError> {
            if b.len() != std::mem::size_of::<T>() {
                return Err(DecodeError::BadLength);
            }
            Ok(bytemuck::pod_read_unaligned(b))
        }
        let m = match h.msg_type {
            MSG_POINTER_SAMPLE => Msg::Pointer(fixed(body)?),
            MSG_WINDOW_LIST => {
                if body.len() < 16 {
                    return Err(DecodeError::BadLength);
                }
                let wh: WindowListHeader = bytemuck::pod_read_unaligned(&body[..16]);
                let n = wh.count as usize;
                if n > MAX_WINDOW_RECTS || body.len() != 16 + n * 32 {
                    return Err(DecodeError::BadLength);
                }
                let rects = body[16..].chunks_exact(32).map(bytemuck::pod_read_unaligned).collect();
                Msg::Windows {
                    timestamp_ns: wh.timestamp_ns,
                    rects,
                }
            }
            MSG_SPELL_EVENT => Msg::Event(fixed(body)?),
            MSG_INHIBITOR_STATE => Msg::Inhibitor(fixed(body)?),
            MSG_CONTROL_JSON => Msg::Control(String::from_utf8(body.to_vec()).map_err(|_| DecodeError::BadUtf8)?),
            t => return Err(DecodeError::UnknownType(t)),
        };
        Ok((h.seq, m))
    }
}

#[derive(Debug, PartialEq)]
pub enum DecodeError {
    Short,
    BadMagic,
    BadVersion(u16),
    BadLength,
    BadUtf8,
    UnknownType(u16),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for DecodeError {}

/// FNV-1a 64-bit, used for `window_hash` over the KWin internalId UUID string.
pub fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// `CLOCK_MONOTONIC` in nanoseconds, the time base of every payload.
pub fn now_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_bytes_are_little_endian_spel() {
        let b = Msg::Control("{}".into()).encode(7);
        assert_eq!(&b[..4], &[0x4C, 0x45, 0x50, 0x53]);
        assert_eq!(u16::from_le_bytes([b[4], b[5]]), 1);
        assert_eq!(u16::from_le_bytes([b[6], b[7]]), 5);
        assert_eq!(u32::from_le_bytes([b[8], b[9], b[10], b[11]]), 2);
        assert_eq!(u32::from_le_bytes([b[12], b[13], b[14], b[15]]), 7);
    }

    #[test]
    fn field_offsets_match_the_c_layout() {
        use std::mem::offset_of;
        assert_eq!(offset_of!(PointerSamplePayload, buttons_mask), 40);
        assert_eq!(offset_of!(PointerSamplePayload, output_id), 48);
        assert_eq!(offset_of!(WindowRect, flags), 24);
        assert_eq!(offset_of!(WindowRect, z_order), 28);
        assert_eq!(offset_of!(SpellEventPayload, spell_id), 24);
        assert_eq!(offset_of!(SpellEventPayload, phase), 26);
        assert_eq!(offset_of!(SpellEventPayload, seed), 28);
        assert_eq!(offset_of!(SpellEventPayload, param1), 60);
        assert_eq!(offset_of!(InhibitorStatePayload, reason_flags), 12);
    }

    #[test]
    fn every_message_round_trips() {
        let msgs = vec![
            Msg::Pointer(PointerSamplePayload {
                timestamp_ns: 9,
                x_px: 1.5,
                output_id: 2,
                ..Default::default()
            }),
            Msg::Windows {
                timestamp_ns: 3,
                rects: vec![
                    WindowRect {
                        window_hash: fnv1a64("{a}"),
                        w_px: 10,
                        z_order: 4,
                        ..Default::default()
                    };
                    3
                ],
            },
            Msg::Event(SpellEventPayload {
                event_id: 1,
                phase: phase::PORTAL_TEAR,
                seed: 4201,
                ..Default::default()
            }),
            Msg::Inhibitor(InhibitorStatePayload {
                inhibited: 1,
                reason_flags: 5,
                ..Default::default()
            }),
            Msg::Control(r#"{"cmd":"reload_assets"}"#.into()),
        ];
        for (i, m) in msgs.iter().enumerate() {
            let (seq, back) = Msg::decode(&m.encode(i as u32)).unwrap();
            assert_eq!(seq, i as u32);
            assert_eq!(&back, m);
        }
    }

    #[test]
    fn malformed_datagrams_are_rejected() {
        let mut b = Msg::Inhibitor(Default::default()).encode(0);
        assert_eq!(Msg::decode(&b[..10]), Err(DecodeError::Short));
        b.push(0);
        assert_eq!(Msg::decode(&b), Err(DecodeError::BadLength));
        b.pop();
        b[0] = 0;
        assert_eq!(Msg::decode(&b), Err(DecodeError::BadMagic));
    }

    #[test]
    fn fnv_matches_reference_vectors() {
        assert_eq!(fnv1a64(""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64("a"), 0xaf63dc4c8601ec8c);
    }
}
