//! The page's right-click menu, on top of Chromium's own entries.

use crate::chrome::VIEW_SOURCE;
use crate::client::{Shared, uf};
use aero_core::engine::{EngineEvent, PopupKind};
use aero_core::ids::TabId;
use aero_core::lang::{tr, tr_with};
use cef::*;
use std::sync::Arc;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::WindowsAndMessaging::{WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE};

// MENU_ID_USER_FIRST is 26500.
const OPEN_LINK: i32 = 26501;
const COPY_LINK: i32 = 26502;
const OPEN_IMAGE: i32 = 26503;
const SAVE_IMAGE: i32 = 26504;
const COPY_IMAGE_URL: i32 = 26505;
const SEARCH: i32 = 26506;
const INSPECT: i32 = 26507;
const OPEN_BESIDE: i32 = 26508;

wrap_context_menu_handler! {
    pub struct AeroMenu {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let (Some(p), Some(m)) = (params, model) else { return };
            crate::chrome::trim_menu(m);
            let mut ours: Vec<(i32, String)> = Vec::new();
            if !uf(&p.link_url()).is_empty() {
                ours.push((OPEN_LINK, tr("Open link in a new tab").into()));
                ours.push((OPEN_BESIDE, tr("Open link side by side").into()));
                ours.push((COPY_LINK, tr("Copy link address").into()));
            }
            if p.media_type() == ContextMenuMediaType::IMAGE && !uf(&p.source_url()).is_empty() {
                ours.push((OPEN_IMAGE, tr("Open image in a new tab").into()));
                ours.push((SAVE_IMAGE, tr("Download image").into()));
                ours.push((COPY_IMAGE_URL, tr("Copy image address").into()));
            }
            if p.is_editable() == 0
                && let Some(text) = search_label(&uf(&p.selection_text()))
            {
                ours.push((SEARCH, text));
            }
            if !ours.is_empty() && m.count() > 0 {
                m.insert_separator_at(0);
            }
            for (i, (id, label)) in ours.iter().enumerate() {
                m.insert_item_at(i, *id, Some(&CefString::from(label.as_str())));
            }
            m.add_separator();
            m.add_item(INSPECT, Some(&CefString::from(tr("Inspect"))));
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: i32,
            _event_flags: EventFlags,
        ) -> i32 {
            let (Some(b), Some(p)) = (browser, params) else { return 0 };
            let behind = PopupKind::Tab { foreground: false };
            let open = |url, kind| {
                self.shared.send(EngineEvent::OpenRequested { opener: self.tab, url, kind });
            };
            match command_id {
                OPEN_LINK => open(uf(&p.link_url()), behind),
                OPEN_BESIDE => open(uf(&p.link_url()), PopupKind::Beside),
                OPEN_IMAGE => open(uf(&p.source_url()), behind),
                COPY_LINK => copy(&uf(&p.unfiltered_link_url())),
                COPY_IMAGE_URL => copy(&uf(&p.source_url())),
                SAVE_IMAGE => {
                    if let Some(h) = b.host() {
                        h.start_download(Some(&CefString::from(&p.source_url())));
                    }
                }
                SEARCH => {
                    let text = uf(&p.selection_text());
                    self.shared.send(EngineEvent::SearchRequested { opener: self.tab, text });
                }
                VIEW_SOURCE => view_source(&self.shared, self.tab, b),
                INSPECT => dev_tools(b, Some(Point { x: p.xcoord(), y: p.ycoord() })),
                _ => return 0,
            }
            1
        }
    }
}

/// `None` if nothing is selected. `&` marks a menu's shortcut letter.
fn search_label(selected: &str) -> Option<String> {
    const MAX: usize = 30;
    let text = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let short: String = text.chars().take(MAX).collect();
    let more = if text.chars().count() > MAX { "…" } else { "" };
    Some(tr_with("Search for “{0}”", &[&(short.replace('&', "&&") + more)]))
}

pub fn view_source(shared: &Shared, tab: TabId, browser: &Browser) {
    let Some(frame) = browser.main_frame() else { return };
    let kind = PopupKind::Tab { foreground: true };
    let url = format!("view-source:{}", uf(&frame.url()));
    shared.send(EngineEvent::OpenRequested { opener: tab, url, kind });
}

wrap_client! {
    struct DevToolsClient {}

    impl Client {}
}

pub fn dev_tools(browser: &Browser, inspect: Option<Point>) {
    let Some(host) = browser.host() else { return };
    let info = WindowInfo {
        style: WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
        bounds: Rect { x: 120, y: 120, width: 1200, height: 800 },
        window_name: CefString::from(tr("Developer tools")),
        ..Default::default()
    };
    // Without a client of its own, `stray` would take it for an extension's window.
    let mut client = DevToolsClient::new();
    host.show_dev_tools(Some(&info), Some(&mut client), Some(&BrowserSettings::default()), inspect.as_ref());
}

fn copy(text: &str) {
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the block is as large as what is copied into it; Windows owns it
    // once `SetClipboardData` has taken it.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return;
        }
        EmptyClipboard();
        let block = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        let to = GlobalLock(block);
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), to.cast(), wide.len());
            GlobalUnlock(block);
            SetClipboardData(CF_UNICODETEXT, block);
        }
        CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::search_label;

    #[test]
    fn search_label_is_one_short_line() {
        assert_eq!(search_label(" \n "), None);
        assert_eq!(search_label("R&D\n ekibi").as_deref(), Some("Search for “R&&D ekibi”"));
        assert_eq!(search_label(&"ş".repeat(40)).unwrap(), format!("Search for “{}…”", "ş".repeat(30)));
    }
}
