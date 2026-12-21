/// A rectangle in physical (device) pixels, as CEF and Win32 expect.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PhysRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Converts a logical rectangle to physical pixels. Position is floored and size
/// is ceiled so the web view always covers its whole slot without a seam.
pub fn logical_to_physical(x: f32, y: f32, w: f32, h: f32, scale: f64) -> PhysRect {
    let s = scale;
    PhysRect {
        x: (x as f64 * s).floor() as i32,
        y: (y as f64 * s).floor() as i32,
        w: (w.max(0.0) as f64 * s).ceil() as i32,
        h: (h.max(0.0) as f64 * s).ceil() as i32,
    }
}
