//! Ad and tracker blocking with Brave's `adblock` engine and the EasyList lists.

mod lists;

pub use lists::{Fetched, LISTS, refresh, start};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use aero_core::filter::{RequestFilter, ResourceKind};

pub struct Blocker {
    engine: Engine,
}

impl Blocker {
    pub fn from_lists(lists: impl IntoIterator<Item: Into<String>>) -> Blocker {
        let mut set = FilterSet::new(false);
        for l in lists {
            set.add_filter_list(l.into(), ParseOptions::default());
        }
        Blocker { engine: Engine::new_with_filter_set(set) }
    }

    /// The compiled form, which loads far faster than parsing the lists.
    pub fn serialize(&self) -> Vec<u8> {
        self.engine.serialize()
    }

    /// `None` if the data is damaged or from another engine version.
    pub fn deserialize(bytes: &[u8]) -> Option<Blocker> {
        let mut engine = Engine::default();
        engine.deserialize(bytes).ok()?;
        Some(Blocker { engine })
    }
}

impl RequestFilter for Blocker {
    fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        // data:, blob: and the like never reach an ad server.
        if !url.starts_with("http") && !url.starts_with("ws") {
            return false;
        }
        let kind = match kind {
            ResourceKind::Document => "sub_frame",
            ResourceKind::Script => "script",
            ResourceKind::Image => "image",
            ResourceKind::Stylesheet => "stylesheet",
            ResourceKind::Xhr => "xmlhttprequest",
            ResourceKind::Media => "media",
            ResourceKind::Font => "font",
            ResourceKind::Other => "other",
        };
        Request::new(url, page_url, kind, "GET").is_ok_and(|r| self.engine.check_network_request(&r).should_block())
    }

    fn cosmetic_css(&self, page_url: &str) -> String {
        if !page_url.starts_with("http") {
            return String::new();
        }
        // One rule per selector: a browser drops a whole rule if it does not
        // know a single selector in it.
        self.engine
            .url_cosmetic_resources(page_url)
            .hide_selectors
            .iter()
            .map(|s| format!("{s}{{display:none!important}}"))
            .collect()
    }
}
