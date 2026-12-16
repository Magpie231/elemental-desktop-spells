//! Optional compositor feedback. A successful vkQueuePresentKHR only queues a
//! buffer. wp_presentation tells us which surface commits reached an output.
use super::State;
use smithay_client_toolkit::reexports::protocols::wp::presentation_time::client::{
    wp_presentation::{self, WpPresentation},
    wp_presentation_feedback::{Event, WpPresentationFeedback},
};
use std::fs::File;
use std::io::Write;
use wayland_client::{Connection, Dispatch, QueueHandle};

pub(super) struct Timing {
    pub protocol: WpPresentation,
    pub stream: Option<File>,
    pub last: Option<(u64, u64)>,
    pub lag: u64,
    pub clock: Option<u32>,
}

pub(super) struct Frame {
    pub number: u64,
    pub begin: u64,
    pub spell: i32,
    pub half: bool,
    pub hz: u32,
}

impl Dispatch<WpPresentation, ()> for State {
    fn event(s: &mut Self, _: &WpPresentation, event: wp_presentation::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let (Some(log), wp_presentation::Event::ClockId { clk_id }) = (&mut s.timing, event) {
            log.clock = Some(clk_id);
        }
    }
}

impl Dispatch<WpPresentationFeedback, Frame> for State {
    fn event(s: &mut Self, _: &WpPresentationFeedback, event: Event, frame: &Frame, _: &Connection, _: &QueueHandle<Self>) {
        let Some(log) = s.timing.as_mut() else { return };
        let (ns, interval, result) = match event {
            Event::Presented {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
                refresh,
                ..
            } => {
                let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
                (seconds * 1_000_000_000 + u64::from(tv_nsec), refresh, "presented")
            }
            Event::Discarded => (0, 0, "discarded"),
            _ => return,
        };
        let clock = log.clock.map(i64::from).unwrap_or(-1);
        if ns != 0 && interval > 0 && clock == i64::from(libc::CLOCK_MONOTONIC) && log.last.is_none_or(|(before, _)| ns > before) {
            log.last = Some((ns, interval as u64));
            log.lag = ns.saturating_sub(frame.begin);
        }
        let Some(stream) = log.stream.as_mut() else { return };
        let _ = writeln!(
            stream,
            "{},{},{},{},{result},{ns},{interval},{clock},{}",
            frame.number,
            frame.spell,
            u8::from(frame.half),
            frame.begin,
            frame.hz
        );
    }
}

impl super::Wl {
    pub fn latest_feedback(&self) -> Option<(u64, u64)> {
        self.state.timing.as_ref()?.last
    }
    pub fn presentation_lag(&self, now: u64) -> Option<u64> {
        let timing = self.state.timing.as_ref()?;
        let (stamp, _) = timing.last?;
        (now.abs_diff(stamp) <= 125_000_000).then_some(timing.lag)
    }
    pub fn feedback(&self, number: u64, spell: i32, half: bool, begin: u64, hz: u32) {
        if let (Some(log), Some(layer)) = (&self.state.timing, &self.layer) {
            use smithay_client_toolkit::shell::WaylandSurface;
            log.protocol.feedback(
                layer.wl_surface(),
                &self.qh,
                Frame {
                    number,
                    begin,
                    spell,
                    half,
                    hz,
                },
            );
        }
    }
}
