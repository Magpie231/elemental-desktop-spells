//! Selection is authoritative in the input loop. A release between two
//! presented frames must select exactly the same sector as a slow drag.
use serde_json::json;
use spell_ipc::{Msg, SPELL_CONFLUENCE, SPELL_FIRE, SPELL_WATER, SPELL_WIND};

#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    down: [f32; 2],
    center: [f32; 2],
    pub hover: Option<u16>,
}

impl Wheel {
    // Match the fixed 1280 x 720 overlay canvas. Leave room for the outer
    // gems at the edges. A stationary press always cancels, even in a corner.
    pub fn open(point: [f32; 2]) -> Self {
        Self {
            center: [point[0].clamp(176., 1104.), point[1].clamp(176., 544.)],
            down: point,
            hover: None,
        }
    }

    pub fn update(&mut self, point: [f32; 2]) -> bool {
        let [x, y] = point;
        let dx = x - self.center[0];
        let dy = y - self.center[1];
        let next = if (x - self.down[0]).hypot(y - self.down[1]) < 9. || dx.hypot(dy) < 42. {
            None
        } else if dx.abs() > dy.abs() {
            Some(if dx > 0. { SPELL_WATER } else { SPELL_CONFLUENCE })
        } else {
            Some(if dy > 0. { SPELL_WIND } else { SPELL_FIRE })
        };
        let changed = next != self.hover;
        self.hover = next;
        changed
    }
    pub fn message(&self, current: u16) -> Msg {
        Msg::Control(json!({"cmd":"spell_wheel", "center":self.center,"current":current,"hover":self.hover}).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cardinal_directions_and_cancellation() {
        let mut w = Wheel::open([640., 360.]);
        for (x, y, expected) in [
            (0., -80., SPELL_FIRE),
            (100., 8., SPELL_WATER),
            (-26., 80., SPELL_WIND),
            (-220., 30., SPELL_CONFLUENCE),
        ] {
            assert!(w.update([640. + x, 360. + y]));
            assert_eq!(w.hover, Some(expected));
            assert!(!w.update([640. + x, 360. + y]));
            assert!(w.update([642., 356.]));
            assert_eq!(w.hover, None);
        }
    }
    #[test]
    fn corners_fit_and_do_not_commit_a_click() {
        for point in [[0., 0.], [1280., 0.], [1280., 720.], [0., 720.]] {
            let mut w = Wheel::open(point);
            assert!(!w.update(point));
            assert!(!w.update([point[0] + 2., point[1] - 3.]));
            let [x, y] = w.center;
            assert!((176.0..=1104.0).contains(&x) && (176.0..=544.0).contains(&y));
            assert!(w.update([x, y + 88.]));
            assert_eq!(w.hover, Some(SPELL_WIND));
            assert!(w.update([x, y]));
            assert_eq!(w.hover, None);
        }
    }
}
