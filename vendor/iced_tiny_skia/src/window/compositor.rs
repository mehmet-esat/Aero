use crate::core::{Color, Rectangle};
use crate::graphics::compositor::{self, Information};
use crate::graphics::damage;
use crate::graphics::error::{self, Error};
use crate::graphics::{self, Shell, Viewport};
use crate::region::{Canvas, Region};
use crate::{Layer, Renderer, Settings};

use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Aero: the windows of which Windows wants parts to be painted again; their next
/// frame then goes to the screen as a whole.
static EXPOSED: Mutex<Vec<isize>> = Mutex::new(Vec::new());

pub fn expose(hwnd: isize) {
    if let Ok(mut all) = EXPOSED.lock()
        && !all.contains(&hwnd)
    {
        all.push(hwnd);
    }
}

fn take_exposed(hwnd: isize) -> bool {
    EXPOSED.lock().is_ok_and(|mut all| {
        let before = all.len();
        all.retain(|h| *h != hwnd);
        all.len() < before
    })
}

/// Aero: how long the last frames took, in microseconds.
static FRAME_TIMES: Mutex<[u32; 5]> = Mutex::new([0; 5]);

/// Aero: how long a frame takes at the moment, from drawing to the screen. It is
/// the middle of the last five: a single slow one says nothing about the next.
pub fn frame_time() -> Duration {
    let mut all = FRAME_TIMES.lock().map_or([0; 5], |t| *t);
    all.sort_unstable();
    Duration::from_micros(all[2].into())
}

/// Aero: how many frames were drawn so far.
static FRAMES: AtomicU64 = AtomicU64::new(0);

pub fn frames() -> u64 {
    FRAMES.load(Relaxed)
}

pub struct Compositor {
    context: softbuffer::Context<Box<dyn compositor::Display>>,
    settings: Settings,
}

pub struct Surface {
    window: softbuffer::Surface<
        Box<dyn compositor::Display>,
        Box<dyn compositor::Window>,
    >,
    layer_stack: VecDeque<Vec<Layer>>,
    background_color: Color,
    max_age: u8,
    /// Aero: Windows' own name for the window.
    hwnd: isize,
    /// When all of the buffer went to the screen last.
    whole: Option<Instant>,
}

impl crate::graphics::Compositor for Compositor {
    type Renderer = Renderer;
    type Surface = Surface;

    async fn with_backend(
        settings: graphics::Settings,
        display: impl compositor::Display,
        _compatible_window: impl compositor::Window,
        _shell: Shell,
        backend: Option<&str>,
    ) -> Result<Self, Error> {
        match backend {
            None | Some("tiny-skia") | Some("tiny_skia") => {
                Ok(new(settings.into(), display))
            }
            Some(backend) => Err(Error::GraphicsAdapterNotFound {
                backend: "tiny-skia",
                reason: error::Reason::DidNotMatch {
                    preferred_backend: backend.to_owned(),
                },
            }),
        }
    }

    fn create_renderer(&self) -> Self::Renderer {
        Renderer::new(
            self.settings.default_font,
            self.settings.default_text_size,
        )
    }

    fn create_surface<W: compositor::Window + Clone>(
        &mut self,
        window: W,
        width: u32,
        height: u32,
    ) -> Self::Surface {
        let hwnd = match window.window_handle().map(|h| h.as_raw()) {
            Ok(raw_window_handle::RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        let window = softbuffer::Surface::new(
            &self.context,
            Box::new(window.clone()) as _,
        )
        .expect("Create softbuffer surface for window");

        let mut surface = Surface {
            window,
            layer_stack: VecDeque::new(),
            background_color: Color::BLACK,
            max_age: 0,
            hwnd,
            whole: None,
        };

        if width > 0 && height > 0 {
            self.configure_surface(&mut surface, width, height);
        }

        surface
    }

    fn configure_surface(
        &mut self,
        surface: &mut Self::Surface,
        width: u32,
        height: u32,
    ) {
        surface
            .window
            .resize(
                NonZeroU32::new(width).expect("Non-zero width"),
                NonZeroU32::new(height).expect("Non-zero height"),
            )
            .expect("Resize surface");

        surface.layer_stack.clear();
        surface.whole = None;
    }

    fn information(&self) -> Information {
        Information {
            adapter: String::from("CPU"),
            backend: String::from("tiny-skia"),
        }
    }

    fn present(
        &mut self,
        renderer: &mut Self::Renderer,
        surface: &mut Self::Surface,
        viewport: &Viewport,
        background_color: Color,
        on_pre_present: impl FnOnce(),
    ) -> Result<(), compositor::SurfaceError> {
        present(
            renderer,
            surface,
            viewport,
            background_color,
            on_pre_present,
        )
    }

    fn screenshot(
        &mut self,
        renderer: &mut Self::Renderer,
        viewport: &Viewport,
        background_color: Color,
    ) -> Vec<u8> {
        screenshot(renderer, viewport, background_color)
    }
}

pub fn new(
    settings: Settings,
    display: impl compositor::Display,
) -> Compositor {
    #[allow(unsafe_code)]
    let context = softbuffer::Context::new(Box::new(display) as _)
        .expect("Create softbuffer context");

    Compositor { context, settings }
}

pub fn present(
    renderer: &mut Renderer,
    surface: &mut Surface,
    viewport: &Viewport,
    background_color: Color,
    on_pre_present: impl FnOnce(),
) -> Result<(), compositor::SurfaceError> {
    let start = Instant::now();
    let physical_size = viewport.physical_size();

    let mut buffer = surface
        .window
        .buffer_mut()
        .map_err(|_| compositor::SurfaceError::Lost)?;

    let last_layers = {
        let age = buffer.age();

        surface.max_age = surface.max_age.max(age);
        surface.layer_stack.truncate(surface.max_age as usize);

        if age > 0 {
            surface.layer_stack.get(age as usize - 1)
        } else {
            None
        }
    };

    let damage = last_layers
        .and_then(|last_layers| {
            (surface.background_color == background_color).then(|| {
                damage::diff(
                    last_layers,
                    renderer.layers(),
                    |layer| vec![layer.bounds],
                    Layer::damage,
                )
            })
        })
        .unwrap_or_else(|| vec![Rectangle::with_size(viewport.logical_size())]);

    let mut changed = Vec::new();
    if damage.is_empty() {
        if let Some(last_layers) = last_layers {
            surface.layer_stack.push_front(last_layers.clone());
        }
    } else {
        surface.layer_stack.push_front(renderer.layers().to_vec());
        surface.background_color = background_color;

        let damage = damage::group(
            damage,
            Rectangle::with_size(viewport.logical_size()),
        );

        let mut canvas = Canvas {
            pixels: &mut buffer,
            width: physical_size.width as i32,
            height: physical_size.height as i32,
        };
        let damage = regions(&damage, viewport.scale_factor());
        let all = canvas.all();
        changed = damage.iter().filter_map(|d| d.and(all)).collect();

        renderer.draw(&mut canvas, viewport, &damage, background_color);
    }

    on_pre_present();
    // Copying all of a large window takes longer than drawing a button, so only
    // what changed goes to the screen. All of it does once a second, should
    // Windows have lost something without a word.
    let old = surface.whole.is_none_or(|t| t.elapsed() > Duration::from_secs(1));
    let shown = if take_exposed(surface.hwnd) || old {
        surface.whole = Some(start);
        buffer.present()
    } else {
        let rects: Vec<_> = changed.iter().filter_map(rect).collect();
        buffer.present_with_damage(&rects)
    };
    FRAMES.fetch_add(1, Relaxed);
    if let Ok(mut all) = FRAME_TIMES.lock() {
        all.rotate_left(1);
        all[4] = start.elapsed().as_micros() as u32;
    }
    shown.map_err(|_| compositor::SurfaceError::Lost)
}

fn rect(r: &Region) -> Option<softbuffer::Rect> {
    Some(softbuffer::Rect {
        x: r.x0 as u32,
        y: r.y0 as u32,
        width: NonZeroU32::new((r.x1 - r.x0) as u32)?,
        height: NonZeroU32::new((r.y1 - r.y0) as u32)?,
    })
}

/// Whole pixels to draw again. Every region costs a walk through all layers, so
/// regions that together make up most of their surroundings become one.
fn regions(damage: &[Rectangle], scale: f32) -> Vec<Region> {
    let mut all: Vec<Region> =
        damage.iter().map(|r| Region::around(*r * scale)).collect();
    let mut i = 0;
    while i < all.len() {
        let near = (i + 1..all.len()).find(|&j| {
            let both = all[i].union(all[j]).area();
            both * 7 <= (all[i].area() + all[j].area()) * 10
        });
        match near {
            Some(j) => {
                all[i] = all[i].union(all.swap_remove(j));
                i = 0;
            }
            None => i += 1,
        }
    }
    all
}

pub fn screenshot(
    renderer: &mut Renderer,
    viewport: &Viewport,
    background_color: Color,
) -> Vec<u8> {
    let size = viewport.physical_size();

    let mut offscreen_buffer: Vec<u32> =
        vec![0; size.width as usize * size.height as usize];

    let mut canvas = Canvas {
        pixels: &mut offscreen_buffer,
        width: size.width as i32,
        height: size.height as i32,
    };
    let all = canvas.all();

    renderer.draw(&mut canvas, viewport, &[all], background_color);

    offscreen_buffer.iter().fold(
        Vec::with_capacity(offscreen_buffer.len() * 4),
        |mut acc, pixel| {
            const A_MASK: u32 = 0xFF_00_00_00;
            const R_MASK: u32 = 0x00_FF_00_00;
            const G_MASK: u32 = 0x00_00_FF_00;
            const B_MASK: u32 = 0x00_00_00_FF;

            let a = ((A_MASK & pixel) >> 24) as u8;
            let r = ((R_MASK & pixel) >> 16) as u8;
            let g = ((G_MASK & pixel) >> 8) as u8;
            let b = (B_MASK & pixel) as u8;

            acc.extend([r, g, b, a]);
            acc
        },
    )
}
