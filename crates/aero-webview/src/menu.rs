//! Aero's entries in the menu of a page, above WebView2's own.

use crate::Shared;
use crate::view::{self, flag, text};
use aero_core::engine::{EngineEvent, PopupKind};
use aero_core::ids::TabId;
use aero_core::lang::tr;
use std::sync::Arc;
use webview2_com::ContextMenuRequestedEventHandler;
use webview2_com::CustomItemSelectedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{HSTRING, Interface, Result};

pub fn listen(shared: &Arc<Shared>, tab: TabId, page: &ICoreWebView2) -> Result<()> {
    let s = shared.clone();
    let asked = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| args.map_or(Ok(()), |a| fill(&s, tab, &a))));
    let mut token = 0;
    // SAFETY: valid pointers; the handler runs on this thread.
    unsafe { page.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&asked, &mut token) }
}

fn fill(shared: &Arc<Shared>, tab: TabId, args: &ICoreWebView2ContextMenuRequestedEventArgs) -> Result<()> {
    let Some(env) = view::env() else { return Ok(()) };
    // SAFETY: valid pointers; the handlers run on this thread.
    unsafe {
        let env: ICoreWebView2Environment9 = env.cast()?;
        let (at, items) = (args.ContextMenuTarget()?, args.MenuItems()?);
        let opens = |url: String, kind| EngineEvent::OpenRequested { opener: tab, url, kind };
        let mut ours: Vec<(String, EngineEvent)> = Vec::new();
        if flag(|b| at.HasLinkUri(b)) {
            let url = text(|p| at.LinkUri(p));
            ours.push((tr("Open link in a new tab").into(), opens(url.clone(), PopupKind::Tab { foreground: false })));
            ours.push((tr("Open link side by side").into(), opens(url, PopupKind::Beside)));
        }
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
        at.Kind(&mut kind)?;
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE && flag(|b| at.HasSourceUri(b)) {
            ours.push((tr("Open image in a new tab").into(), opens(text(|p| at.SourceUri(p)), PopupKind::Tab { foreground: false })));
        }
        if flag(|b| at.HasSelection(b)) && !flag(|b| at.IsEditable(b)) {
            let selected = text(|p| at.SelectionText(p));
            if let Some(label) = aero_core::menu::search_label(&selected) {
                ours.push((label, EngineEvent::SearchRequested { opener: tab, text: selected }));
            }
        }
        // It would open a window outside Aero, or a tab like ours does.
        let mut count = 0;
        items.Count(&mut count)?;
        for i in (0..count).rev() {
            let theirs = items.GetValueAtIndex(i)?;
            match text(|p| theirs.Name(p)).as_str() {
                "openLinkInNewWindow" => items.RemoveValueAtIndex(i)?,
                // It would send the form of the page again without asking.
                "reload" if view::get(tab).is_some_and(|v| v.sent.get()) => {
                    let asks = item(&env, shared, &text(|p| theirs.Label(p)), EngineEvent::AsksResend { tab, fresh: false })?;
                    items.RemoveValueAtIndex(i)?;
                    items.InsertValueAtIndex(i, &asks)?;
                }
                _ => {}
            }
        }
        if ours.is_empty() {
            return Ok(());
        }
        items.InsertValueAtIndex(0, &env.CreateContextMenuItem(&HSTRING::new(), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR)?)?;
        for (label, event) in ours.into_iter().rev() {
            items.InsertValueAtIndex(0, &item(&env, shared, &label, event)?)?;
        }
    }
    Ok(())
}

/// An item of ours that says `event` when it is chosen.
fn item(env: &ICoreWebView2Environment9, shared: &Arc<Shared>, label: &str, event: EngineEvent) -> Result<ICoreWebView2ContextMenuItem> {
    // SAFETY: valid pointers; the handler runs on this thread.
    unsafe {
        let item = env.CreateContextMenuItem(&HSTRING::from(label), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
        let s = shared.clone();
        let mut token = 0;
        let chosen = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
            s.send(event.clone());
            Ok(())
        }));
        item.add_CustomItemSelected(&chosen, &mut token)?;
        Ok(item)
    }
}
