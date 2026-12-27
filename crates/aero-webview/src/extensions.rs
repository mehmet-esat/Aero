//! Chrome extensions in WebView2, and the windows they open.
//!
//! WebView2 keeps what it was given in its own profile and loads it at its next start.
//! It cannot say which version it has, so that is written down beside the profile.

use crate::view::{self, flag, text};
use crate::{Shared, cdp};
use aero_core::engine::{EngineEvent, WantedExtension};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_CREATE, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes,
    SetWindowLongPtrW, WINEVENT_OUTOFCONTEXT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::{HSTRING, Interface, Result};

/// For so long an extension may open its first pages.
const WELCOME: Duration = Duration::from_secs(8);

type Then = Box<dyn FnOnce()>;

thread_local! {
    /// The processes that run now have what the shell wants.
    static SET: Cell<bool> = const { Cell::new(false) };
    static HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    /// The last window WebView2 made for itself.
    static NEWEST: Cell<Option<(isize, Instant)>> = const { Cell::new(None) };
    /// Extensions the user has long had were just given to WebView2. They take that for
    /// the first time and want to welcome the user, which is not needed again.
    static QUIET: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Every page reports the same window.
    static TAKEN: RefCell<HashSet<String>> = RefCell::default();
}

/// Its processes have ended.
pub fn forget() {
    SET.set(false);
    TAKEN.take();
    if let Some(h) = HOOK.take() {
        // SAFETY: our own hook, on the thread that set it.
        let _ = unsafe { UnhookWinEvent(h) };
    }
}

/// Before the first page goes anywhere: extensions work in it from its start.
pub fn before(shared: &Arc<Shared>, page: &ICoreWebView2, then: Then) {
    let want = shared.extensions.lock().unwrap_or_else(|e| e.into_inner()).clone();
    match want.filter(|_| !SET.replace(true)) {
        Some(want) => set(shared, page, want, false, then),
        None => then(),
    }
}

/// The shell wants others now.
pub fn change(shared: &Arc<Shared>, want: Vec<WantedExtension>) {
    match view::any_page().filter(|_| SET.get()) {
        Some(page) => set(shared, &page, want, true, Box::new(|| {})),
        // They come with the next page.
        None => report(shared, &want, &[]),
    }
}

fn report(shared: &Shared, want: &[WantedExtension], failed: &[(String, String)]) {
    let works = want.iter().filter(|w| !failed.iter().any(|(id, _)| *id == w.id));
    let working = Some(works.map(|w| (w.id.clone(), w.version.clone())).collect());
    let error = (!failed.is_empty()).then(|| failed.iter().map(|(_, e)| e.as_str()).collect::<Vec<_>>().join("; "));
    shared.send(EngineEvent::ExtensionsSet { working, error });
}

/// Where each extension was loaded from.
type Loaded = BTreeMap<String, PathBuf>;

fn list_file(shared: &Shared) -> PathBuf {
    shared.options.folder.join("aero-extensions.json")
}

fn read_list(file: &Path) -> Loaded {
    std::fs::read(file).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
}

/// What to do with one extension.
#[derive(Debug, PartialEq)]
enum Step {
    Load(PathBuf),
    Switch(bool),
    Remove,
}

/// `has` says which extensions WebView2 knows, and whether they are on. Those Aero never
/// gave it are its own and stay.
fn plan(want: &[WantedExtension], loaded: &Loaded, has: &BTreeMap<String, bool>, exists: impl Fn(&Path) -> bool) -> Vec<(String, Step)> {
    let mut steps = Vec::new();
    for w in want {
        let same = !w.fresh && loaded.get(&w.id) == Some(&w.folder);
        match has.get(&w.id) {
            Some(true) if same => {}
            Some(false) if same => steps.push((w.id.clone(), Step::Switch(true))),
            _ => steps.push((w.id.clone(), Step::Load(w.folder.clone()))),
        }
    }
    for (id, folder) in loaded {
        let Some(on) = has.get(id).filter(|_| !want.iter().any(|w| w.id == *id)) else { continue };
        // The shell deletes the files of those the user removed; one only switched off
        // keeps its settings.
        if !folder.parent().is_some_and(&exists) {
            steps.push((id.clone(), Step::Remove));
        } else if *on {
            steps.push((id.clone(), Step::Switch(false)));
        }
    }
    steps
}

/// One round of changes. Dropped with its last step, and then it reports.
struct Round {
    shared: Arc<Shared>,
    want: Vec<WantedExtension>,
    loaded: RefCell<Loaded>,
    failed: RefCell<Vec<(String, String)>>,
    asked: bool,
    then: Cell<Option<Then>>,
}

impl Round {
    fn ended(&self, id: &str, step: &Step, result: Result<()>) {
        let mut loaded = self.loaded.borrow_mut();
        match (step, result) {
            (Step::Load(folder), Ok(())) => _ = loaded.insert(id.into(), folder.clone()),
            (Step::Remove, Ok(())) => _ = loaded.remove(id),
            (_, Ok(())) => {}
            (_, Err(e)) => {
                loaded.remove(id);
                self.failed.borrow_mut().push((id.into(), format!("{id}: {}", e.message())));
            }
        }
    }
}

impl Drop for Round {
    fn drop(&mut self) {
        let failed = self.failed.take();
        if let Err(e) = std::fs::write(list_file(&self.shared), json!(self.loaded.take()).to_string()) {
            eprintln!("webview: extensions: {e}");
        }
        if self.asked || !failed.is_empty() {
            report(&self.shared, &self.want, &failed);
        }
        if let Some(then) = self.then.take() {
            then();
        }
    }
}

fn set(shared: &Arc<Shared>, page: &ICoreWebView2, want: Vec<WantedExtension>, asked: bool, then: Then) {
    let round = Rc::new(Round {
        shared: shared.clone(),
        loaded: RefCell::new(read_list(&list_file(shared))),
        want,
        failed: RefCell::default(),
        asked,
        then: Cell::new(Some(then)),
    });
    if let Err(e) = ask(page, &round) {
        eprintln!("webview: extensions: {e}");
        let all = round.want.iter().map(|w| (w.id.clone(), e.message()));
        round.failed.borrow_mut().extend(all.take(1));
    }
}

fn ask(page: &ICoreWebView2, round: &Rc<Round>) -> Result<()> {
    // SAFETY: valid pointers; the handlers run on this thread.
    unsafe {
        let profile: ICoreWebView2Profile7 = page.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        let (round, of) = (round.clone(), profile.clone());
        profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
            result?;
            let mut known = BTreeMap::new();
            if let Some(list) = list {
                let mut count = 0;
                list.Count(&mut count)?;
                for i in 0..count {
                    let e = list.GetValueAtIndex(i)?;
                    known.insert(text(|p| e.Id(p)), e);
                }
            }
            let has = known.iter().map(|(id, e)| (id.clone(), flag(|b| e.IsEnabled(b)))).collect();
            let steps = plan(&round.want, &round.loaded.borrow(), &has, Path::exists);
            if !round.asked && steps.iter().any(|(_, s)| matches!(s, Step::Load(_))) {
                QUIET.set(Some(Instant::now() + WELCOME));
            }
            for (id, step) in steps {
                let (r, was) = (round.clone(), known.get(&id));
                let started = match &step {
                    Step::Load(folder) => {
                        let folder = HSTRING::from(folder.as_os_str());
                        let done = Box::new(move |result, _| { r.ended(&id, &step, result); Ok(()) });
                        of.AddBrowserExtension(&folder, &ProfileAddBrowserExtensionCompletedHandler::create(done))
                    }
                    Step::Switch(on) => {
                        let on = *on;
                        let done = Box::new(move |result| { r.ended(&id, &step, result); Ok(()) });
                        was.map_or(Ok(()), |e| e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(done)))
                    }
                    Step::Remove => {
                        let done = Box::new(move |result| { r.ended(&id, &step, result); Ok(()) });
                        was.map_or(Ok(()), |e| e.Remove(&BrowserExtensionRemoveCompletedHandler::create(done)))
                    }
                };
                if let Err(e) = started {
                    eprintln!("webview: extensions: {e}");
                }
            }
            Ok(())
        })))
    }
}

/// WebView2 gives an extension that opens a tab a whole browser window. Its address
/// is known a moment before it shows: Aero opens that as a tab, and the window goes.
pub fn watch_windows(shared: &Arc<Shared>, page: &ICoreWebView2) -> Result<()> {
    if HOOK.get().is_none() {
        let process = shared.process.load(Ordering::SeqCst);
        // SAFETY: the function lives as long as the program; `forget` takes it away.
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, None, Some(made), process, 0, WINEVENT_OUTOFCONTEXT) };
        HOOK.set(Some(hook).filter(|h| !h.is_invalid()));
    }
    let (s, p) = (shared.clone(), page.clone());
    cdp::on(page, "Target.targetCreated", move |said| {
        let info = &said["targetInfo"];
        let Some(url) = stray(info) else { return };
        let id = info["targetId"].as_str().unwrap_or_default().to_string();
        if !TAKEN.with_borrow_mut(|t| t.insert(id.clone())) {
            return;
        }
        if let Some((window, at)) = NEWEST.take()
            && at.elapsed() < Duration::from_millis(500)
        {
            conceal(HWND(window as _));
        }
        cdp::call(&p, "Target.closeTarget", &json!({ "targetId": id }), |_| {});
        if QUIET.get().is_none_or(|until| Instant::now() > until) {
            s.send(EngineEvent::ExtensionTab { url });
        }
    })?;
    cdp::call(page, "Target.setDiscoverTargets", &json!({ "discover": true }), |_| {});
    Ok(())
}

/// The address, if this is a window nobody of ours asked for. Pages of Aero begin as
/// `about:blank`, small windows of a page have an opener, and pages loaded ahead of time
/// a subtype.
fn stray(info: &Value) -> Option<String> {
    let ours = info["attached"] == true || info.get("openerId").is_some() || info.get("subtype").is_some();
    let url = info["url"].as_str().filter(|_| info["type"] == "page" && !ours)?;
    if ["https://", "http://", "chrome-extension://"].iter().any(|s| url.starts_with(s)) {
        return Some(url.into());
    }
    ["chrome://newtab", "edge://newtab"].iter().any(|s| url.starts_with(s)).then(|| "about:blank".into())
}

unsafe extern "system" fn made(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    let mut class = [0u16; 32];
    // SAFETY: a stale window only makes the calls fail.
    let (top, n) = unsafe { (GetAncestor(window, GA_ROOT) == window, GetClassNameW(window, &mut class)) };
    if object == 0 && top && String::from_utf16_lossy(&class[..n.max(0) as usize]) == "Chrome_WidgetWin_1" {
        NEWEST.set(Some((window.0 as isize, Instant::now())));
    }
}

/// Makes a window of the other process invisible, and unable to take the keyboard.
fn conceal(window: HWND) {
    // SAFETY: a stale window only makes the calls fail.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize;
        SetWindowLongPtrW(window, GWL_EXSTYLE, style);
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(id: &str, folder: &str) -> WantedExtension {
        WantedExtension { id: id.into(), version: "1".into(), folder: folder.into(), fresh: false }
    }

    #[test]
    fn only_what_differs_is_changed() {
        let loaded = Loaded::from([("a".into(), "x/a/1".into()), ("b".into(), "x/b/1".into()), ("c".into(), "x/c/1".into()), ("d".into(), "x/d/1".into())]);
        let has = ["a", "b", "c", "d", "own"].map(|i| (i.to_string(), i != "b")).into();
        let want = [wanted("a", "x/a/1"), wanted("b", "x/b/1"), wanted("new", "x/new/1")];
        let steps = plan(&want, &loaded, &has, |p| p.ends_with("c"));
        assert_eq!(steps, [
            ("b".into(), Step::Switch(true)),
            ("new".into(), Step::Load("x/new/1".into())),
            ("c".into(), Step::Switch(false)),
            ("d".into(), Step::Remove),
        ]);
        let mut fresh = wanted("a", "x/a/1");
        fresh.fresh = true;
        assert_eq!(plan(&[fresh], &loaded, &has, |_| true)[0].1, Step::Load("x/a/1".into()));
        assert_eq!(plan(&[wanted("a", "x/a/2")], &loaded, &has, |_| true)[0].1, Step::Load("x/a/2".into()));
    }

    #[test]
    fn only_windows_of_extensions_are_taken() {
        let info = |more: Value| {
            let mut all = json!({ "type": "page", "attached": false, "url": "https://example.com/" });
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            stray(&all)
        };
        assert_eq!(info(json!({})).as_deref(), Some("https://example.com/"));
        assert_eq!(info(json!({ "url": "edge://newtab/" })).as_deref(), Some("about:blank"));
        for other in [
            json!({ "url": "about:blank" }),
            json!({ "url": "devtools://devtools/x.html" }),
            json!({ "openerId": "1" }),
            json!({ "subtype": "prerender" }),
            json!({ "type": "service_worker" }),
            json!({ "attached": true }),
        ] {
            assert_eq!(info(other), None);
        }
    }
}
