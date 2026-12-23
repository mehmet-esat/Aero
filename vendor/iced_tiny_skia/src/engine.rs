use crate::Primitive;
use crate::core::renderer::Quad;
use crate::core::gradient::ColorStop;
use crate::core::{
    Background, Color, Gradient, Rectangle, Size, Transformation,
};
use crate::graphics::{Image, Text};
use crate::region::{self, Canvas, Fill, Region, Shape};
use crate::text;

#[derive(Debug)]
pub struct Engine {
    text_pipeline: text::Pipeline,

    #[cfg(feature = "image")]
    pub(crate) raster_pipeline: crate::raster::Pipeline,
    #[cfg(feature = "svg")]
    pub(crate) vector_pipeline: crate::vector::Pipeline,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            text_pipeline: text::Pipeline::new(),
            #[cfg(feature = "image")]
            raster_pipeline: crate::raster::Pipeline::new(),
            #[cfg(feature = "svg")]
            vector_pipeline: crate::vector::Pipeline::new(),
        }
    }

    pub fn draw_quad(
        &mut self,
        quad: &Quad,
        background: &Background,
        transformation: Transformation,
        canvas: &mut Canvas<'_>,
        clip: Region,
    ) {
        let bounds = quad.bounds * transformation;
        let scale = transformation.scale_factor();
        let reach = Region::around(bounds.expand(
            (quad.shadow.blur_radius
                + quad.shadow.offset.x.abs().max(quad.shadow.offset.y.abs()))
                * scale,
        ));

        if clip.and(reach).is_none() {
            return;
        }

        // Make sure the border radius is not larger than the bounds
        let half = (bounds.width / 2.0).min(bounds.height / 2.0);
        let radii = <[f32; 4]>::from(quad.border.radius)
            .map(|radius| (radius * scale).min(half));
        let border_width = (quad.border.width * scale).min(half);

        if quad.shadow.color.a > 0.0 {
            let offset = quad.shadow.offset * scale;
            let blur = quad.shadow.blur_radius * scale;
            let color = premultiplied(quad.shadow.color);
            let shape = Shape { bounds: bounds + offset, radii };

            if let Some(at) = clip.and(canvas.all()).and_then(|c| c.and(reach))
            {
                for y in at.y0..at.y1 {
                    for x in at.x0..at.x1 {
                        let distance = shape
                            .distance(x as f32 + 0.5, y as f32 + 0.5)
                            .max(0.0);
                        let alpha =
                            1.0 - smoothstep(-blur, blur.max(0.01), distance);
                        let p =
                            &mut canvas.pixels[(y * canvas.width + x) as usize];
                        *p = region::over(
                            *p,
                            region::scale(color, (alpha * 255.0) as u32),
                        );
                    }
                }
            }
        }

        let fill = match background {
            Background::Color(color) => Fill::Solid(premultiplied(*color)),
            Background::Gradient(Gradient::Linear(linear)) => {
                let stops: Vec<_> =
                    linear.stops.into_iter().flatten().collect();

                if stops.iter().all(|s| s.color == stops[0].color) {
                    Fill::Solid(stops.first().map_or(
                        premultiplied(Color::BLACK),
                        |s| premultiplied(s.color),
                    ))
                } else {
                    let (start, end) = linear.angle.to_distance(&bounds);
                    let line = end - start;
                    let length = line.x * line.x + line.y * line.y;
                    let (dx, dy) = (line.x / length, line.y / length);

                    Fill::Line {
                        colors: (0..1024)
                            .map(|i| color_at(&stops, i as f32 / 1023.0))
                            .collect(),
                        dx,
                        dy,
                        start: -(start.x * dx + start.y * dy),
                    }
                }
            }
        };

        let border = (border_width > 0.0)
            .then(|| (border_width, premultiplied(quad.border.color)));

        region::shape(canvas, clip, &Shape { bounds, radii }, &fill, border);
    }

    pub fn draw_text(
        &mut self,
        text: &Text,
        transformation: Transformation,
        canvas: &mut Canvas<'_>,
        clip: Region,
    ) {
        match text {
            Text::Paragraph {
                paragraph,
                position,
                color,
                clip_bounds: local_clip_bounds,
                transformation: local_transformation,
            } => {
                let transformation = transformation * *local_transformation;
                let Some(clip) = clip
                    .and(Region::inside(*local_clip_bounds * transformation))
                else {
                    return;
                };

                let physical_bounds =
                    Rectangle::new(*position, paragraph.min_bounds)
                        * transformation;

                if clip.and(Region::around(physical_bounds.expand(2.0))).is_none() {
                    return;
                }


                self.text_pipeline.draw_paragraph(
                    paragraph,
                    *position,
                    *color,
                    canvas,
                    clip,
                    transformation,
                );
            }
            Text::Editor {
                editor,
                position,
                color,
                clip_bounds: local_clip_bounds,
                transformation: local_transformation,
            } => {
                let transformation = transformation * *local_transformation;
                let Some(clip) = clip
                    .and(Region::inside(*local_clip_bounds * transformation))
                else {
                    return;
                };

                let physical_bounds =
                    Rectangle::new(*position, editor.bounds) * transformation;

                if clip.and(Region::around(physical_bounds.expand(2.0))).is_none() {
                    return;
                }


                self.text_pipeline.draw_editor(
                    editor,
                    *position,
                    *color,
                    canvas,
                    clip,
                    transformation,
                );
            }
            Text::Cached {
                content,
                bounds,
                color,
                size,
                line_height,
                font,
                align_x,
                align_y,
                shaping,
                clip_bounds: local_clip_bounds,
            } => {
                let physical_bounds = *local_clip_bounds * transformation;
                let Some(clip) = clip.and(Region::inside(physical_bounds)) else {
                    return;
                };

                if clip.and(Region::around(physical_bounds.expand(2.0))).is_none() {
                    return;
                }


                self.text_pipeline.draw_cached(
                    content,
                    *bounds,
                    *color,
                    *size,
                    *line_height,
                    *font,
                    *align_x,
                    *align_y,
                    *shaping,
                    canvas,
                    clip,
                    transformation,
                );
            }
            Text::Raw {
                raw,
                transformation: local_transformation,
            } => {
                let Some(buffer) = raw.buffer.upgrade() else {
                    return;
                };

                let transformation = transformation * *local_transformation;
                let (width, height) = buffer.size();

                let physical_bounds = Rectangle::new(
                    raw.position,
                    Size::new(
                        width.unwrap_or(canvas.width as f32),
                        height.unwrap_or(canvas.height as f32),
                    ),
                ) * transformation;

                if clip.and(Region::around(physical_bounds.expand(2.0))).is_none() {
                    return;
                }


                self.text_pipeline.draw_raw(
                    &buffer,
                    raw.position,
                    raw.color,
                    canvas,
                    clip,
                    transformation,
                );
            }
        }
    }

    pub fn draw_primitive(
        &mut self,
        primitive: &Primitive,
        transformation: Transformation,
        canvas: &mut Canvas<'_>,
        clip: Region,
    ) {
        // Aero draws no geometry; this is upstream's way, mask and all.
        let mask = clip_mask(canvas, clip);
        let mut pixels = pixmap(canvas);

        match primitive {
            Primitive::Fill { path, paint, rule } => {
                let physical_bounds = {
                    let bounds = path.bounds();

                    Rectangle {
                        x: bounds.x(),
                        y: bounds.y(),
                        width: bounds.width(),
                        height: bounds.height(),
                    } * transformation
                };

                if clip.and(Region::around(physical_bounds)).is_none() {
                    return;
                }


                pixels.fill_path(
                    path,
                    paint,
                    *rule,
                    into_transform(transformation),
                    mask.as_ref(),
                );
            }
            Primitive::Stroke {
                path,
                paint,
                stroke,
            } => {
                let physical_bounds = {
                    let bounds = path.bounds();

                    Rectangle {
                        x: bounds.x() - stroke.width / 2.0,
                        y: bounds.y() - stroke.width / 2.0,
                        width: bounds.width() + stroke.width,
                        height: bounds.height() + stroke.width,
                    } * transformation
                };

                if clip.and(Region::around(physical_bounds)).is_none() {
                    return;
                }


                pixels.stroke_path(
                    path,
                    paint,
                    stroke,
                    into_transform(transformation),
                    mask.as_ref(),
                );
            }
        }
    }

    pub fn draw_image(
        &mut self,
        image: &Image,
        _transformation: Transformation,
        _canvas: &mut Canvas<'_>,
        _clip: Region,
    ) {
        match image {
            #[cfg(feature = "image")]
            Image::Raster { image, bounds, .. } => {
                let bounds = *bounds * _transformation;

                if _clip.and(Region::around(bounds)).is_none() {
                    return;
                }

                self.raster_pipeline.draw(
                    &image.handle,
                    image.filter_method,
                    bounds,
                    image.opacity,
                    _canvas,
                    _clip,
                );
            }
            #[cfg(feature = "svg")]
            Image::Vector { svg, bounds, .. } => {
                let bounds = *bounds * _transformation;

                if _clip.and(Region::around(bounds)).is_none() {
                    return;
                }

                self.vector_pipeline.draw(
                    &svg.handle,
                    svg.color,
                    bounds,
                    svg.opacity,
                    _canvas,
                    _clip,
                );
            }
            #[cfg(not(feature = "image"))]
            Image::Raster { .. } => {
                log::warn!(
                    "Unsupported primitive in `iced_tiny_skia`: {image:?}",
                );
            }
            #[cfg(not(feature = "svg"))]
            Image::Vector { .. } => {
                log::warn!(
                    "Unsupported primitive in `iced_tiny_skia`: {image:?}",
                );
            }
        }
    }

    /// Keeps what belongs to an image that is on screen, drawn this time or not.
    pub fn touch(&mut self, image: &Image, _transformation: Transformation) {
        match image {
            #[cfg(feature = "image")]
            Image::Raster { image, .. } => {
                self.raster_pipeline.touch(&image.handle);
            }
            #[cfg(feature = "svg")]
            Image::Vector { svg, bounds, .. } => self.vector_pipeline.touch(
                &svg.handle,
                svg.color,
                *bounds * _transformation,
            ),
            #[allow(unreachable_patterns)]
            _ => {}
        }
    }

    pub fn trim(&mut self) {
        self.text_pipeline.trim_cache();

        #[cfg(feature = "image")]
        self.raster_pipeline.trim_cache();

        #[cfg(feature = "svg")]
        self.vector_pipeline.trim_cache();
    }
}

pub fn into_color(color: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba(color.b, color.g, color.r, color.a)
        .expect("Convert color from iced to tiny_skia")
}

fn into_transform(transformation: Transformation) -> tiny_skia::Transform {
    let translation = transformation.translation();

    tiny_skia::Transform {
        sx: transformation.scale_factor(),
        kx: 0.0,
        ky: 0.0,
        sy: transformation.scale_factor(),
        tx: translation.x,
        ty: translation.y,
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let x = ((x - a) / (b - a)).clamp(0.0, 1.0);

    x * x * (3.0 - 2.0 * x)
}

/// As the pixels of a [`Canvas`].
pub fn premultiplied(color: Color) -> u32 {
    bytemuck::cast(into_color(color).premultiply().to_color_u8())
}

fn color_at(stops: &[ColorStop], t: f32) -> u32 {
    let next = stops.iter().position(|s| s.offset >= t);
    let color = match next {
        Some(0) => stops[0].color,
        Some(i) => {
            let (a, b) = (stops[i - 1], stops[i]);
            let t = (t - a.offset) / (b.offset - a.offset).max(f32::EPSILON);
            let mix = |a: f32, b: f32| a + (b - a) * t;

            Color {
                r: mix(a.color.r, b.color.r),
                g: mix(a.color.g, b.color.g),
                b: mix(a.color.b, b.color.b),
                a: mix(a.color.a, b.color.a),
            }
        }
        None => stops[stops.len() - 1].color,
    };

    premultiplied(color)
}

fn pixmap<'a>(canvas: &'a mut Canvas<'_>) -> tiny_skia::PixmapMut<'a> {
    tiny_skia::PixmapMut::from_bytes(
        bytemuck::cast_slice_mut(canvas.pixels),
        canvas.width as u32,
        canvas.height as u32,
    )
    .expect("Create pixel map")
}

fn clip_mask(canvas: &Canvas<'_>, clip: Region) -> Option<tiny_skia::Mask> {
    let mut mask =
        tiny_skia::Mask::new(canvas.width as u32, canvas.height as u32)?;

    if let Some(at) = clip.and(canvas.all()) {
        for y in at.y0..at.y1 {
            let row = (y * canvas.width) as usize;

            mask.data_mut()[row + at.x0 as usize..row + at.x1 as usize]
                .fill(255);
        }
    }

    Some(mask)
}
