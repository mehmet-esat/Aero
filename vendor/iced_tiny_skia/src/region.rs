//! Aero: everything here writes straight into the pixels of a region. Upstream
//! goes through paths and a mask as large as the window, which makes a changed
//! button as expensive as a new window.
//!
//! Pixels are premultiplied BGRA, as `u32` with alpha on top.
use crate::core::Rectangle;

/// Whole pixels: from `x0`, `y0` up to but without `x1`, `y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

/// Tooltips are drawn into an endless rectangle, and iced's scaling turns
/// endless into "not a number"; as a pixel that would be 0 and hide everything.
fn end(v: f32) -> i32 {
    if v.is_nan() { i32::MAX } else { v as i32 }
}

impl Region {
    /// The pixels whose centers are inside.
    pub fn inside(r: Rectangle) -> Self {
        Self {
            x0: r.x.round() as i32,
            y0: r.y.round() as i32,
            x1: end((r.x + r.width).round()),
            y1: end((r.y + r.height).round()),
        }
    }

    /// Every pixel that is touched.
    pub fn around(r: Rectangle) -> Self {
        Self {
            x0: r.x.floor() as i32,
            y0: r.y.floor() as i32,
            x1: end((r.x + r.width).ceil()),
            y1: end((r.y + r.height).ceil()),
        }
    }

    pub fn and(self, o: Self) -> Option<Self> {
        let r = Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        };
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    }

    pub fn union(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn area(self) -> i64 {
        i64::from(self.x1 - self.x0) * i64::from(self.y1 - self.y0)
    }
}

/// A picture in memory, or the window itself.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: i32,
    pub height: i32,
}

impl Canvas<'_> {
    pub fn all(&self) -> Region {
        Region { x0: 0, y0: 0, x1: self.width, y1: self.height }
    }

    /// Does the same work on each row of a region that lies inside. A large one
    /// is shared among threads: a picture as large as the window that fades in
    /// is painted anew for every frame.
    fn each_row(&mut self, at: Region, work: impl Fn(i32, &mut [u32]) + Sync) {
        let width = self.width as usize;
        let rows =
            &mut self.pixels[at.y0 as usize * width..at.y1 as usize * width];
        let band = |first: i32, rows: &mut [u32]| {
            for (y, row) in (first..).zip(rows.chunks_exact_mut(width)) {
                work(y, &mut row[at.x0 as usize..at.x1 as usize]);
            }
        };
        if at.area() < LARGE {
            return band(at.y0, rows);
        }
        let high = ((at.y1 - at.y0) as usize).div_ceil(threads());
        std::thread::scope(|all| {
            let mut bands = (at.y0..).step_by(high).zip(rows.chunks_mut(high * width));
            let own = bands.next();
            for (first, rows) in bands {
                let _ = all.spawn(move || band(first, rows));
            }
            if let Some((first, rows)) = own {
                band(first, rows);
            }
        });
    }
}

/// From so many pixels on, threads are worth starting.
const LARGE: i64 = 400_000;

/// A page or a game beside us needs the processor, too.
fn threads() -> usize {
    static ALL: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
        std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4))
    });
    *ALL
}

/// All four bytes times `a` / 255.
#[inline(always)]
pub fn scale(c: u32, a: u32) -> u32 {
    let half = 0x0080_0080;
    let low = 0x00FF_00FF;
    let rb = (c & low) * a + half;
    let rb = ((rb + ((rb >> 8) & low)) >> 8) & low;
    let ag = ((c >> 8) & low) * a + half;
    let ag = (ag + ((ag >> 8) & low)) & !low;
    rb | ag
}

#[inline(always)]
pub fn over(below: u32, above: u32) -> u32 {
    above + scale(below, 255 - (above >> 24))
}

fn paint_span(row: &mut [u32], c: u32) {
    match c >> 24 {
        0 => {}
        255 => row.fill(c),
        _ => row.iter_mut().for_each(|p| *p = over(*p, c)),
    }
}

/// Replaces what is there.
pub fn clear(to: &mut Canvas<'_>, at: Region, c: u32) {
    if let Some(at) = at.and(to.all()) {
        to.each_row(at, |_, row| row.fill(c));
    }
}

/// Puts a picture with its upper left corner at `x`, `y`.
#[allow(clippy::too_many_arguments)]
pub fn blit(
    to: &mut Canvas<'_>,
    clip: Region,
    from: &[u32],
    (w, h): (u32, u32),
    (x, y): (i32, i32),
    opacity: f32,
    opaque: bool,
) {
    let whole = Region { x0: x, y0: y, x1: x + w as i32, y1: y + h as i32 };
    let Some(at) = clip.and(to.all()).and_then(|c| c.and(whole)) else {
        return;
    };
    let a = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
    to.each_row(at, |row, to| {
        let start = (row - y) as usize * w as usize;
        let from = &from
            [start + (at.x0 - x) as usize..start + (at.x1 - x) as usize];
        if a == 255 && opaque {
            to.copy_from_slice(from);
        } else if a == 255 {
            for (d, s) in to.iter_mut().zip(from) {
                // Most of a glyph or an icon is empty.
                if *s != 0 {
                    *d = over(*d, *s);
                }
            }
        } else {
            for (d, s) in to.iter_mut().zip(from) {
                *d = over(*d, scale(*s, a));
            }
        }
    });
}

pub enum Fill {
    Solid(u32),
    /// Colors along a line: `t = x * dx + y * dy + start`, from 0 to 1.
    Line { colors: Vec<u32>, dx: f32, dy: f32, start: f32 },
}

impl Fill {
    fn at(&self, x: f32, y: f32) -> u32 {
        match self {
            Fill::Solid(c) => *c,
            Fill::Line { colors, dx, dy, start } => {
                let t = (x * dx + y * dy + start).clamp(0.0, 1.0);
                colors[(t * (colors.len() - 1) as f32 + 0.5) as usize]
            }
        }
    }
}

/// A box with round corners (from the upper left one, clockwise).
pub struct Shape {
    pub bounds: Rectangle,
    pub radii: [f32; 4],
}

impl Shape {
    /// Distance from the edge; negative inside.
    pub fn distance(&self, x: f32, y: f32) -> f32 {
        let b = &self.bounds;
        let (hw, hh) = (b.width / 2.0, b.height / 2.0);
        let (x, y) = (x - b.x - hw, y - b.y - hh);
        let [tl, tr, br, bl] = self.radii;
        let r = match (x < 0.0, y < 0.0) {
            (true, true) => tl,
            (false, true) => tr,
            (false, false) => br,
            (true, false) => bl,
        };
        let (qx, qy) = (x.abs() - hw + r, y.abs() - hh + r);
        qx.max(qy).min(0.0) + qx.max(0.0).hypot(qy.max(0.0)) - r
    }
}

fn covered(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

fn part(c: u32, coverage: f32) -> u32 {
    scale(c, (coverage * 255.0).round() as u32)
}

/// Fills a shape and draws its border, which lies inside its bounds.
pub fn shape(
    to: &mut Canvas<'_>,
    clip: Region,
    shape: &Shape,
    fill: &Fill,
    border: Option<(f32, u32)>,
) {
    let b = shape.bounds;
    let Some(at) =
        clip.and(to.all()).and_then(|c| c.and(Region::around(b)))
    else {
        return;
    };
    let (right, bottom) = (b.x + b.width, b.y + b.height);
    let [tl, tr, br, bl] = shape.radii;
    let (edge, line) = border.unwrap_or((0.0, 0));

    let dot = |p: &mut u32, x: f32, y: f32, d: f32| {
        let outer = covered(d);
        if outer <= 0.0 {
            return;
        }
        *p = over(*p, part(fill.at(x, y), outer));
        if edge > 0.0 {
            *p = over(*p, part(line, outer - covered(d + edge)));
        }
    };

    to.each_row(at, |y, row| {
        let py = y as f32 + 0.5;
        // How far from each side the row is not yet the same everywhere.
        let (up, down) = (py - b.y, bottom - py);
        let side = |top: f32, low: f32| {
            let mut w = edge + 1.0;
            if up < top + 1.0 {
                w = w.max(top + 1.0);
            }
            if down < low + 1.0 {
                w = w.max(low + 1.0);
            }
            w
        };
        let x0 = ((b.x + side(tl, bl)).ceil() as i32).clamp(at.x0, at.x1);
        let x1 = ((right - side(tr, br)).floor() as i32).clamp(x0, at.x1);

        let (left, rest) = row.split_at_mut((x0 - at.x0) as usize);
        let (middle, end) = rest.split_at_mut((x1 - x0) as usize);
        for (row, from) in [(left, at.x0), (end, x1)] {
            for (p, x) in row.iter_mut().zip(from..) {
                let px = x as f32 + 0.5;
                dot(p, px, py, shape.distance(px, py));
            }
        }
        let d = -up.min(down);
        match fill {
            Fill::Solid(c) => {
                let outer = covered(d);
                paint_span(middle, part(*c, outer));
                if edge > 0.0 {
                    paint_span(middle, part(line, outer - covered(d + edge)));
                }
            }
            Fill::Line { .. } => {
                for (p, x) in middle.iter_mut().zip(x0..) {
                    dot(p, x as f32 + 0.5, py, d);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u32 = 0xFFFF_0000;
    const BLUE: u32 = 0xFF00_00FF;

    fn drawn(clip: Region, radius: f32, border: Option<(f32, u32)>) -> Vec<u32> {
        let mut pixels = vec![0xFF00_0000; 20 * 10];
        let bounds = Rectangle { x: 2.0, y: 1.0, width: 16.0, height: 8.0 };
        shape(
            &mut Canvas { pixels: &mut pixels, width: 20, height: 10 },
            clip,
            &Shape { bounds, radii: [radius; 4] },
            &Fill::Solid(RED),
            border,
        );
        pixels
    }

    const ALL: Region = Region { x0: 0, y0: 0, x1: 20, y1: 10 };

    #[test]
    fn boxes_have_sharp_edges_and_borders() {
        let p = drawn(ALL, 0.0, Some((1.0, BLUE)));
        let at = |x: usize, y: usize| p[y * 20 + x];
        assert_eq!((at(1, 1), at(2, 1), at(17, 8), at(18, 8)), (0xFF00_0000, BLUE, BLUE, 0xFF00_0000));
        assert_eq!((at(3, 2), at(10, 5), at(10, 1), at(10, 0)), (RED, RED, BLUE, 0xFF00_0000));
    }

    #[test]
    fn a_part_is_drawn_like_the_whole() {
        let whole = drawn(ALL, 4.0, Some((1.0, BLUE)));
        assert_eq!(whole[20 + 2], 0xFF00_0000, "the corner is round");
        let half = Region { x0: 3, y0: 2, x1: 12, y1: 7 };
        let part = drawn(half, 4.0, Some((1.0, BLUE)));
        for y in 0..10 {
            for x in 0..20 {
                let i = (y * 20 + x) as usize;
                let inside = (3..12).contains(&x) && (2..7).contains(&y);
                assert_eq!(part[i], if inside { whole[i] } else { 0xFF00_0000 }, "{x},{y}");
            }
        }
    }

    #[test]
    fn threads_draw_what_one_would() {
        let (w, h) = (900u32, 700u32);
        assert!(i64::from(w * h) > LARGE);
        let picture: Vec<u32> = (0..w * h).map(|i| 0xFF00_0000 | i.wrapping_mul(2_654_435_761) >> 8).collect();
        let all = Region { x0: 0, y0: 0, x1: w as i32, y1: h as i32 };
        let paint = |clips: &[Region]| {
            let mut pixels = vec![0xFF20_4060; (w * h) as usize];
            let mut to = Canvas { pixels: &mut pixels, width: w as i32, height: h as i32 };
            for &clip in clips {
                blit(&mut to, clip, &picture, (w, h), (0, 0), 0.4, true);
                let bounds = Rectangle { x: 5.0, y: 5.0, width: 880.0, height: 680.0 };
                let line = Fill::Line { colors: vec![0x8080_0000, 0x8000_0080], dx: 0.001, dy: 0.0, start: 0.0 };
                shape(&mut to, clip, &Shape { bounds, radii: [20.0; 4] }, &line, Some((2.0, RED)));
            }
            pixels
        };
        let strips: Vec<Region> = (0..h as i32).step_by(100).map(|y| Region { y0: y, y1: y + 100, ..all }).collect();
        assert!(paint(&[all]) == paint(&strips));
    }

    #[test]
    fn endless_stays_endless_when_scaled() {
        use crate::core::{Size, Transformation};
        let all = Rectangle::with_size(Size::INFINITE) * Transformation::scale(1.5);
        for r in [Region::inside(all), Region::around(all)] {
            assert_eq!(r.and(ALL), Some(ALL), "{r:?}");
        }
    }

    #[test]
    fn colors_mix() {
        assert_eq!(over(0xFF00_0000, 0x8080_8080), 0xFF80_8080);
        assert_eq!(scale(0xFFFF_FFFF, 255), 0xFFFF_FFFF);
        assert_eq!(scale(0xFFFF_FFFF, 0), 0);
    }
}
