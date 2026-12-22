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
    /// CSS that hides ad elements on `page_url`; empty for none.
    fn cosmetic_css(&self, page_url: &str) -> String;
}
