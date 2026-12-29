//! Downloads go to Aero's folder and show up in its list.

use crate::{FIRST_DOWNLOAD, Shared, view};
use aero_core::download::{safe_file_name, unique_download_name};
use aero_core::engine::{Download, DownloadState, EngineEvent};
use aero_core::ids::TabId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler};
use windows::core::{HSTRING, Interface, Result};

/// A whole file that is still not done after this long waits for the user:
/// SmartScreen does not know it and WebView2 wants to hear whether to keep it.
const CHECKED: Duration = Duration::from_secs(4);

struct Running {
    shared: Arc<Shared>,
    tab: TabId,
    url: String,
    path: PathBuf,
    file: ICoreWebView2DownloadOperation,
    /// Its earlier tries. Letting go of one silences the try after it.
    past: Vec<ICoreWebView2DownloadOperation>,
    canceled: bool,
    /// When it was last heard of.
    heard: Instant,
    held: bool,
}

thread_local! {
    static RUNNING: RefCell<HashMap<u32, Running>> = RefCell::default();
    /// The page that is to show WebView2's list.
    static REVIEW: Cell<Option<TabId>> = const { Cell::new(None) };
    static NEXT: Cell<u32> = const { Cell::new(FIRST_DOWNLOAD) };
}

pub fn starting(shared: &Arc<Shared>, tab: TabId, args: &ICoreWebView2DownloadStartingEventArgs) -> Result<()> {
    // SAFETY: valid pointers throughout.
    unsafe {
        let file = args.DownloadOperation()?;
        let url = view::text(|p| file.Uri(p));
        if shared.filter().and_then(|f| f.danger(&url)).is_some() {
            args.SetCancel(true)?;
            shared.send(EngineEvent::DownloadRefused { tab, url });
            return Ok(());
        }
        // Its own bubble stays away. Of a program it must know, though: only there can the
        // user keep one that SmartScreen holds back, see `dialog_changed`.
        args.SetHandled(!is_program(Path::new(&view::text(|p| args.ResultFilePath(p)))))?;
        if let Some((id, path)) = again(&url, &file) {
            args.SetResultFilePath(&HSTRING::from(path.as_os_str()))?;
            return listen(id, &file);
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
        RUNNING.with_borrow_mut(|r| r.insert(id, Running {
            shared: shared.clone(),
            tab,
            url,
            path,
            file: file.clone(),
            past: Vec::new(),
            canceled: false,
            heard: Instant::now(),
            held: false,
        }));
        if let Some(v) = view::get(tab) {
            v.downloads.set(v.downloads.get() + 1);
        }
        listen(id, &file)?;
        // A small file may be here before the first word of it.
        report(id);
    }
    Ok(())
}

/// WebView2 tries a download that broke off again on its own and announces
/// each try like a new one; the operation of the last try stays as it was.
fn again(url: &str, file: &ICoreWebView2DownloadOperation) -> Option<(u32, PathBuf)> {
    RUNNING.with_borrow_mut(|all| {
        let (id, r) = all.iter_mut().find(|(_, r)| r.url == url && !r.canceled && broke_off(&r.file))?;
        r.past.push(std::mem::replace(&mut r.file, file.clone()));
        r.heard = Instant::now();
        Some((*id, r.path.clone()))
    })
}

fn broke_off(file: &ICoreWebView2DownloadOperation) -> bool {
    let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
    // SAFETY: a valid pointer.
    unsafe { file.InterruptReason(&mut why) }.is_ok() && why != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE
}

fn listen(id: u32, file: &ICoreWebView2DownloadOperation) -> Result<()> {
    let mut token = 0;
    // SAFETY: valid pointers.
    unsafe {
        file.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |f, _| { heard(id, f); Ok(()) })), &mut token)?;
        file.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |f, _| { heard(id, f); Ok(()) })), &mut token)
    }
}

fn heard(id: u32, from: Option<ICoreWebView2DownloadOperation>) {
    let current = RUNNING.with_borrow_mut(|all| {
        let r = all.get_mut(&id).filter(|r| from.is_none_or(|f| f == r.file))?;
        r.heard = Instant::now();
        // It waited for the user, whose answer an end without the file is.
        r.canceled |= std::mem::take(&mut r.held);
        Some(())
    });
    if current.is_some() {
        report(id);
    }
}

/// Finds the files that wait for the user, called now and then.
pub fn look() {
    if let Some(tab) = REVIEW.get() {
        review(tab);
    }
    let held: Vec<u32> = RUNNING.with_borrow_mut(|all| {
        let quiet = all.iter_mut().filter(|(_, r)| !r.held && r.heard.elapsed() >= CHECKED);
        quiet.filter(|(_, r)| whole(r)).map(|(id, r)| { r.held = true; *id }).collect()
    });
    held.into_iter().for_each(report);
}

fn whole(r: &Running) -> bool {
    let (mut state, mut received, mut total) = (COREWEBVIEW2_DOWNLOAD_STATE::default(), 0, 0);
    // SAFETY: valid pointers.
    unsafe {
        let _ = r.file.State(&mut state);
        let _ = r.file.BytesReceived(&mut received);
        let _ = r.file.TotalBytesToReceive(&mut total);
    }
    state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && received > 0 && received >= total && is_program(&r.path) && !broke_off(&r.file)
}

/// The kinds SmartScreen looks at.
fn is_program(path: &Path) -> bool {
    const ENDS: [&str; 24] = [
        "exe", "msi", "msix", "msixbundle", "msp", "appx", "appxbundle", "appinstaller", "bat", "cmd", "com", "scr", "pif", "ps1", "dll", "sys",
        "cpl", "jar", "js", "vbs", "wsf", "hta", "reg", "lnk",
    ];
    let end = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ENDS.contains(&end.as_str())
}

/// WebView2's own list, the only place where a held file can be kept.
pub fn review(tab: TabId) {
    REVIEW.set(Some(tab));
    let page = view::get(tab).and_then(|v| v.page()).and_then(|p| p.cast::<ICoreWebView2_9>().ok());
    // A new page may not be there yet; `look` comes back to it.
    if let Some(p) = page {
        // SAFETY: a plain call.
        if let Err(e) = unsafe { p.OpenDefaultDownloadDialog() } {
            eprintln!("downloads: {e}");
            REVIEW.set(None);
        }
    }
}

/// WebView2 opens its list on its own when a program arrives; Aero has one already.
pub fn dialog_changed(tab: TabId, page: &ICoreWebView2_9) {
    if view::flag(|b| unsafe { page.IsDefaultDownloadDialogOpen(b) }) && REVIEW.take() != Some(tab) {
        // SAFETY: a plain call.
        let _ = unsafe { page.CloseDefaultDownloadDialog() };
    }
}

fn report(id: u32) {
    let known = RUNNING.with_borrow(|r| r.get(&id).map(|r| (r.shared.clone(), r.tab, r.path.clone(), r.file.clone(), r.canceled, r.held)));
    let Some((shared, tab, path, file, canceled, held)) = known else { return };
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
        _ if held => DownloadState::Held,
        _ => DownloadState::Running,
    };
    let total = u64::try_from(total).ok().filter(|t| *t > 0);
    shared.send(EngineEvent::Download(Download { id, path, received: received.max(0) as u64, total, state }));
    if !matches!(state, DownloadState::Running | DownloadState::Held) {
        RUNNING.with_borrow_mut(|r| r.remove(&id));
        if let Some(v) = view::get(tab) {
            v.downloads.set(v.downloads.get().saturating_sub(1));
        }
        view::download_ended(&shared, tab);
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
