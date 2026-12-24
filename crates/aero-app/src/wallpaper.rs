//! The user's own new-tab picture: chosen in a dialog, kept as a copy in the
//! profile no larger than a screen needs, and read for the theme's colour.

use aero_core::lang::{tr, tr_with};
use crate::theme;
use iced::widget::image::Handle;
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::path::{Path, PathBuf};

const FULL: &str = "wallpaper.jpg";
const SMALL: &str = "wallpaper-small.jpg";

#[derive(Clone, Debug)]
pub struct Picture {
    pub full: Handle,
    pub small: Handle,
    /// The theme colour that goes with it.
    pub accent: u32,
}

pub fn load(profile: &Path) -> Option<Picture> {
    let small = std::fs::read(profile.join(SMALL)).ok()?;
    let full = std::fs::read(profile.join(FULL)).ok()?;
    let accent = accent_of(&image::load_from_memory(&small).ok()?);
    Some(Picture { full: Handle::from_bytes(full), small: Handle::from_bytes(small), accent })
}

/// Copies the picture into the profile.
pub fn import(file: &Path, profile: &Path) -> Result<Picture, String> {
    let read = || -> Result<(), Box<dyn std::error::Error>> {
        let mut decoder = ImageReader::open(file)?.with_guessed_format()?.into_decoder()?;
        let turned = decoder.orientation()?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        // Phones store photos lying on their side, with a note.
        img.apply_orientation(turned);
        if img.width() > 2560 || img.height() > 1600 {
            img = img.resize(2560, 1600, FilterType::Triangle);
        }
        for (name, img) in [(FULL, &img), (SMALL, &img.resize_to_fill(220, 132, FilterType::Triangle))] {
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img.to_rgb8())?;
            std::fs::write(profile.join(name), out)?;
        }
        Ok(())
    };
    read().map_err(|e| tr_with("The picture could not be opened: {0}", &[&e]))?;
    load(profile).ok_or_else(|| tr("The picture could not be saved.").into())
}

/// The colour that takes up most of the picture, made light enough to read on dark.
pub fn accent_of(img: &DynamicImage) -> u32 {
    const BINS: usize = 24;
    let mut bins = [(0f32, 0f32); BINS];
    let small = img.resize_exact(64, 64, FilterType::Triangle).to_rgb8();
    for p in small.pixels() {
        let (h, s, v) = theme::hsv(p.0);
        let bin = &mut bins[((h / 360.0 * BINS as f32) as usize).min(BINS - 1)];
        // Strong, light colours are the ones people see in a picture.
        let weight = s * v;
        bin.0 += weight;
        bin.1 += weight * s;
    }
    let (i, &(weight, s)) = bins.iter().enumerate().max_by(|a, b| a.1.0.total_cmp(&b.1.0)).expect("has bins");
    if weight < 4.0 {
        return 0xd7dbe2;
    }
    theme::from_hsv((i as f32 + 0.5) * 360.0 / BINS as f32, (s / weight * 0.6).clamp(0.22, 0.45), 1.0)
}

/// Windows' own "open file" window; blocks until it closes. `kinds` holds pairs
/// of a name and its patterns, each ended by a NUL.
pub fn choose(title: &str, kinds: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OPENFILENAMEW};
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let kinds = wide(&format!("{kinds}\0"));
    let title = wide(&format!("{title}\0"));
    let mut path = [0u16; 1024];
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: kinds.as_ptr(),
        lpstrTitle: title.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: every pointer in `ask` outlives the call.
    if unsafe { GetOpenFileNameW(&mut ask) } == 0 {
        return None;
    }
    let end = path.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&path[..end]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_and_reads_the_colour() {
        let dir = std::env::temp_dir().join(format!("aero-wallpaper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("blue.png");
        image::RgbImage::from_pixel(3000, 1000, image::Rgb([20, 60, 200])).save(&file).unwrap();
        let p = import(&file, &dir).unwrap();
        let [_, r, g, b] = p.accent.to_be_bytes();
        assert!(b > g && g >= r && r > 120, "{:06x}", p.accent);
        assert_eq!(image::open(dir.join(FULL)).unwrap().width(), 2560);
        std::fs::write(&file, "not a picture").unwrap();
        assert!(import(&file, &dir).is_err());
        assert!(load(&dir).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn grey_pictures_give_silver() {
        assert_eq!(accent_of(&DynamicImage::new_rgb8(10, 10)), 0xd7dbe2);
    }
}
