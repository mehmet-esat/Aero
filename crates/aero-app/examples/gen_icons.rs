//! Renders the Aero icon SVGs into `assets/logo/aero.ico` (16–256 px; the
//! larger-mark tile below 32 px) and PNGs for the window icon.
//! Run: `cargo run -p aero-app --example gen_icons`

use image::codecs::ico::{IcoEncoder, IcoFrame};
use std::path::Path;

fn render(svg: &[u8], size: u32) -> image::RgbaImage {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).expect("svg");
    let mut pix = resvg::tiny_skia::Pixmap::new(size, size).unwrap();
    let s = size as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pix.as_mut());
    // tiny-skia stores premultiplied RGBA; ICO and PNG want straight alpha.
    let mut out = image::RgbaImage::new(size, size);
    for (o, p) in out.pixels_mut().zip(pix.pixels()) {
        let c = p.demultiply();
        *o = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/logo");
    let big = std::fs::read(dir.join("aero-icon.svg")).unwrap();
    let small = std::fs::read(dir.join("aero-icon-small.svg")).unwrap();
    let frames: Vec<IcoFrame> = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
        .into_iter()
        .map(|s| {
            let img = render(if s < 32 { &small } else { &big }, s);
            IcoFrame::as_png(img.as_raw(), s, s, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let ico = std::fs::File::create(dir.join("aero.ico")).unwrap();
    IcoEncoder::new(ico).encode_images(&frames).unwrap();
    render(&big, 64).save(dir.join("aero-64.png")).unwrap();
    render(&big, 256).save(dir.join("aero-256.png")).unwrap();
    println!("wrote aero.ico, aero-64.png, aero-256.png");
}
