//! Browser keyboard shortcuts, shared by the shell and the page. Keys are
//! Windows virtual-key codes: both iced and CEF can produce those.

use crate::zoom::Zoom;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    /// Zero-based, Ctrl+1 … Ctrl+8.
    SelectTab(usize),
    LastTab,
    FocusAddress,
    Reload,
    /// Skips the cache.
    ReloadFresh,
    Back,
    Forward,
    Find,
    /// Next or previous match.
    FindStep { forward: bool },
    Zoom(Zoom),
    Bookmark,
    Downloads,
    History,
    Print,
    FullScreen,
    DevTools,
    /// Stops loading or closes what is open. The page still gets the key too.
    Escape,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub mod vk {
    pub const TAB: u32 = 0x09;
    pub const ESCAPE: u32 = 0x1B;
    pub const LEFT: u32 = 0x25;
    pub const RIGHT: u32 = 0x27;
    pub const F3: u32 = 0x72;
    pub const F5: u32 = 0x74;
    pub const F11: u32 = 0x7A;
    pub const F12: u32 = 0x7B;
    pub const PLUS: u32 = 0xBB;
    pub const MINUS: u32 = 0xBD;
    pub const NUM_0: u32 = 0x60;
    pub const NUM_PLUS: u32 = 0x6B;
    pub const NUM_MINUS: u32 = 0x6D;
}

pub fn shortcut(key: u32, m: Mods) -> Option<Shortcut> {
    use Shortcut::*;
    match (m.ctrl, m.shift, m.alt) {
        (true, false, false) => match key {
            vk::TAB => Some(NextTab),
            vk::F5 => Some(ReloadFresh),
            vk::PLUS | vk::NUM_PLUS => Some(Zoom(self::Zoom::In)),
            vk::MINUS | vk::NUM_MINUS => Some(Zoom(self::Zoom::Out)),
            0x30 | vk::NUM_0 => Some(Zoom(self::Zoom::Reset)),
            0x31..=0x38 => Some(SelectTab((key - 0x31) as usize)),
            0x39 => Some(LastTab),
            _ => match char::from_u32(key)? {
                'T' => Some(NewTab),
                'W' => Some(CloseTab),
                'L' => Some(FocusAddress),
                'R' => Some(Reload),
                'F' => Some(Find),
                'G' => Some(FindStep { forward: true }),
                'D' => Some(Bookmark),
                'J' => Some(Downloads),
                'H' => Some(History),
                'P' => Some(Print),
                _ => None,
            },
        },
        (true, true, false) => match key {
            vk::TAB => Some(PrevTab),
            0x54 => Some(ReopenTab),
            0x47 => Some(FindStep { forward: false }),
            0x52 => Some(ReloadFresh),
            0x49 => Some(DevTools),
            // Where "+" needs Shift: its own key, or 4 on a Turkish Q keyboard.
            vk::PLUS | 0x34 => Some(Zoom(self::Zoom::In)),
            _ => None,
        },
        (false, false, true) => match key {
            vk::LEFT => Some(Back),
            vk::RIGHT => Some(Forward),
            _ => None,
        },
        (false, false, false) => match key {
            vk::F5 => Some(Reload),
            vk::F3 => Some(FindStep { forward: true }),
            vk::F11 => Some(FullScreen),
            vk::F12 => Some(DevTools),
            vk::ESCAPE => Some(Escape),
            _ => None,
        },
        (false, true, false) => (key == vk::F3).then_some(FindStep { forward: false }),
        // Ctrl+Alt is AltGr, which types characters on many layouts.
        _ => None,
    }
}
