//! Page zoom steps. Chrome's own grow to 25 and 50 points, which jumps under the wheel;
//! here every step is ten points.

const MIN: u32 = 25;
const MAX: u32 = 500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

/// The percentage after one step: the next multiple of ten. Stops at both ends.
pub fn zoom_step(percent: u32, z: Zoom) -> u32 {
    match z {
        Zoom::In => (percent / 10 + 1) * 10,
        Zoom::Out => percent.saturating_sub(1) / 10 * 10,
        Zoom::Reset => 100,
    }
    .clamp(MIN, MAX)
}

/// Chromium's zoom level: each whole step multiplies the size by 1.2.
pub fn zoom_level(percent: u32) -> f64 {
    (percent.clamp(MIN, MAX) as f64 / 100.0).ln() / 1.2f64.ln()
}

/// Counts whole notches of a mouse wheel; finer wheels report parts of one.
#[derive(Default)]
pub struct Wheel {
    /// Turned since the last step; below zero when that step came early.
    rest: f64,
    up: bool,
}

impl Wheel {
    /// Steps to take after the wheel turned this far. Up is positive.
    pub fn turn(&mut self, notches: f64) -> i32 {
        // The number comes from the page's process.
        if !notches.is_finite() {
            return 0;
        }
        // Turning back starts anew.
        if notches != 0.0 && self.up != (notches > 0.0) {
            *self = Wheel { rest: 0.0, up: notches > 0.0 };
        }
        let all = self.rest + notches.clamp(-5.0, 5.0);
        // Half a notch is enough, as in Chromium; the page rounds, so a little may be missing.
        let steps = (all + 0.02f64.copysign(notches)).round();
        self.rest = all - steps;
        steps as i32
    }
}
