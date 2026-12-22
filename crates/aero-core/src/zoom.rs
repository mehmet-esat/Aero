//! Page zoom steps, the same ones Chrome uses.

const STEPS: [u32; 17] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

/// The percentage after one step; stops at both ends.
pub fn zoom_step(percent: u32, z: Zoom) -> u32 {
    match z {
        Zoom::In => STEPS.iter().copied().find(|s| *s > percent).unwrap_or(500),
        Zoom::Out => STEPS.iter().rev().copied().find(|s| *s < percent).unwrap_or(25),
        Zoom::Reset => 100,
    }
}

/// Chromium's zoom level: each whole step multiplies the size by 1.2.
pub fn zoom_level(percent: u32) -> f64 {
    (percent.clamp(25, 500) as f64 / 100.0).ln() / 1.2f64.ln()
}
