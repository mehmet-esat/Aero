//! Page translation. Either the shell opens the page through Google's website
//! translator, or the engine swaps the page's own texts with a [`Translator`].

use url::Url;

/// Called on a thread of its own; may take seconds.
pub trait Translator: Send + Sync {
    /// Takes and returns a JSON list of texts, same length and order. Texts can
    /// hold `<x0>…</x0>` marks, which must survive. `Err` is shown to the user.
    fn translate(&self, texts: &str) -> Result<String, String>;
}

const PROXY: &str = ".translate.goog";

/// Address of `url` translated to `target` ("tr") by Google.
pub fn google_page(url: &str, target: &str) -> Option<String> {
    let original = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let query = [("sl", "auto"), ("tl", target), ("hl", target), ("u", original.as_str())];
    Url::parse_with_params("https://translate.google.com/translate", query).ok().map(Into::into)
}

/// The page behind an address of Google's website translator.
pub fn google_original(url: &str) -> Option<String> {
    let mut u = Url::parse(url).ok()?;
    let host = u.host_str()?.to_string();
    if host == "translate.google.com" && u.path() == "/translate" {
        return u.query_pairs().find(|(k, _)| k == "u").map(|(_, v)| v.into_owned());
    }
    // "www-rust--lang-org" stands for "www.rust-lang.org".
    let name = host.strip_suffix(PROXY)?.replace("--", "\0").replace('-', ".").replace('\0', "-");
    let kept: Vec<(String, String)> =
        u.query_pairs().filter(|(k, _)| !k.starts_with("_x_tr_")).map(|(k, v)| (k.into(), v.into())).collect();
    let http = u.query_pairs().any(|(k, v)| k == "_x_tr_sch" && v == "http");
    u.set_host(Some(&name)).ok()?;
    if http {
        u.set_scheme("http").ok()?;
    }
    u.set_query(None);
    if !kept.is_empty() {
        u.query_pairs_mut().extend_pairs(kept);
    }
    Some(u.into())
}
