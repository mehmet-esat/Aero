use aero_core::shortcuts::{Mods, Shortcut, shortcut};

const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };
const CTRL: Mods = Mods { ctrl: true, ..NONE };
const CTRL_SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false };
const ALT: Mods = Mods { alt: true, ..NONE };

#[test]
fn tab_shortcuts() {
    assert_eq!(shortcut('T' as u32, CTRL), Some(Shortcut::NewTab));
    assert_eq!(shortcut('W' as u32, CTRL), Some(Shortcut::CloseTab));
    assert_eq!(shortcut('T' as u32, CTRL_SHIFT), Some(Shortcut::ReopenTab));
    assert_eq!(shortcut(0x09, CTRL), Some(Shortcut::NextTab));
    assert_eq!(shortcut(0x09, CTRL_SHIFT), Some(Shortcut::PrevTab));
    assert_eq!(shortcut('1' as u32, CTRL), Some(Shortcut::SelectTab(0)));
    assert_eq!(shortcut('8' as u32, CTRL), Some(Shortcut::SelectTab(7)));
    assert_eq!(shortcut('9' as u32, CTRL), Some(Shortcut::LastTab));
}

#[test]
fn page_shortcuts() {
    assert_eq!(shortcut('L' as u32, CTRL), Some(Shortcut::FocusAddress));
    assert_eq!(shortcut('R' as u32, CTRL), Some(Shortcut::Reload));
    assert_eq!(shortcut(0x74, NONE), Some(Shortcut::Reload));
    assert_eq!(shortcut(0x25, ALT), Some(Shortcut::Back));
    assert_eq!(shortcut(0x27, ALT), Some(Shortcut::Forward));
    assert_eq!(shortcut(0x1B, NONE), Some(Shortcut::Escape));
}

#[test]
fn altgr_is_text_not_a_shortcut() {
    // AltGr arrives as Ctrl+Alt; on a Turkish keyboard AltGr+T types a lira sign.
    let altgr = Mods { ctrl: true, shift: false, alt: true };
    for k in ['T', 'W', 'L', 'R', '1', '9'] {
        assert_eq!(shortcut(k as u32, altgr), None, "{k}");
    }
}

#[test]
fn plain_keys_belong_to_the_page() {
    assert_eq!(shortcut('T' as u32, NONE), None);
    assert_eq!(shortcut(0x09, NONE), None);
    assert_eq!(shortcut(0x25, NONE), None);
}
