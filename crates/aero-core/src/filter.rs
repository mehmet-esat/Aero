//! The hook a content blocker implements; the engine calls it per request.

use url::Url;

/// The site a page belongs to, for per-site choices: its host without `www.`.
/// `None` for anything but web pages.
pub fn site_of(url: &str) -> Option<String> {
    let u = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let host = u.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_string())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResourceKind {
    Document,
    Script,
    Image,
    Stylesheet,
    Xhr,
    Media,
    Font,
    Other,
}

/// Called from engine threads, for every request of every page: keep it fast.
pub trait RequestFilter: Send + Sync {
    /// `page_url` is the page the request belongs to.
    fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool;
    /// What a page or frame at `url` gets before its own code runs. `page_url` is
    /// the page in the tab.
    fn page_rules(&self, url: &str, page_url: &str) -> PageRules;
    /// Selectors to hide among elements with these classes and ids.
    fn hide(&self, url: &str, page_url: &str, classes: &[&str], ids: &[&str]) -> Vec<String>;
}

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct PageRules {
    /// Hides ad elements.
    pub css: String,
    /// Runs in the page, ahead of its own scripts.
    pub script: String,
    /// The page may ask [`RequestFilter::hide`] about its classes and ids.
    pub generic: bool,
}
