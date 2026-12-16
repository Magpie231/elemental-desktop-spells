//! A scRGB surface can be supported on an SDR display. Read the selected
//! output's image description at wake-up. Mesa owns surface color management.
use super::{State, Wl};
pub(super) use smithay_client_toolkit::reexports::protocols::wp::color_management::v1::client::wp_color_manager_v1::WpColorManagerV1;
use smithay_client_toolkit::reexports::protocols::wp::color_management::v1::client::{
    wp_color_management_output_v1::WpColorManagementOutputV1,
    wp_image_description_info_v1::{self as info, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self as description, WpImageDescriptionV1},
};
use std::sync::{Arc, Mutex};
use wayland_client::{Connection, Dispatch, QueueHandle};

wayland_client::delegate_noop!(State: ignore WpColorManagerV1);
wayland_client::delegate_noop!(State: ignore WpColorManagementOutputV1);

#[derive(Clone, Copy, Default)]
pub struct Luminance {
    pub target: Option<u32>,
    pub reference: Option<u32>,
}

impl Luminance {
    // Only choose the SDR shoulder on positive evidence. An ICC-only
    // description, a failed request or a missing extension keeps scRGB.
    pub fn use_sdr(self, white: f32) -> bool {
        self.target.is_some_and(|n| n > 0 && n as f32 <= white.max(self.reference.unwrap_or(0) as f32))
    }
}

#[derive(Default)]
struct Reading {
    value: Luminance,
    complete: bool,
}

// A delayed reply belongs to its request, even after an output switch.
type Sample = Arc<Mutex<Reading>>;

impl Wl {
    pub fn luminance(&mut self) -> Result<Luminance, String> {
        let (Some(manager), Some((output, _))) = (&self.color_manager, self.hero_output()) else {
            return Ok(Luminance::default());
        };
        let sample = Sample::default();
        let probe = manager.get_output(&output, &self.qh, ());
        probe.get_image_description(&self.qh, sample.clone());
        probe.destroy();
        // One exchange for the description and one for its information.
        // No waits or metadata changes occur between frames of a cast.
        for _ in 0..2 {
            self.queue.roundtrip(&mut self.state).map_err(|e| format!("Wayland color: {e}"))?;
        }
        let reading = sample.lock().unwrap();
        Ok(if reading.complete { reading.value } else { Luminance::default() })
    }
}

impl Dispatch<WpImageDescriptionV1, Sample> for State {
    fn event(_: &mut Self, image: &WpImageDescriptionV1, event: description::Event, sample: &Sample, _: &Connection, qh: &QueueHandle<Self>) {
        // The manager is bound at version 1. Only Ready permits this request.
        if matches!(event, description::Event::Ready { .. }) {
            image.get_information(qh, sample.clone());
        }
        image.destroy();
    }
}

impl Dispatch<WpImageDescriptionInfoV1, Sample> for State {
    fn event(_: &mut Self, _: &WpImageDescriptionInfoV1, event: info::Event, sample: &Sample, _: &Connection, _: &QueueHandle<Self>) {
        let mut reading = sample.lock().unwrap();
        match event {
            info::Event::Luminances { reference_lum, .. } => reading.value.reference = Some(reference_lum),
            info::Event::TargetLuminance { max_lum, .. } => reading.value.target = Some(max_lum),
            info::Event::Done => reading.complete = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Luminance;

    #[test]
    fn preserves_highlights_with_little_or_no_headroom() {
        for (target, reference) in [(80, 80), (200, 63), (203, 80), (260, 260)] {
            assert!(Luminance {
                target: Some(target),
                reference: Some(reference)
            }
            .use_sdr(203.0));
        }
    }

    #[test]
    fn preserves_scrgb_for_hdr_and_unknown_outputs() {
        for target in [None, Some(0), Some(500), Some(2000)] {
            assert!(!Luminance { target, reference: Some(64) }.use_sdr(203.0));
        }
        assert!(!Luminance {
            target: Some(200),
            reference: Some(64)
        }
        .use_sdr(100.0));
    }
}
