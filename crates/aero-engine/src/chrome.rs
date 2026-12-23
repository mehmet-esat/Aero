//! Tabs are Chrome style browsers, so Chrome's own menu entries and bubbles come
//! along. Those that would open Chrome's windows and pages, or show what Aero has
//! itself, are kept out here; its shortcuts are in `input.rs`.

use cef::*;
use std::sync::atomic::{AtomicBool, Ordering};

// From cef_command_ids.h.
pub const VIEW_SOURCE: i32 = 35002;

/// Whether this entry of Chrome's menu stays.
fn allowed(command: i32) -> bool {
    matches!(command,
        // Back, forward, reload, stop, reload without the cache.
        33000..=33002 | 33006 | 33007
        // Print, save the page, cut, copy, paste.
        | 35003 | 35004 | 36000..=36003
        // Spelling and writing direction, with their submenus.
        | 41000..=41130 | 57328 | 57329 | 57311 | 57313
        // Entries of the page itself and of extensions.
        | 47000..=49999
        // Save link, copy link text; save, copy and load image.
        | 50103 | 50107 | 50120 | 50122 | 50126
        // Video and sound: save, copy, picture in picture, loop, controls, rotate.
        | 50129..=50133 | 50137 | 50140..=50143
        // Editing, link to the selected text.
        | 50150..=50160 | 50168
        // Suggest a password, leave full screen, reload the frame, passkey, emoji.
        | 50176 | 50177 | 50180 | 50194 | 50220 | 52998 | 53000 | 53002)
}

/// Leaves only allowed entries in a page's menu.
pub fn trim_menu(menu: &MenuModel) {
    let is_line = |i| menu.type_at(i) == MenuItemType::SEPARATOR;
    let mut i = 0;
    while i < menu.count() {
        let drop = if is_line(i) {
            // Not first, and not after another one.
            i == 0 || is_line(i - 1)
        } else {
            let id = menu.command_id_at(i);
            id != VIEW_SOURCE && !allowed(id)
        };
        if drop {
            menu.remove_at(i);
        } else {
            i += 1;
        }
    }
    if menu.count() > 0 && is_line(menu.count() - 1) {
        menu.remove_at(menu.count() - 1);
    }
}

/// Settings of the profile, once. It is loaded only when the first tab exists.
pub fn set_preferences(browser: &Browser) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(context) = browser.host().and_then(|h| h.request_context()) else { return };
    for name in [
        // Aero shows downloads itself.
        "download_bubble.partial_view_enabled",
        // Asks Google about every password typed in, and always gets an error: that
        // needs a key CEF does not have (docs/notes/network.md).
        "profile.password_manager_leak_detection",
    ] {
        let Some(mut off) = value_create() else { return };
        off.set_bool(0);
        let name = CefString::from(name);
        // An empty one would go over as null, and CEF would refuse the call.
        let mut error = CefString::from("?");
        if context.set_preference(Some(&name), Some(&mut off), Some(&mut error)) == 0 {
            eprintln!("preference {name}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn chromes_own_windows_and_pages_stay_closed() {
        let copy = 50150;
        let extension_entry = 49000;
        assert!(allowed(copy) && allowed(extension_entry));
        let (new_window, incognito, history, downloads, options, open_in_incognito) =
            (34000, 34001, 40010, 40012, 40015, 50102);
        for id in [new_window, incognito, history, downloads, options, open_in_incognito] {
            assert!(!allowed(id), "{id}");
        }
    }
}
