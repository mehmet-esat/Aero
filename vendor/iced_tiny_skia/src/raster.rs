use crate::core::image as raster;
use crate::core::{Rectangle, Size};
use crate::graphics;
use crate::region::{Canvas, Region, blit};

use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::RefCell;
use std::sync::Mutex;

type Key = (raster::Id, (u32, u32));

/// A picture of so many pixels takes longer than a frame to be read.
const LARGE: u32 = 300_000;

/// What `prepare` has made, until it is drawn.
static READY: Mutex<Option<(Key, Scaled)>> = Mutex::new(None);

/// Aero: reads a large picture and brings it to the size at which it covers
/// `area`, on the thread that calls. The next frame that needs it at about this
/// size takes it from here.
pub fn prepare(handle: &raster::Handle, area: (u32, u32)) {
    let Ok(original) = decoded(handle) else { return };
    let (w, h) = (original.width() as f32, original.height() as f32);
    let scale = (area.0 as f32 / w).max(area.1 as f32 / h);
    let size = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
    if let Some(scaled) = Scaled::new(&original, size, raster::FilterMethod::Linear)
        && let Ok(mut ready) = READY.lock()
    {
        *ready = Some(((handle.id(), size), scaled));
    }
}

/// Whether a picture can stand for one of another size: a few pixels too large
/// are cut off and nobody sees it.
fn stands_for((id, have): &Key, (wanted, want): &Key) -> bool {
    let near = |have: u32, want: u32| (want..=want + 8).contains(&have);
    id == wanted && want.0 * want.1 >= LARGE && near(have.0, want.0) && near(have.1, want.1)
}

fn decoded(handle: &raster::Handle) -> Result<tiny_skia::Pixmap, raster::Error> {
    let image = graphics::image::load(handle)?;
    let mut pixmap = tiny_skia::Pixmap::new(image.width(), image.height())
        .ok_or(raster::Error::Empty)?;
    for (to, from) in pixmap.pixels_mut().iter_mut().zip(image.pixels()) {
        let [r, g, b, a] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(b, g, r, a).premultiply();
    }
    Ok(pixmap)
}

/// Aero: a picture is brought to its size on screen once and then only copied.
/// The decoded original goes as soon as a frame does not need it. Of the large
/// pictures, the one seen last stays also while it is not on screen: it is the
/// wallpaper, and the next new tab shows it again.
#[derive(Debug)]
pub struct Pipeline {
    cache: RefCell<Cache>,
}

impl Pipeline {
    pub fn new() -> Self {
        Self {
            cache: RefCell::new(Cache::default()),
        }
    }

    pub fn load(
        &self,
        handle: &raster::Handle,
    ) -> Result<raster::Allocation, raster::Error> {
        let mut cache = self.cache.borrow_mut();
        cache.load(handle)?;
        let size = cache.size(handle).ok_or(raster::Error::Empty)?;

        #[allow(unsafe_code)]
        Ok(unsafe { raster::allocate(handle, size) })
    }

    pub fn dimensions(&self, handle: &raster::Handle) -> Option<Size<u32>> {
        self.cache.borrow_mut().size(handle)
    }

    pub fn draw(
        &mut self,
        handle: &raster::Handle,
        filter_method: raster::FilterMethod,
        bounds: Rectangle,
        opacity: f32,
        canvas: &mut Canvas<'_>,
        clip: Region,
    ) {
        let at = Region::inside(bounds);
        let size = ((at.x1 - at.x0) as u32, (at.y1 - at.y0) as u32);
        if let Some(scaled) =
            self.cache.get_mut().scaled(handle, size, filter_method)
        {
            let Some(clip) = clip.and(at) else { return };
            blit(
                canvas,
                clip,
                &scaled.pixels,
                scaled.size,
                (at.x0, at.y0),
                opacity,
                scaled.opaque,
            );
        }
    }

    pub fn touch(&mut self, handle: &raster::Handle) {
        let _ = self.cache.get_mut().on_screen.insert(handle.id());
    }

    pub fn trim_cache(&mut self) {
        self.cache.get_mut().trim();
    }
}

#[derive(Debug, Default)]
struct Cache {
    /// `None` for what cannot be read.
    sizes: FxHashMap<raster::Id, Option<Size<u32>>>,
    originals: FxHashMap<raster::Id, tiny_skia::Pixmap>,
    originals_used: FxHashSet<raster::Id>,
    scaled: FxHashMap<Key, Scaled>,
    scaled_used: FxHashSet<Key>,
    on_screen: FxHashSet<raster::Id>,
    /// The large picture drawn last.
    last: Option<Key>,
}

#[derive(Debug)]
struct Scaled {
    pixels: Vec<u32>,
    size: (u32, u32),
    opaque: bool,
}

impl Scaled {
    fn new(
        from: &tiny_skia::Pixmap,
        size: (u32, u32),
        filter: raster::FilterMethod,
    ) -> Option<Self> {
        let to = resized(from, size, filter)?;
        let pixels: Vec<u32> = bytemuck::cast_slice(to.data()).to_vec();
        let opaque = pixels.iter().all(|p| p >> 24 == 255);
        Some(Self { pixels, size, opaque })
    }
}

impl Cache {
    fn size(&mut self, handle: &raster::Handle) -> Option<Size<u32>> {
        if !self.sizes.contains_key(&handle.id()) {
            let _ = self.load(handle);
        }
        self.sizes.get(&handle.id()).copied().flatten()
    }

    fn load(&mut self, handle: &raster::Handle) -> Result<(), raster::Error> {
        let id = handle.id();
        let _ = self.originals_used.insert(id);
        if self.originals.contains_key(&id) {
            return Ok(());
        }
        let _ = self.sizes.insert(id, None);
        let pixmap = decoded(handle)?;
        let size = Size::new(pixmap.width(), pixmap.height());
        let _ = self.sizes.insert(id, Some(size));
        let _ = self.originals.insert(id, pixmap);
        Ok(())
    }

    fn scaled(
        &mut self,
        handle: &raster::Handle,
        size: (u32, u32),
        filter: raster::FilterMethod,
    ) -> Option<&Scaled> {
        let wanted = (handle.id(), size);
        let key = self.found(wanted);
        if !self.scaled.contains_key(&key) {
            self.load(handle).ok()?;
            let from = self.originals.get(&key.0)?;
            let scaled = Scaled::new(from, size, filter)?;
            let _ = self.scaled.insert(key, scaled);
        }
        let _ = self.scaled_used.insert(key);
        if size.0 * size.1 >= LARGE {
            self.last = Some(key);
        }
        self.scaled.get(&key)
    }

    /// The key of what can be drawn for this one, or its own.
    fn found(&mut self, wanted: Key) -> Key {
        if self.scaled.contains_key(&wanted) {
            return wanted;
        }
        if let Ok(mut ready) = READY.lock()
            && let Some((key, scaled)) =
                ready.take_if(|(key, _)| stands_for(key, &wanted))
        {
            let _ = self.scaled.insert(key, scaled);
            return key;
        }
        let other = self.scaled.keys().find(|key| stands_for(key, &wanted));
        other.copied().unwrap_or(wanted)
    }

    fn trim(&mut self) {
        let (used, on_screen) = (&self.scaled_used, &self.on_screen);
        // Of a picture on screen that was not drawn this time, any size stays.
        self.scaled.retain(|key, _| {
            used.contains(key)
                || self.last.as_ref() == Some(key)
                || (on_screen.contains(&key.0)
                    && !used.iter().any(|(id, _)| *id == key.0))
        });
        let used = &self.originals_used;
        self.originals.retain(|id, _| used.contains(id));
        if self.sizes.len() > 4096 {
            self.sizes.retain(|id, _| on_screen.contains(id));
        }
        self.scaled_used.clear();
        self.originals_used.clear();
        self.on_screen.clear();
    }
}

fn resized(
    from: &tiny_skia::Pixmap,
    (w, h): (u32, u32),
    filter: raster::FilterMethod,
) -> Option<tiny_skia::Pixmap> {
    let mut to = tiny_skia::Pixmap::new(w, h)?;
    let smooth = matches!(filter, raster::FilterMethod::Linear);
    // Bilinear reads four pixels; what is more than twice too large is halved
    // first, or it would flicker with skipped pixels.
    let mut half: Option<tiny_skia::Pixmap> = None;
    loop {
        let now = half.as_ref().unwrap_or(from);
        if !smooth || now.width() < 2 * w || now.height() < 2 * h {
            break;
        }
        half = Some(halved(now)?);
    }
    let from = half.as_ref().unwrap_or(from);
    to.draw_pixmap(
        0,
        0,
        from.as_ref(),
        &tiny_skia::PixmapPaint {
            quality: if smooth {
                tiny_skia::FilterQuality::Bilinear
            } else {
                tiny_skia::FilterQuality::Nearest
            },
            ..Default::default()
        },
        tiny_skia::Transform::from_scale(
            w as f32 / from.width() as f32,
            h as f32 / from.height() as f32,
        ),
        None,
    );
    Some(to)
}

fn halved(from: &tiny_skia::Pixmap) -> Option<tiny_skia::Pixmap> {
    let (w, h) = (from.width() / 2, from.height() / 2);
    let mut to = tiny_skia::Pixmap::new(w, h)?;
    let row = from.width() as usize;
    let source: &[u32] = bytemuck::cast_slice(from.data());
    let target: &mut [u32] = bytemuck::cast_slice_mut(to.data_mut());
    for y in 0..h as usize {
        for x in 0..w as usize {
            let i = 2 * y * row + 2 * x;
            let four =
                [source[i], source[i + 1], source[i + row], source[i + row + 1]];
            let sum = |shift: u32| {
                (four.iter().map(|p| (p >> shift) & 0xFF).sum::<u32>() + 2) / 4
            };
            target[y * w as usize + x] =
                sum(0) | sum(8) << 8 | sum(16) << 16 | sum(24) << 24;
        }
    }
    Some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> raster::Handle {
        raster::Handle::from_rgba(w, h, vec![255; (w * h * 4) as usize])
    }

    #[test]
    fn the_large_picture_seen_last_stays() {
        let linear = raster::FilterMethod::Linear;
        let (wallpaper, other, icon) =
            (picture(80, 60), picture(60, 80), picture(8, 8));
        let mut cache = Cache::default();
        let _ = cache.scaled(&wallpaper, (800, 600), linear);
        let _ = cache.scaled(&icon, (32, 32), linear);
        cache.trim();
        assert_eq!(cache.scaled.len(), 2, "both were drawn");
        cache.trim();
        cache.trim();
        let left: Vec<_> = cache.scaled.keys().copied().collect();
        assert_eq!(left, [(wallpaper.id(), (800, 600))]);
        assert!(cache.originals.is_empty());
        // Another one takes its place.
        let _ = cache.scaled(&other, (600, 800), linear);
        cache.trim();
        cache.trim();
        let left: Vec<_> = cache.scaled.keys().copied().collect();
        assert_eq!(left, [(other.id(), (600, 800))]);
    }

    #[test]
    fn a_prepared_picture_is_not_read_again() {
        let linear = raster::FilterMethod::Linear;
        let wallpaper = picture(80, 60);
        prepare(&wallpaper, (803, 500));
        let mut cache = Cache::default();
        let scaled = cache.scaled(&wallpaper, (800, 600), linear);
        assert_eq!(scaled.map(|s| s.size), Some((803, 603)));
        assert!(cache.originals.is_empty(), "it was read again");
        // At quite another size it is of no use.
        let scaled = cache.scaled(&wallpaper, (1000, 750), linear);
        assert_eq!(scaled.map(|s| s.size), Some((1000, 750)));
    }
}
