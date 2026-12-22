//! Design tokens from `docs/design/Rota-v2.html` (Yörünge). Every colour and
//! size the UI uses comes from here.

use iced::Color;

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
const fn rgba(hex: u32, a: f32) -> Color {
    let c = rgb(hex);
    Color { a, ..c }
}

pub const WINDOW_BG: Color = rgb(0x151517);
pub const ACCENT: Color = rgb(0xffc299);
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
/// Below this window height the new-tab page leaves out the lettering.
pub const LOW_H: f32 = 550.0;
/// Strip width taken by the + and layout buttons, the logo and the clock.
pub const STRIP_BUTTONS_W: f32 = 110.0;
pub const STRIP_LOGO_W: f32 = 52.0;
pub const STRIP_CLOCK_W: f32 = 58.0;
pub const TAB_MAX_W: f32 = 230.0;
pub const TAB_RADIUS: f32 = 10.0;
pub const TAB_ACTIVE_BG: Color = rgb(0x343436);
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
pub const ADDR_BG: Color = rgb(0x242426);
pub const ADDR_BORDER: Color = rgba(0xffffff, 0.035); // #ffffff09
pub const ADDR_RADIUS: f32 = 20.0;
// What `view::nav_bar` puts left and right of the address field: buttons are
// ICON + 16 wide, 2 px apart, inside 5 px padding, with 9 px around the field.
pub const ADDR_LEFT: f32 = 5.0 + 3.0 * (ICON + 16.0 + 2.0) + 9.0;
pub const ADDR_RIGHT: f32 = 9.0 + 3.0 * (ICON + 16.0 + 2.0) + 5.0;
pub const AVATAR_W: f32 = 2.0 + 42.0;
pub const LOADING_H: f32 = 2.0;
pub const PLACEHOLDER: Color = rgb(0xa4a3aa);
pub const AVATAR_BG: Color = rgb(0xffd3b3);
pub const AVATAR_TEXT: Color = rgb(0x452416);

// Bars between the toolbar and the page: find, permission questions
pub const BAR_H: f32 = 46.0;
pub const FIND_W: f32 = 260.0;
pub const DENIED_TEXT: Color = rgb(0xff9d8f);

// "Press Esc" note over a full-screen page
pub const HINT_W: f32 = 300.0;
pub const HINT_H: f32 = 44.0;
pub const HINT_TOP: f32 = 28.0;
pub const HINT_RADIUS: f32 = 14.0;

// Address suggestions
pub const SUGGEST_ROW_H: f32 = 38.0;
pub const SUGGEST_PAD: f32 = 6.0;
pub const SUGGEST_RADIUS: f32 = 14.0;
pub const SUGGEST_BG: Color = rgb(0x1e1e20);

// Page area (section)
pub const PAGE_PAD: f32 = 7.0;
pub const PAGE_RADIUS: f32 = 16.0;
pub const PAGE_BORDER: Color = HAIRLINE;
pub const PAGE_BG: Color = rgb(0x09090b);

// New-tab page (article)
pub const SEARCH_BG: Color = rgba(0x202022, 0.93); // #202022ed
pub const SEARCH_BORDER: Color = rgba(0xffffff, 0.18); // #ffffff2e
pub const SEARCH_PLACEHOLDER: Color = rgb(0xb6b4b7);
pub const GO_BG: Color = rgb(0xffd0b0);
pub const GO_TEXT: Color = rgb(0x291813);
pub const TILE_BG: Color = rgba(0x242225, 0.91); // #242225e8
pub const TILE_BORDER: Color = rgba(0xffffff, 0.11); // #ffffff1c
pub const TILE_LABEL: Color = rgb(0xe3dede);
pub const CAPTION_TEXT: Color = rgb(0xddd7d3);
pub const PANEL_BG: Color = rgba(0x1a191c, 0.95); // #1a191cf2
pub const PANEL_BORDER: Color = rgba(0xffffff, 0.125); // #ffffff20
pub const BACKDROP: Color = rgba(0x061118, 0.5);
pub const MUTED_TEXT: Color = rgb(0xcccccc);
