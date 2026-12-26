//! Downloads go to Aero's folder and show up in its list.

use crate::{FIRST_DOWNLOAD, Shared, view};
use aero_core::download::{safe_file_name, unique_download_name};
use aero_core::engine::{Download, DownloadState, EngineEvent};
use aero_core::ids::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler};
use windows::core::{HSTRING, Result};

struct Running {
    path: PathBuf,
    file: ICoreWebView2DownloadOperation,
    canceled: bool,
}

thread_local! {
    static RUNNING: RefCell<HashMap<u32, Running>> = RefCell::default();
    static NEXT: Cell<u32> = const { Cell::new(FIRST_DOWNLOAD) };
}

pub fn starting(shared: &Arc<Shared>, tab: TabId, args: &ICoreWebView2DownloadStartingEventArgs) -> Result<()> {
    // SAFETY: valid pointers throughout.
    unsafe {
        let file = args.DownloadOperation()?;
        // Its own bubble stays away.
        args.SetHandled(true)?;
        let url = view::text(|p| file.Uri(p));
        if shared.filter().and_then(|f| f.danger(&url)).is_some() {
            args.SetCancel(true)?;
            shared.send(EngineEvent::DownloadRefused { tab, url });
            return Ok(());
        }
        let suggested = view::text(|p| args.ResultFilePath(p));
        let dir = shared.downloads.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("downloads: {}: {e}", dir.display());
        }
        let name = unique_download_name(&safe_file_name(&suggested), |n| {
            let p = dir.join(n);
            p.exists() || RUNNING.with_borrow(|r| r.values().any(|r| same_path(&r.path, &p)))
        });
        let path = dir.join(name);
        args.SetResultFilePath(&HSTRING::from(path.as_os_str()))?;
        let id = NEXT.replace(NEXT.get() + 1);
        RUNNING.with_borrow_mut(|r| r.insert(id, Running { path, file: file.clone(), canceled: false }));
        if let Some(v) = view::get(tab) {
            v.downloads.set(v.downloads.get() + 1);
        }
        let (s, mut token) = (shared.clone(), 0);
        file.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |_, _| { report(&s, tab, id); Ok(()) })), &mut token)?;
        let s = shared.clone();
        file.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |_, _| { report(&s, tab, id); Ok(()) })), &mut token)?;
    }
    Ok(())
}

fn report(shared: &Arc<Shared>, tab: TabId, id: u32) {
    let known = RUNNING.with_borrow(|r| r.get(&id).map(|r| (r.path.clone(), r.file.clone(), r.canceled)));
    let Some((path, file, canceled)) = known else { return };
    let (mut state, mut received, mut total) = (COREWEBVIEW2_DOWNLOAD_STATE::default(), 0, 0);
    // SAFETY: valid pointers.
    unsafe {
        let _ = file.State(&mut state);
        let _ = file.BytesReceived(&mut received);
        let _ = file.TotalBytesToReceive(&mut total);
    }
    let state = match state {
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => DownloadState::Done,
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if canceled => DownloadState::Canceled,
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => DownloadState::Failed,
        _ => DownloadState::Running,
    };
    let total = u64::try_from(total).ok().filter(|t| *t > 0);
    shared.send(EngineEvent::Download(Download { id, path, received: received.max(0) as u64, total, state }));
    if state != DownloadState::Running {
        RUNNING.with_borrow_mut(|r| r.remove(&id));
        if let Some(v) = view::get(tab) {
            v.downloads.set(v.downloads.get().saturating_sub(1));
        }
        view::download_ended(shared, tab);
    }
}

pub fn cancel(id: u32) {
    let file = RUNNING.with_borrow_mut(|r| {
        let r = r.get_mut(&id)?;
        r.canceled = true;
        Some(r.file.clone())
    });
    if let Some(f) = file {
        // SAFETY: a plain call; the end comes as a report.
        let _ = unsafe { f.Cancel() };
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}
