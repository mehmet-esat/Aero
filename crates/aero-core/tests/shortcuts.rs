use aero_core::shortcuts::{AfterPage, Mods, Shortcut, after_page, shortcut};
use aero_core::zoom::Zoom;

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

#[test]
fn find_zoom_bookmark_downloads() {
    let shift = Mods { shift: true, ..NONE };
    assert_eq!(shortcut('F' as u32, CTRL), Some(Shortcut::Find));
    assert_eq!(shortcut(0x72, NONE), Some(Shortcut::FindStep { forward: true }));
    assert_eq!(shortcut(0x72, shift), Some(Shortcut::FindStep { forward: false }));
    assert_eq!(shortcut('D' as u32, CTRL), Some(Shortcut::Bookmark));
    assert_eq!(shortcut('J' as u32, CTRL), Some(Shortcut::Downloads));
    for (key, mods) in [(0xBB, CTRL), (0x6B, CTRL), (0xBB, CTRL_SHIFT), ('4' as u32, CTRL_SHIFT)] {
        assert_eq!(shortcut(key, mods), Some(Shortcut::Zoom(Zoom::In)), "{key:#x}");
    }
    assert_eq!(shortcut(0xBD, CTRL), Some(Shortcut::Zoom(Zoom::Out)));
    assert_eq!(shortcut(0x6D, CTRL), Some(Shortcut::Zoom(Zoom::Out)));
    assert_eq!(shortcut('0' as u32, CTRL), Some(Shortcut::Zoom(Zoom::Reset)));
    assert_eq!(shortcut(0x60, CTRL), Some(Shortcut::Zoom(Zoom::Reset)));
}

#[test]
fn history_print_full_screen_dev_tools() {
    assert_eq!(shortcut('H' as u32, CTRL), Some(Shortcut::History));
    assert_eq!(shortcut('P' as u32, CTRL), Some(Shortcut::Print));
    assert_eq!(shortcut('R' as u32, CTRL_SHIFT), Some(Shortcut::ReloadFresh));
    assert_eq!(shortcut(0x7A, NONE), Some(Shortcut::FullScreen));
    assert_eq!(shortcut(0x7B, NONE), Some(Shortcut::DevTools));
    assert_eq!(shortcut('I' as u32, CTRL_SHIFT), Some(Shortcut::DevTools));
}

#[test]
fn chromium_opens_nothing_of_its_own() {
    let alt_gr = Mods { ctrl: true, shift: false, alt: true };
    assert_eq!(shortcut('N' as u32, CTRL), Some(Shortcut::NewWindow));
    assert_eq!(shortcut('N' as u32, CTRL_SHIFT), Some(Shortcut::NewPrivate));
    // Bookmark manager, clear history, open a file, menu, help, caret browsing.
    for (key, mods) in [(0x4F, CTRL_SHIFT), (0x2E, CTRL_SHIFT), (0x4F, CTRL), (0x46, ALT), (0x70, NONE), (0x76, NONE)] {
        assert_eq!(after_page(key, mods), AfterPage::Nothing, "{key:#x}");
    }
    assert_eq!(after_page('U' as u32, CTRL), AfterPage::ViewSource);
    // Save, Alt+F4, "@" on a Turkish keyboard, a letter, Escape, Enter.
    for (key, mods) in [('S' as u32, CTRL), (0x73, ALT), ('Q' as u32, alt_gr), (0x41, NONE), (0x1B, NONE), (0x0D, NONE)] {
        assert_eq!(after_page(key, mods), AfterPage::Chromium, "{key:#x}");
    }
}
