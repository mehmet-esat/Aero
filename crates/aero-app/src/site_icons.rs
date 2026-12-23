//! The icons of visited sites, kept in the profile so that the new-tab page can
//! show them. They come from the pages themselves: no icon service learns which
//! sites the user goes to. They tell where the user has been, so they are
//! deleted together with the history.

use iced::widget::image::Handle;
use image::{RgbaImage, imageops};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const DIR: &str = "site-icons";
/// Tabs show icons at 16 logical pixels; this is enough for a 200 % screen.
const TAB_PX: u32 = 32;

/// `site` is a host; an IPv6 one has characters Windows does not allow in names.
fn file_name(site: &str) -> String {
    let safe = |c: char| if c.is_alphanumeric() || matches!(c, '.' | '-') { c } else { '_' };
    format!("{}.png", site.chars().map(safe).collect::<String>())
}

fn path(profile: &Path, site: &str) -> PathBuf {
    profile.join(DIR).join(file_name(site))
}

pub fn save(profile: &Path, site: &str, icon: &RgbaImage) -> image::ImageResult<()> {
    std::fs::create_dir_all(profile.join(DIR))?;
    icon.save(path(profile, site))
}

pub fn load(profile: &Path, site: &str) -> Option<Handle> {
    let icon = image::open(path(profile, site)).ok()?.into_rgba8();
    Some(handle(icon))
}

pub fn handle(icon: RgbaImage) -> Handle {
    Handle::from_rgba(icon.width(), icon.height(), icon.into_raw())
}

/// The icon at a size for tabs. The renderer only skips pixels when it shrinks a picture.
pub fn for_tab(icon: &RgbaImage) -> Handle {
    if icon.width().max(icon.height()) <= TAB_PX {
        return handle(icon.clone());
    }
    handle(imageops::resize(icon, TAB_PX, TAB_PX, imageops::FilterType::Triangle))
}

/// Deletes the icons of all other sites.
pub fn keep_only(profile: &Path, sites: &HashSet<String>) -> std::io::Result<()> {
    let keep: HashSet<String> = sites.iter().map(|s| file_name(s)).collect();
    let dir = match std::fs::read_dir(profile.join(DIR)) {
        Ok(dir) => dir,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for file in dir {
        let file = file?;
        if !file.file_name().to_str().is_some_and(|n| keep.contains(n)) {
            std::fs::remove_file(file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_forgets() {
        let dir = std::env::temp_dir().join(format!("aero-icons-{}", std::process::id()));
        keep_only(&dir, &HashSet::new()).unwrap();
        let icon = RgbaImage::from_pixel(48, 48, image::Rgba([10, 20, 30, 40]));
        for site in ["a.test", "b.test", "[::1]"] {
            save(&dir, site, &icon).unwrap();
            let Some(Handle::Rgba { width, pixels, .. }) = load(&dir, site) else { panic!("{site}") };
            assert_eq!((width, &pixels[..4]), (48, &[10, 20, 30, 40][..]));
        }
        keep_only(&dir, &HashSet::from(["b.test".to_string()])).unwrap();
        assert!(load(&dir, "a.test").is_none() && load(&dir, "[::1]").is_none());
        assert!(load(&dir, "b.test").is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tabs_get_a_small_one() {
        let Handle::Rgba { width, height, .. } = for_tab(&RgbaImage::new(64, 64)) else { panic!() };
        assert_eq!((width, height), (32, 32));
        let Handle::Rgba { width, .. } = for_tab(&RgbaImage::new(16, 16)) else { panic!() };
        assert_eq!(width, 16);
    }
}
