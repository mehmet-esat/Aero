//! The content blocker as the engine sees it: Aero's lists minus the sites the
//! user switched blocking off for.

use aero_adblock::{Blocker, Guard};
use aero_core::filter::{Danger, PageRules, RequestFilter, ResourceKind, site_of};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

#[derive(Default)]
pub struct AdFilter {
    /// Blocking is switched off everywhere.
    paused: AtomicBool,
    /// `None` until the lists are loaded (or downloaded, on the first start).
    blocker: RwLock<Option<Blocker>>,
    off: RwLock<HashSet<String>>,
    /// Warns of dangerous pages, whether ads are blocked or not.
    pub guard: Guard,
}

impl AdFilter {
    /// Loads the lists in the background; until then nothing is blocked.
    pub fn start(dir: PathBuf, guard: Guard, off: HashSet<String>) -> Arc<AdFilter> {
        let me = Arc::new(AdFilter { off: RwLock::new(off), guard, ..Default::default() });
        let filter = me.clone();
        aero_adblock::start(dir, move |b| {
            if let Ok(mut cur) = filter.blocker.write() {
                *cur = Some(b);
            }
        });
        me
    }

    pub fn is_on(&self, site: &str) -> bool {
        self.off.read().is_ok_and(|o| !o.contains(site))
    }

    pub fn set_on(&self, site: &str, on: bool) {
        if let Ok(mut off) = self.off.write() {
            if on {
                off.remove(site);
            } else {
                off.insert(site.to_string());
            }
        }
    }

    /// All of them at once, as they came from another computer.
    pub fn set_off(&self, sites: HashSet<String>) {
        if let Ok(mut off) = self.off.write() {
            *off = sites;
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.paused.store(!on, Ordering::Relaxed);
    }

    /// Sites where the user switched blocking off, in order.
    pub fn off_sites(&self) -> Vec<String> {
        let mut sites: Vec<_> = self.off.read().map(|o| o.iter().cloned().collect()).unwrap_or_default();
        sites.sort();
        sites
    }

    fn page_is_on(&self, page_url: &str) -> bool {
        !self.paused.load(Ordering::Relaxed) && site_of(page_url).is_none_or(|s| self.is_on(&s))
    }
}

impl RequestFilter for AdFilter {
    fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        self.blocker.read().is_ok_and(|b| {
            b.as_ref().is_some_and(|b| b.should_block(url, page_url, kind)) && self.page_is_on(page_url)
        })
    }

    fn danger(&self, url: &str) -> Option<Danger> {
        self.guard.check(url)
    }

    fn page_rules(&self, url: &str, page_url: &str) -> PageRules {
        if !self.page_is_on(page_url) {
            return PageRules::default();
        }
        self.blocker.read().ok().and_then(|b| Some(b.as_ref()?.page_rules(url, page_url))).unwrap_or_default()
    }

    fn hide(&self, url: &str, page_url: &str, classes: &[&str], ids: &[&str]) -> Vec<String> {
        if !self.page_is_on(page_url) {
            return Vec::new();
        }
        self.blocker.read().ok().and_then(|b| Some(b.as_ref()?.hide(url, page_url, classes, ids))).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switched_off_site_is_left_alone() {
        let f = AdFilter::default();
        *f.blocker.write().unwrap() = Some(Blocker::from_lists(["||ads.test^\nnews.test##.ad"]));
        let blocked = || f.should_block("https://ads.test/a.js", "https://www.news.test/x", ResourceKind::Script);
        assert!(blocked());
        f.set_on("news.test", false);
        assert!(!blocked());
        let news = "https://news.test/";
        assert_eq!(f.page_rules(news, news), PageRules::default());
        // A frame counts as part of the page around it.
        assert_eq!(f.page_rules("https://www.youtube.com/embed/x", news), PageRules::default());
        assert!(f.should_block("https://ads.test/a.js", "https://other.test/", ResourceKind::Script));
        f.set_on("news.test", true);
        assert!(blocked());
        f.set_enabled(false);
        assert!(!blocked() && f.off_sites().is_empty());
    }
}
