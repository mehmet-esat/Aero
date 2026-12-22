//! Line icons from the design (24×24, stroke 1.7, round caps), plus the logo
//! and the shortcut tiles' brand marks.

use iced::widget::svg::Handle;

fn line(d: &str, width: f32) -> Handle {
    Handle::from_memory(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="white" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round" d="{d}"/></svg>"#
    ).into_bytes())
}

macro_rules! icons {
    ($($name:ident = $d:expr;)*) => {
        $(pub fn $name() -> Handle { line($d, 1.7) })*
    };
}

icons! {
    side = "M3 5H21V19H3Z M10 5V19";
    plus = "M5 12H19M12 5V19";
    x = "M6 6L18 18M18 6L6 18";
    star = "M12 2L15 9 22 10 17 15 18 22 12 18 6 22 7 15 2 10 9 9Z";
    down = "M12 3V16M7 11L12 16 17 11M4 17V21H20V17";
    back = "M20 12H4L11 5M4 12L11 19";
    next = "M4 12H20L13 5M20 12L13 19";
    refresh = "M20 4V10H14M20 10A8.5 8.5 0 1 0 20 15";
    search = "M17 10a7 7 0 1 1-14 0a7 7 0 1 1 14 0M15 15L21 21";
    shield = "M12 2L21 6V11Q21 18 12 22Q3 18 3 11V6ZM8 12L11 15 16 9";
    edit = "M4 20L5 15 17 3 21 7 9 19ZM14 6L18 10";
    gear = "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6M12 2.5V6M12 18V21.5M2.5 12H6M18 12H21.5M5.3 5.3L7.8 7.8M16.2 16.2L18.7 18.7M18.7 5.3L16.2 7.8M7.8 16.2L5.3 18.7";
    up = "M5 15L12 8L19 15";
    below = "M5 9L12 16L19 9";
    home = "M3 11L12 3 21 11V21H15V14H9V21H3Z";
    moon = "M20 15A9 9 0 0 1 9 3A9 9 0 1 0 20 15Z";
    globe = "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12H21M12 3Q16 7.5 12 21M12 3Q8 7.5 12 21";
}

/// The star of a page that is bookmarked.
pub fn star_full() -> Handle {
    color_svg(r#"<path fill="white" d="M12 2L15 9 22 10 17 15 18 22 12 18 6 22 7 15 2 10 9 9Z"/>"#)
}

pub fn dots() -> Handle {
    line("M5 12h.2M12 12h.2M19 12h.2", 3.5)
}

/// The Aero "Kanat" mark (an arrowhead in two shades of peach).
/// Source of truth: `assets/logo/aero-mark.svg`; the app icon is built from it
/// by `examples/gen_icons.rs`.
pub fn logo() -> Handle {
    Handle::from_memory(&include_bytes!("../assets/logo/aero-mark.svg")[..])
}

/// The "AERO" lettering for the new-tab page: thin, wide caps; the A has no
/// crossbar so it echoes the Kanat mark.
pub fn wordmark() -> Handle {
    Handle::from_memory(&include_bytes!("../assets/logo/aero-word.svg")[..])
}

fn color_svg(body: &str) -> Handle {
    Handle::from_memory(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#).into_bytes())
}

/// Shortcut tiles on the new-tab page: (label, address, icon).
pub fn shortcuts() -> Vec<(&'static str, &'static str, Handle)> {
    let figma: String = ["#fc563b", "#ff907a", "#ae62ff", "#2ac5ff", "#24ca90"]
        .iter()
        .enumerate()
        .map(|(i, c)| format!(r#"<circle fill="{c}" cx="{}" cy="{}" r="4"/>"#, 8 + 8 * (i % 2), 4 + 8 * (i / 2)))
        .collect();
    vec![
        ("GitHub", "https://github.com", color_svg(r##"<path fill="white" d="M12 1A11 11 0 0 0 9 22.6V20Q5 21 4 17Q6 17 6 18Q8 19 9 18L10 17Q3 16 6 9L6 5L10 7H14L18 5V9Q21 16 14 17L15 19V22.6A11 11 0 0 0 12 1"/>"##)),
        ("YouTube", "https://youtube.com", color_svg(r##"<rect y="4" width="24" height="16" rx="5" fill="#f22"/><path fill="white" d="M10 8L17 12 10 16Z"/>"##)),
        ("Spotify", "https://open.spotify.com", color_svg(r##"<circle cx="12" cy="12" r="11" fill="#35dc79"/><path stroke="#10251f" stroke-width="2" fill="none" d="M5 9Q12 6 19 10M6 13Q12 10 18 14M7 16Q12 14 17 17"/>"##)),
        ("Gmail", "https://mail.google.com", color_svg(r##"<path stroke="#ea5348" stroke-width="4" fill="none" d="M3 19V6L12 13 21 6V19"/><path stroke="#559afa" stroke-width="4" d="M3 19V9"/><path stroke="#57bd79" stroke-width="4" d="M21 19V9"/>"##)),
        ("Figma", "https://figma.com", color_svg(&figma)),
    ]
}
