//! Design tokens from `docs/design/Rota-v2.html` (Yörünge). Every colour and
//! size the UI uses comes from here. Surfaces and accents follow the theme the
//! user picked; greys, texts and sizes are fixed.

use iced::Color;
use std::sync::RwLock;

pub const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
const fn rgba(hex: u32, a: f32) -> Color {
    let c = rgb(hex);
    Color { a, ..c }
}

/// The themes on offer. Light colours: they are read on dark surfaces.
pub const ACCENTS: [(&str, u32); 9] = [
    ("Şeftali", 0xffc299),
    ("Mercan", 0xff9e8a),
    ("Altın", 0xf2cf63),
    ("Çimen", 0xa9dc8c),
    ("Nane", 0x7fe0c3),
    ("Gök", 0x8fc8ff),
    ("Lavanta", 0xc3b1ff),
    ("Gül", 0xffa8cf),
    ("Gümüş", 0xd7dbe2),
];
/// The design's own accent; its surfaces are plain greys.
pub const PEACH: u32 = ACCENTS[0].1;

static THEME: RwLock<u32> = RwLock::new(PEACH);

pub fn set_accent(hex: u32) {
    *THEME.write().unwrap() = hex;
}

pub fn accent() -> Color {
    rgb(*THEME.read().unwrap())
}

/// `t` of `b` in `a`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |x: f32, y: f32| x + (y - x) * t;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: a.a }
}

/// A surface of the design with a breath of the theme's colour in it.
fn surface(hex: u32) -> Color {
    let a = accent();
    if a == rgb(PEACH) { rgb(hex) } else { mix(rgb(hex), a, 0.055) }
}

pub fn window_bg() -> Color {
    surface(0x151517)
}
pub fn tab_active_bg() -> Color {
    surface(0x343436)
}
pub fn addr_bg() -> Color {
    surface(0x242426)
}
pub fn suggest_bg() -> Color {
    surface(0x1e1e20)
}
pub fn page_bg() -> Color {
    surface(0x09090b)
}
pub fn panel_bg() -> Color {
    surface(0x1a191c)
}
pub fn go_bg() -> Color {
    mix(accent(), Color::WHITE, 0.2)
}
pub fn go_text() -> Color {
    mix(Color::BLACK, accent(), 0.14)
}

/// Hue in degrees, saturation and value from 0 to 1.
pub fn hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = rgb.map(|c| c as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = match () {
        _ if d == 0.0 => 0.0,
        _ if max == r => ((g - b) / d).rem_euclid(6.0),
        _ if max == g => (b - r) / d + 2.0,
        _ => (r - g) / d + 4.0,
    };
    (h * 60.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> u32 {
    let part = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    part(5.0) << 16 | part(3.0) << 8 | part(1.0)
}

pub const HOVER: Color = rgba(0xffffff, 0.075); // #ffffff13
pub const PRESSED: Color = rgba(0xffffff, 0.12);
pub const HAIRLINE: Color = rgba(0xffffff, 0.07); // #ffffff12

// Tab strip (#strip / .tab)
pub const STRIP_H: f32 = 46.0;
pub const STRIP_PAD: f32 = 7.0;
pub const TAB_H: f32 = 36.0;
pub const TAB_MIN_W: f32 = 110.0;
/// Below this there is no room for a title or a close button.
pub const TAB_ICON_ONLY_W: f32 = 62.0;
pub const TAB_PINNED_W: f32 = 38.0;
pub const TAB_GAP: f32 = 3.0;
/// Below this window width the design leaves out clock, logo and avatar.
pub const NARROW_W: f32 = 700.0;
/// Strip width taken by the + and layout buttons, the logo and the clock.
pub const STRIP_BUTTONS_W: f32 = 110.0;
/// Each of the window's own three buttons, as wide as everywhere in Windows.
pub const CAPTION_BTN_W: f32 = 46.0;
pub const CAPTION_W: f32 = 3.0 * CAPTION_BTN_W;
/// Always left empty beside the tabs, to move the window by.
pub const GRAB_W: f32 = 30.0;
pub const CLOSE_HOVER: Color = rgb(0xc42b1c);
pub const STRIP_LOGO_W: f32 = 52.0;
pub const STRIP_CLOCK_W: f32 = 58.0;
pub const TAB_MAX_W: f32 = 230.0;
pub const TAB_RADIUS: f32 = 10.0;
/// Colours of tab groups.
pub const GROUPS: [Color; 8] = [
    rgb(0x8fb8ff),
    rgb(0xff9e94),
    rgb(0xf3cf6b),
    rgb(0x9fdc94),
    rgb(0xff9fd0),
    rgb(0xc7a6ff),
    rgb(0x7fdedb),
    rgb(0xffb27a),
];
/// The sign before a group's tabs.
pub const SIGN_H: f32 = 22.0;
pub const SIGN_MAX_W: f32 = 130.0;
pub const TAB_TEXT: Color = rgb(0xc6c5c9);
pub const TAB_TEXT_ACTIVE: Color = Color::WHITE;
pub const CLOCK_TEXT: Color = rgb(0xc0bfc3);

// Left rail (v3 layout, v2 colours)
pub const RAIL_W: f32 = 62.0;
pub const RAIL_TAB: f32 = 40.0;

// Toolbar (nav)
pub const NAV_H: f32 = 52.0;
pub const NAV_TEXT: Color = rgb(0xc8c7c9);
pub const ICON: f32 = 17.0;
pub const BTN_RADIUS: f32 = 9.0;
pub const ADDR_BORDER: Color = rgba(0xffffff, 0.035); // #ffffff09
pub const ADDR_RADIUS: f32 = 20.0;
// What `view::nav_bar` puts left and right of the address field: buttons are
// ICON + 16 wide, 2 px apart, inside 5 px padding, with 9 px around the field.
pub const ADDR_LEFT: f32 = 5.0 + 3.0 * (ICON + 16.0 + 2.0) + 9.0;
pub const ADDR_RIGHT: f32 = 9.0 + 3.0 * (ICON + 16.0 + 2.0) + 5.0;
/// With the tabs on the left, the window's buttons are here.
pub const NAV_CAPTION_W: f32 = GRAB_W + CAPTION_W + 2.0 * 2.0 - 5.0;
pub const AVATAR_W: f32 = 2.0 + 42.0;
/// The button for extensions, there only with some.
pub const PUZZLE_W: f32 = 2.0 + ICON + 16.0;
/// The button that says there is a new Aero, there only then.
pub const UPDATE_W: f32 = 2.0 + 84.0;
pub const LOADING_H: f32 = 2.0;
pub const PLACEHOLDER: Color = rgb(0xa4a3aa);

// Bars between the toolbar and the page: find, permission questions
pub const BAR_H: f32 = 46.0;
pub const FIND_W: f32 = 260.0;
pub const DENIED_TEXT: Color = rgb(0xff9d8f);

// "Press Esc" note over a full-screen page
pub const HINT_W: f32 = 300.0;
pub const HINT_H: f32 = 44.0;
pub const HINT_TOP: f32 = 28.0;
pub const HINT_RADIUS: f32 = 14.0;

// An extension's popup: as large as its page asks, this large until it does
pub const POPUP_RADIUS: f32 = 12.0;
pub const PANEL_RADIUS: f32 = 16.0;
pub const PANEL_W: f32 = 380.0;
/// Between a panel and what it hangs from.
pub const PANEL_GAP: f32 = 6.0;
pub const POPUP_GAP: f32 = 6.0;
pub const POPUP_START: (f32, f32) = (320.0, 200.0);

// Address suggestions
pub const SUGGEST_ROW_H: f32 = 38.0;
pub const SUGGEST_PAD: f32 = 6.0;
pub const SUGGEST_RADIUS: f32 = 14.0;

// Page area (section)
pub const PAGE_PAD: f32 = 7.0;
pub const PAGE_RADIUS: f32 = 16.0;
pub const PAGE_BORDER: Color = HAIRLINE;

// New-tab page (article)
pub const PANEL_BORDER: Color = rgba(0xffffff, 0.125); // #ffffff20
pub const MUTED_TEXT: Color = rgb(0xcccccc);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_there_and_back() {
        for (_, hex) in ACCENTS {
            let [_, r, g, b] = hex.to_be_bytes();
            let (h, s, v) = hsv([r, g, b]);
            assert_eq!(from_hsv(h, s, v), hex, "{hex:06x}");
        }
    }
}
