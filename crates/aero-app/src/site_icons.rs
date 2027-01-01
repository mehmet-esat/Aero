//! The icons of visited sites, kept in the profile so that the new-tab page can
//! show them. They come from the pages, from the browser that was imported or
//! from the site itself: no icon service learns which sites the user goes to.
//! They tell where the user has been, so they are deleted together with the
//! history.

use crate::translate::agent;
use iced::widget::image::Handle;
use image::{RgbaImage, imageops};
use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::ResponseExt;
use url::{Host, Url};

const DIR: &str = "site-icons";
/// Tabs show icons at 16 logical pixels; this is enough for a 200 % screen.
const TAB_PX: u32 = 32;
/// The new-tab page shows them at 28; this is what pages are asked for, too.
const HOME_PX: u32 = 64;
/// From here on an icon is sharp on the new-tab page.
const SHARP: u32 = HOME_PX - 8;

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

/// Like `save`, unless there is a larger one: pages also give small ones for the tab.
/// Whether it was saved.
pub fn save_better(profile: &Path, site: &str, icon: &RgbaImage) -> image::ImageResult<bool> {
    let worth = |(w, h): (u32, u32)| w.max(h).min(SHARP);
    if image::image_dimensions(path(profile, site)).is_ok_and(|old| worth(old) > worth(icon.dimensions())) {
        return Ok(false);
    }
    save(profile, site, icon).map(|()| true)
}

pub fn is_sharp(icon: &Handle) -> bool {
    matches!(icon, Handle::Rgba { width, height, .. } if *width.max(height) >= SHARP)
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

/// Keeps an icon file another browser had, unless there is one already.
pub fn take_over(profile: &Path, site: &str, file: &[u8]) {
    if !path(profile, site).exists()
        && let Some(icon) = decode(file)
        && let Err(e) = save(profile, site, &icon)
    {
        eprintln!("site icons: {e}");
    }
}

/// Whether to ask a site for its icon: one on the internet, not in the house.
pub fn is_public(url: &str) -> bool {
    let host = Url::parse(url).ok().and_then(|u| Some(u.host()?.to_owned()));
    matches!(host, Some(Host::Domain(name)) if name.contains('.') && !name.ends_with(".local"))
}

/// Asks the site itself for its icon, when it was never opened in Aero. Sends no
/// cookies, so the site does not learn who asks.
pub fn fetch(url: &str) -> Option<RgbaImage> {
    let page = Url::parse(url).ok()?;
    // The head of a page is at its start; the rest is not needed.
    let mut icons = match get(&page, 512 << 10) {
        Some((at, html)) => links(&String::from_utf8_lossy(&html), &at),
        None => Vec::new(),
    };
    icons.truncate(3);
    icons.extend(["/favicon.ico", "/apple-touch-icon.png"].iter().filter_map(|p| page.join(p).ok()));
    let mut best: Option<RgbaImage> = None;
    for icon in icons.iter().filter_map(|i| decode(&get(i, 1 << 20)?.1)) {
        let size = |i: &RgbaImage| i.width().max(i.height());
        if best.as_ref().is_none_or(|b| size(b) < size(&icon)) {
            best = Some(icon);
        }
        if best.as_ref().is_some_and(|b| size(b) >= SHARP) {
            break;
        }
    }
    best
}

/// The icons worth reading of those an open page names. A page on the internet cannot
/// have something in the house asked for.
pub fn named(links_of_page: &str, page: &str) -> Vec<String> {
    let Ok(page) = Url::parse(page) else { return Vec::new() };
    let allowed = |u: &Url| u.host() == page.host() || is_public(u.as_str());
    links(links_of_page, &page).into_iter().filter(allowed).take(3).map(String::from).collect()
}

/// The start of a file and where it was in the end.
fn get(url: &Url, most: u64) -> Option<(Url, Vec<u8>)> {
    let major = aero_engine::CHROMIUM;
    // The same as the pages in Aero send; some sites answer nothing else.
    let who = format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36");
    let request = agent().get(url.as_str()).header("User-Agent", who);
    let mut answer = request.config().timeout_global(Some(Duration::from_secs(15))).build().call().ok()?;
    if answer.status() != 200 {
        return None;
    }
    let at = Url::parse(&answer.get_uri().to_string()).unwrap_or_else(|_| url.clone());
    let mut start = Vec::new();
    answer.body_mut().as_reader().take(most).read_to_end(&mut start).ok()?;
    Some((at, start))
}

/// The icons a page names, the best one first.
fn links(html: &str, page: &Url) -> Vec<Url> {
    let mut all = Vec::new();
    for tag in html.split('<').filter(|t| t.get(..5).is_some_and(|n| n.trim_end().eq_ignore_ascii_case("link"))) {
        let tag = tag.split('>').next().unwrap_or_default();
        let rel = attribute(tag, "rel").unwrap_or_default().to_ascii_lowercase();
        let touch = rel.split_whitespace().any(|r| r.starts_with("apple-touch-icon"));
        if !touch && !rel.split_whitespace().any(|r| r == "icon") {
            continue;
        }
        let Some(url) = attribute(tag, "href").and_then(|h| page.join(h.replace("&amp;", "&").trim()).ok()) else { continue };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        let drawn = url.path().ends_with(".svg") || attribute(tag, "type").is_some_and(|t| t.contains("svg"));
        let sizes = attribute(tag, "sizes").unwrap_or_default();
        let size = sizes.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u32>().ok()).max();
        let size = size.unwrap_or(if touch { 180 } else { 32 });
        // Large enough, but no larger than that; else the largest.
        // A drawn one is often meant for a light background only: after the large ones.
        let rank = if drawn { 50_000 } else if size >= SHARP { size } else { 100_000 - size };
        all.push((rank, url));
    }
    all.sort_by_key(|(rank, _)| *rank);
    all.into_iter().map(|(_, url)| url).collect()
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim_end().rsplit(|c: char| c.is_whitespace() || c == '"' || c == '\'').next().unwrap_or_default();
        let value = rest[eq + 1..].trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let (value, after) = match quote {
            Some(q) => value[1..].split_once(q).unwrap_or((&value[1..], "")),
            None => value.split_once(char::is_whitespace).unwrap_or((value, "")),
        };
        if key.eq_ignore_ascii_case(name) {
            return Some(value);
        }
        rest = after;
    }
    None
}

/// Draws an SVG; it gets no file of this computer to see.
fn draw(file: &[u8]) -> Option<RgbaImage> {
    use resvg::{tiny_skia, usvg};
    if file.len() > 256 << 10 || !String::from_utf8_lossy(&file[..file.len().min(1024)]).contains("<svg") {
        return None;
    }
    let nothing = usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _| None), resolve_string: Box::new(|_, _| None) };
    let tree = usvg::Tree::from_data(file, &usvg::Options { image_href_resolver: nothing, ..Default::default() }).ok()?;
    let part = HOME_PX as f32 / tree.size().width().max(tree.size().height());
    let to = |n: f32| ((n * part).round() as u32).max(1);
    let mut drawn = tiny_skia::Pixmap::new(to(tree.size().width()), to(tree.size().height()))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(part, part), &mut drawn.as_mut());
    let straight = drawn.pixels().iter().map(|p| p.demultiply()).flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()]);
    RgbaImage::from_raw(drawn.width(), drawn.height(), straight.collect()).filter(|i| i.pixels().any(|p| p.0[3] > 0))
}

/// Reads an icon from the internet: only real pictures of a sensible size.
pub fn decode(file: &[u8]) -> Option<RgbaImage> {
    if let Some(icon) = draw(file) {
        return Some(icon);
    }
    let mut reader = image::ImageReader::new(Cursor::new(file)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 << 20);
    reader.limits(limits);
    let icon = reader.decode().ok()?.into_rgba8();
    let (w, h) = icon.dimensions();
    if w.min(h) < 16 || icon.pixels().all(|p| p.0[3] == 0) {
        return None;
    }
    if w.max(h) <= HOME_PX {
        return Some(icon);
    }
    let part = HOME_PX as f32 / w.max(h) as f32;
    let to = |n: u32| ((n as f32 * part).round() as u32).max(1);
    Some(imageops::resize(&icon, to(w), to(h), imageops::FilterType::Triangle))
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
    fn finds_the_icons_a_page_names() {
        let page = Url::parse("https://a.test/x/y").unwrap();
        let html = r#"<html><head><LINK rel="stylesheet" href="a.css"><link rel='shortcut icon' href=/old.ico>
            <link href="//b.test/t.png?a=1&amp;b=2" rel="apple-touch-icon"><link rel="icon" sizes="16x16" href="small.png">
            <link rel="icon" type="image/svg+xml" href="/v.svg"><link rel="icon" sizes="96x96" href="i.png">
            <link rel="icon" href="data:image/png;base64,AA=="><link rel="mask-icon" href="m.png">"#;
        let found: Vec<String> = links(html, &page).iter().map(Url::to_string).collect();
        assert_eq!(found, ["https://a.test/x/i.png", "https://b.test/t.png?a=1&b=2", "https://a.test/v.svg", "https://a.test/old.ico", "https://a.test/x/small.png"]);
        assert!(links("<link rel=icon", &page).is_empty() && links("<ş <linkş", &page).is_empty());
    }

    #[test]
    fn a_small_icon_does_not_replace_a_large_one() {
        let dir = std::env::temp_dir().join(format!("aero-icons-better-{}", std::process::id()));
        let icon = |n: u32| RgbaImage::from_pixel(n, n, image::Rgba([1, 2, 3, 255]));
        let steps = [16, 64, 16, 48, 128, 64].map(|n| save_better(&dir, "a.test", &icon(n)).unwrap());
        assert_eq!(steps, [true, true, false, false, true, true]);
        assert!(is_sharp(&load(&dir, "a.test").unwrap()) && !is_sharp(&handle(icon(48))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawn_icons_are_read_and_see_no_files() {
        let svg = |body: &str| decode(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 16">{body}</svg>"#).as_bytes());
        let icon = svg(r##"<rect width="32" height="16" fill="#f00" opacity=".5"/>"##).unwrap();
        assert_eq!((icon.dimensions(), icon.get_pixel(9, 9).0[0]), ((64, 32), 255));
        let file = std::env::temp_dir().join(format!("aero-icon-{}.svg", std::process::id()));
        std::fs::write(&file, r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16"/></svg>"#).unwrap();
        assert!(svg(&format!(r#"<image href="{}" width="32" height="16"/>"#, file.display())).is_none());
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_page_names_no_icon_in_the_house() {
        let html = r#"<link rel="icon" sizes="64x64" href="http://192.168.1.1/a.png"><link rel="icon" sizes="96x96" href="/b.png">"#;
        assert_eq!(named(html, "https://a.test/x"), ["https://a.test/b.png"]);
        assert_eq!(named(html, "http://192.168.1.1/").len(), 2);
    }

    #[test]
    fn only_sites_on_the_internet_are_asked() {
        assert!(is_public("https://web.whatsapp.com/") && is_public("http://a.com.tr"));
        for not in ["http://localhost:3000/", "http://192.168.1.1/", "http://[::1]/", "http://nas/", "http://tv.local/", "aero://settings"] {
            assert!(!is_public(not), "{not}");
        }
    }

    #[test]
    fn icon_files_are_checked_and_made_small() {
        let file = |w, h, alpha| {
            let mut out = Cursor::new(Vec::new());
            RgbaImage::from_pixel(w, h, image::Rgba([9, 9, 9, alpha])).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        assert_eq!(decode(&file(180, 90, 255)).unwrap().dimensions(), (64, 32));
        assert_eq!(decode(&file(32, 32, 255)).unwrap().dimensions(), (32, 32));
        for bad in [file(1, 1, 255), file(32, 32, 0), file(3000, 16, 255), b"<html>".to_vec()] {
            assert!(decode(&bad).is_none());
        }
    }

    /// `cargo test -p aero-app --lib icons_of_real -- --ignored --nocapture`
    #[test]
    #[ignore = "asks sites on the internet"]
    fn icons_of_real_sites() {
        for url in ["https://web.whatsapp.com/", "https://tr.wikipedia.org/", "https://www.rust-lang.org/", "https://www.instagram.com/", "https://chatgpt.com/", "https://claude.ai/", "https://kick.com/", "https://play.google.com/", "https://admin.shopify.com/", "https://www.twitch.tv/", "https://steamrip.com/", "https://dribbble.com/"] {
            println!("{url} {:?}", fetch(url).map(|i| i.dimensions()));
        }
    }

    #[test]
    fn tabs_get_a_small_one() {
        let Handle::Rgba { width, height, .. } = for_tab(&RgbaImage::new(64, 64)) else { panic!() };
        assert_eq!((width, height), (32, 32));
        let Handle::Rgba { width, .. } = for_tab(&RgbaImage::new(16, 16)) else { panic!() };
        assert_eq!(width, 16);
    }
}
