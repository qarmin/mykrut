//! The plain wheel over a control that does not scroll. zelazo reports it as a zoom (`Element::wheel_zooms`): a node
//! whose content fits hears no scroll events.

/// What one notch of the wheel adds to the binary logarithm of the zoom; touchpads send small parts of it.
const NOTCH: f32 = 0.1;
/// Float sums of ten small parts must still count as a whole notch.
const SLACK: f32 = 0.001;
const MAX_NOTCHES: f32 = 8.0;

/// Sums the parts of a notch until they make a whole one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    part: f32,
}

impl Wheel {
    /// Whole notches turned by a zoom step of `scale`: positive away from the user.
    pub fn turn(&mut self, scale: f32) -> i32 {
        let turned = scale.log2();
        if !turned.is_finite() {
            return 0;
        }
        if self.part * turned < 0.0 {
            self.part = 0.0;
        }
        self.part += turned;
        let notches = ((self.part.abs() + SLACK) / NOTCH).floor() * self.part.signum();
        self.part -= notches * NOTCH;
        notches.clamp(-MAX_NOTCHES, MAX_NOTCHES) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_notches_come_out_and_parts_wait_until_the_direction_turns() {
        let mut wheel = Wheel::default();
        let notches = |n: f32| (n * NOTCH).exp2();
        assert_eq!(wheel.turn(notches(1.0)), 1);
        assert_eq!(wheel.turn(notches(-2.0)), -2);
        assert_eq!(wheel.turn(notches(0.6)), 0);
        assert_eq!(wheel.turn(notches(0.6)), 1);
        assert_eq!(wheel.turn(notches(-0.9)), 0);
        assert_eq!(wheel.turn(notches(-0.2)), -1);
        assert_eq!(wheel.turn(0.0), 0);
    }
}
