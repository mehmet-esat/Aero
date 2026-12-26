//! Camera, microphone and the like. The shell asks the user and remembers the
//! answer; WebView2 keeps none, so that there is one place to take it back.

use crate::{FIRST_ASK, Shared, view};
use aero_core::engine::{EngineEvent, PermissionAnswer};
use aero_core::ids::TabId;
use aero_core::permission::{Permission, origin_of};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

struct Ask {
    tab: TabId,
    kind: Permission,
    args: ICoreWebView2PermissionRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

thread_local! {
    static WAITING: RefCell<HashMap<u64, Ask>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(FIRST_ASK) };
}

pub fn requested(shared: &Shared, tab: TabId, args: ICoreWebView2PermissionRequestedEventArgs) -> windows::core::Result<()> {
    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
    // SAFETY: a valid pointer.
    unsafe { args.PermissionKind(&mut kind)? };
    let kind = match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => Permission::Camera,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Permission::Microphone,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Permission::Location,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Permission::Notifications,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => Permission::Downloads,
        // WebView2 asks by itself.
        _ => return Ok(()),
    };
    // SAFETY: valid pointers throughout.
    let deferral = unsafe {
        if let Ok(a) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
            a.SetSavesInProfile(false)?;
        }
        args.GetDeferral()?
    };
    // SAFETY: as above.
    let origin = view::text(|p| unsafe { args.Uri(p) });
    let origin = origin_of(&origin).unwrap_or(origin);
    let id = NEXT.replace(NEXT.get() + 1);
    WAITING.with_borrow_mut(|w| w.insert(id, Ask { tab, kind, args, deferral }));
    shared.send(EngineEvent::PermissionAsked { tab, id, origin, kinds: vec![kind] });
    Ok(())
}

pub fn answer(id: u64, answer: PermissionAnswer) {
    let Some(ask) = WAITING.with_borrow_mut(|w| w.remove(&id)) else { return };
    if answer == PermissionAnswer::Allow
        && matches!(ask.kind, Permission::Camera | Permission::Microphone)
        && let Some(v) = view::get(ask.tab)
    {
        v.capturing.set(true);
    }
    let state = match answer {
        PermissionAnswer::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        PermissionAnswer::Deny | PermissionAnswer::Dismiss => COREWEBVIEW2_PERMISSION_STATE_DENY,
    };
    // SAFETY: a page that has gone only makes the calls fail.
    unsafe {
        let _ = ask.args.SetState(state);
        let _ = ask.deferral.Complete();
    }
}

/// The page has gone, and its questions with it.
pub fn drop_asks(shared: &Shared, tab: TabId) {
    let gone: Vec<u64> = WAITING.with_borrow(|w| w.iter().filter(|(_, a)| a.tab == tab).map(|(id, _)| *id).collect());
    for id in gone {
        answer(id, PermissionAnswer::Dismiss);
        shared.send(EngineEvent::PermissionGone { id });
    }
}
