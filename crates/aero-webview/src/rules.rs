//! Gives pages and frames their content-blocking rules before their own code runs.
//!
//! WebView2 runs scripts early only if it got them ahead of time, the same for every
//! page. So each site's rules are handed over when it is first on its way somewhere, in a
//! script that does nothing elsewhere.

use crate::Shared;
use crate::view::{self, View};
use serde_json::json;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use url::Url;
use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
use windows::core::HSTRING;

const HIDE: &str = include_str!("../../aero-engine/src/rules.js");
/// Asks the engine about classes and ids; the answer comes as a message.
const FIND: &str = include_str!("find.js");
/// Sites a view keeps the rules of.
const MOST: usize = 24;

/// One site's script, and its number in WebView2 once that is known.
pub struct Given {
    site: String,
    script: String,
    id: Rc<RefCell<String>>,
}

pub type AllGiven = RefCell<VecDeque<Given>>;

/// Goes on once WebView2 has the script; one it gets while a quick page is already on
/// its way comes too late for that page.
type Then = Box<dyn FnOnce()>;

/// The page or a frame of it is on its way to `url`.
pub fn prepare(shared: &Shared, v: &View, url: &str, frame: bool, then: Then) {
    let (Some(filter), Some(host)) = (shared.filter(), host(url)) else { return then() };
    let page = if frame { v.from.borrow().clone() } else { url.to_string() };
    let r = filter.page_rules(url, &page);
    let script = if r.css.is_empty() && r.script.is_empty() && !r.generic {
        String::new()
    } else {
        // Messages of a frame do not come here, so a frame only gets what is known ahead.
        let hide = if r.css.is_empty() && (!r.generic || frame) {
            String::new()
        } else {
            format!("({HIDE})({},{},'',{FIND});", json!(r.css), r.generic && !frame)
        };
        format!("if((self===top)==={}&&location.hostname==={}){{{}\n;{hide}}}", !frame, json!(host), r.script)
    };
    give(v, format!("{} {host}", if frame { "frame" } else { "page" }), script, then);
}

fn host(url: &str) -> Option<String> {
    let u = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    Some(u.host_str()?.to_string())
}

fn give(v: &View, site: String, script: String, then: Then) {
    let Some(page) = v.page() else { return then() };
    let mut given = v.rules.borrow_mut();
    if given.iter().any(|g| g.site == site && g.script == script) {
        drop(given);
        return then();
    }
    let take = |g: Given| {
        let id = g.id.borrow();
        if !id.is_empty() {
            // SAFETY: the text outlives the call.
            let _ = unsafe { page.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id.as_str())) };
        }
    };
    if let Some(old) = given.iter().position(|g| g.site == site).and_then(|i| given.remove(i)) {
        take(old);
    }
    if script.is_empty() {
        drop(given);
        return then();
    }
    if given.len() >= MOST
        && let Some(oldest) = given.pop_front()
    {
        take(oldest);
    }
    let id = Rc::new(RefCell::new(String::new()));
    let (tab, of, p) = (v.tab, id.clone(), page.clone());
    let then = Rc::new(RefCell::new(Some(then)));
    let after = then.clone();
    let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, number| {
        if let Some(then) = after.take() {
            then();
        }
        result?;
        let wanted = view::get(tab).is_some_and(|v| v.rules.borrow().iter().any(|g| Rc::ptr_eq(&g.id, &of)));
        if wanted {
            *of.borrow_mut() = number;
            return Ok(());
        }
        // Replaced before it had a number.
        // SAFETY: the text outlives the call.
        unsafe { p.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(number)) }
    }));
    // SAFETY: the text outlives the call; the handler runs on this thread.
    match unsafe { page.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script.as_str()), &done) } {
        Ok(()) => given.push_back(Given { site, script, id }),
        Err(e) => {
            eprintln!("webview: rules: {e}");
            drop(given);
            if let Some(then) = then.take() {
                then();
            }
        }
    }
}

/// `find.js` asks: a number, classes and ids, a line each.
pub fn asked(shared: &Shared, v: &View, question: &str) {
    let mut lines = question.splitn(3, '\n');
    let (Some(number), Some(classes), Some(ids)) = (lines.next(), lines.next(), lines.next()) else { return };
    let (Some(filter), Some(page)) = (shared.filter(), v.page()) else { return };
    let url = v.source();
    let (classes, ids): (Vec<_>, Vec<_>) = (classes.split_whitespace().collect(), ids.split_whitespace().collect());
    let answer = format!("aero.hide {number}\n{}", filter.hide(&url, &url, &classes, &ids).join("\n"));
    // SAFETY: the text outlives the call.
    let _ = unsafe { page.PostWebMessageAsString(&HSTRING::from(answer)) };
}
