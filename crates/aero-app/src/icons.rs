//! Line icons from the design (24×24, stroke 1.7, round caps), plus the logo.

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
    reader = "M12 7C12 5 10.5 4 8 4H2.5V18.5H8.5C10.5 18.5 12 19.5 12 21M12 7C12 5 13.5 4 16 4H21.5V18.5H15.5C13.5 18.5 12 19.5 12 21M12 7V21";
    danger = "M12 3.5L22 20.5H2ZM12 10V14.5M12 17.6V17.7";
    edit = "M4 20L5 15 17 3 21 7 9 19ZM14 6L18 10";
    gear = "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6M12 2.5V6M12 18V21.5M2.5 12H6M18 12H21.5M5.3 5.3L7.8 7.8M16.2 16.2L18.7 18.7M18.7 5.3L16.2 7.8M7.8 16.2L5.3 18.7";
    up = "M5 15L12 8L19 15";
    below = "M5 9L12 16L19 9";
    home = "M3 11L12 3 21 11V21H15V14H9V21H3Z";
    sound = "M4 9V15H8L13 19V5L8 9ZM16.5 9A4 4 0 0 1 16.5 15M19 6.5A8 8 0 0 1 19 17.5";
    muted = "M4 9V15H8L13 19V5L8 9ZM17 9.5L21.5 14.5M21.5 9.5L17 14.5";
    moon = "M20 15A9 9 0 0 1 9 3A9 9 0 1 0 20 15Z";
    back_in_time = "M4 12a8.5 8.5 0 1 0 3-6.5M4 3V7.5H8.5M12 7V12L15.5 14";
    translate = "M3 5H14M8.5 3V5M12 5Q10.5 11 4 14.5M5.5 8Q7.5 12 12.5 14M12 21L16.5 10.5 21 21M13.6 17.5H19.4";
    globe = "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12H21M12 3Q16 7.5 12 21M12 3Q8 7.5 12 21";
}

/// The star of a page that is bookmarked.
pub fn star_full() -> Handle {
    color_svg(r#"<path fill="white" d="M12 2L15 9 22 10 17 15 18 22 12 18 6 22 7 15 2 10 9 9Z"/>"#)
}

// The window's buttons, as Windows 11 draws them: 10 pixels, thin, at size 24.
pub fn minimize() -> Handle {
    line("M7 12.5H17", 1.0)
}

pub fn maximize() -> Handle {
    line("M7.5 7.5H16.5V16.5H7.5Z", 1.0)
}

pub fn restore() -> Handle {
    line("M7.5 9.5H14.5V16.5H7.5ZM9.5 9.5V7.5H16.5V14.5H14.5", 1.0)
}

pub fn close() -> Handle {
    line("M7.5 7.5L16.5 16.5M16.5 7.5L7.5 16.5", 1.1)
}

/// A hat and glasses: a private window.
pub fn private() -> Handle {
    line("M3.5 11h17M7 11l1.4-5.5h7.2L17 11M10 16.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM19 16.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM10 16.5h4", 1.7)
}

/// A piece of a puzzle: extensions.
pub fn puzzle() -> Handle {
    line("M9.5 5.5a2.3 2.3 0 0 1 4.6 0V7H18a1 1 0 0 1 1 1v3.6h-1.2a2.3 2.3 0 0 0 0 4.6H19V20a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1h3.5Z", 1.7)
}

/// A page with a film in it: the second engine shows it.
pub fn compat() -> Handle {
    line("M5.5 5h13A1.5 1.5 0 0 1 20 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5v-11A1.5 1.5 0 0 1 5.5 5ZM10 9.2v5.6l4.6-2.8Z", 1.7)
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

/// Marks of the sites offered before the user has visited any.
pub fn site_mark(url: &str) -> Option<Handle> {
    let is = |start: &str| url.strip_prefix("https://").is_some_and(|u| u.strip_prefix("www.").unwrap_or(u).starts_with(start));
    let body = match () {
        _ if is("youtube.com/") => r##"<rect y="4" width="24" height="16" rx="5" fill="#f22"/><path fill="white" d="M10 8L17 12 10 16Z"/>"##,
        _ if is("mail.google.com/") => {
            r##"<path stroke="#ea5348" stroke-width="4" fill="none" d="M3 19V6L12 13 21 6V19"/><path stroke="#559afa" stroke-width="4" d="M3 19V9"/><path stroke="#57bd79" stroke-width="4" d="M21 19V9"/>"##
        }
        _ if is("github.com/") => {
            r##"<path fill="white" d="M12 1A11 11 0 0 0 9 22.6V20Q5 21 4 17Q6 17 6 18Q8 19 9 18L10 17Q3 16 6 9L6 5L10 7H14L18 5V9Q21 16 14 17L15 19V22.6A11 11 0 0 0 12 1"/>"##
        }
        _ if is("open.spotify.com/") => {
            r##"<circle cx="12" cy="12" r="11" fill="#35dc79"/><path stroke="#10251f" stroke-width="2" fill="none" d="M5 9Q12 6 19 10M6 13Q12 10 18 14M7 16Q12 14 17 17"/>"##
        }
        _ if is("tr.wikipedia.org/") => {
            r##"<path stroke="white" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" fill="none" d="M2 6H6M8.5 6H12.5M18 6H22M4 6L9.5 19 15 6.5M10.5 6L16 19 20.5 6"/>"##
        }
        _ if is("google.com/maps") => {
            r##"<path fill="#ea4335" d="M12 1A8 8 0 0 0 4 9C4 14.5 12 23 12 23S20 14.5 20 9A8 8 0 0 0 12 1Z"/><circle cx="12" cy="9" r="3" fill="white"/>"##
        }
        _ => return None,
    };
    Some(color_svg(body))
}

fn color_svg(body: &str) -> Handle {
    Handle::from_memory(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#).into_bytes())
}
