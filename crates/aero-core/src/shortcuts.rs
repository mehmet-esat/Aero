//! Browser keyboard shortcuts, shared by the shell and the page. Keys are
//! Windows virtual-key codes: both iced and CEF can produce those.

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
    Back,
    Forward,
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
    pub const F5: u32 = 0x74;
}

pub fn shortcut(key: u32, m: Mods) -> Option<Shortcut> {
    use Shortcut::*;
    match (m.ctrl, m.shift, m.alt) {
        (true, false, false) => match key {
            vk::TAB => Some(NextTab),
            vk::F5 => Some(Reload),
            0x31..=0x38 => Some(SelectTab((key - 0x31) as usize)),
            0x39 => Some(LastTab),
            _ => match char::from_u32(key)? {
                'T' => Some(NewTab),
                'W' => Some(CloseTab),
                'L' => Some(FocusAddress),
                'R' => Some(Reload),
                _ => None,
            },
        },
        (true, true, false) => match key {
            vk::TAB => Some(PrevTab),
            0x54 => Some(ReopenTab),
            _ => None,
        },
        (false, false, true) => match key {
            vk::LEFT => Some(Back),
            vk::RIGHT => Some(Forward),
            _ => None,
        },
        (false, false, false) => match key {
            vk::F5 => Some(Reload),
            vk::ESCAPE => Some(Escape),
            _ => None,
        },
        // Ctrl+Alt is AltGr, which types characters on many layouts.
        _ => None,
    }
}
