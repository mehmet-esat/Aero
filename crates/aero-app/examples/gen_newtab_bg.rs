//! Renders the "Yörünge" new-tab background exactly like `docs/design/Rota-v2.html`
//! `paint()` (same seed, same formulas) and writes `assets/newtab-orbit.jpg`.
//! Run: `cargo run -p aero-app --example gen_newtab_bg`

fn main() {
    let (w, h) = (2000usize, 1200usize);
    let mut seed: f64 = 35.0;
    let mut r = move || {
        seed = (seed * 16807.0) % 2147483647.0;
        seed / 2147483647.0
    };
    let mut px = vec![[0f64; 3]; w * h];
    let edge_at = |t: f64| 908.0 + 565.0 * (t - 0.53).powi(2) - 85.0 * t;

    for x in 0..w {
        let t = x as f64 / w as f64;
        let edge = edge_at(t);
        let light = 0.13 + 0.87 * (-(((t - 0.68) * 4.5).powi(2))).exp();
        for y in 0..h {
            let d = edge - y as f64;
            let noise = (r() - 0.5) * 9.0;
            let glow = if d > 0.0 {
                (-d / 112.0).exp() * 0.59 + (-d / 24.0).exp() * 0.48 + (-d / 4.0).exp() * 0.75
            } else {
                (d / 14.0).exp() * 0.44 + (d / 60.0).exp() * 0.12
            };
            let haze = (-d.abs() / 285.0).exp() * light;
            let value = glow * (0.5 + light) + haze * 0.14;
            let over = (value - 1.0).max(0.0);
            px[y * w + x] = [
                10.0 + noise + value * 235.0 + haze * 40.0,
                10.0 + noise + value * (70.0 + 90.0 * light) + over * 90.0,
                14.0 + noise + value * (28.0 + 36.0 * light) + over * 110.0,
            ];
        }
    }
    for p in px.iter_mut() {
        for c in p.iter_mut() {
            *c = c.round().clamp(0.0, 255.0);
        }
    }
    // Stars: soft discs, rgba(255,232,215,a), only above the planet edge.
    for _ in 0..1550 {
        let (sx, sy) = (r() * w as f64, r() * h as f64);
        if sy > edge_at(sx / w as f64) - 5.0 {
            continue;
        }
        let a = r() * 0.52;
        let rad = 0.25 + r().powi(4) * 1.35;
        let reach = (rad + 1.0).ceil() as i64;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (ix, iy) = (sx as i64 + dx, sy as i64 + dy);
                if ix < 0 || iy < 0 || ix >= w as i64 || iy >= h as i64 {
                    continue;
                }
                let dist = ((ix as f64 + 0.5 - sx).powi(2) + (iy as f64 + 0.5 - sy).powi(2)).sqrt();
                let cover = (rad + 0.5 - dist).clamp(0.0, 1.0).min(std::f64::consts::PI * rad * rad);
                let k = a * cover;
                let p = &mut px[iy as usize * w + ix as usize];
                for (c, s) in p.iter_mut().zip([255.0, 232.0, 215.0]) {
                    *c = *c * (1.0 - k) + s * k;
                }
            }
        }
    }
    let mut img = image::RgbImage::new(w as u32, h as u32);
    for (i, p) in px.iter().enumerate() {
        img.put_pixel((i % w) as u32, (i / w) as u32, image::Rgb(p.map(|c| c.round().clamp(0.0, 255.0) as u8)));
    }
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/newtab-orbit.jpg");
    let f = std::fs::File::create(&out).unwrap();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), 90);
    enc.encode_image(&img).unwrap();
    println!("wrote {}", out.display());
}
