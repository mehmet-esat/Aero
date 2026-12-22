//! Turns what the user typed in the address bar into a URL or a search.

use url::{Host, Url, form_urlencoded};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Resolved {
    /// Navigate to this URL.
    Url(String),
    /// Run this search URL (already built from the template).
    Search(String),
}

/// Schemes that are navigated as typed.
const KEPT_SCHEMES: [&str; 6] = ["http:", "https:", "file:", "about:", "aero:", "data:"];

/// Resolves address-bar input. `search_template` contains `{q}` where the
/// form-encoded query goes. Returns `None` for blank input.
pub fn resolve(input: &str, search_template: &str) -> Option<Resolved> {
    let text = input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return None;
    }

    let has_space = text.contains(char::is_whitespace);
    let lower = text.to_ascii_lowercase();

    if !has_space
        && KEPT_SCHEMES.iter().any(|s| lower.starts_with(s))
        && let Ok(u) = Url::parse(&text)
    {
        return Some(Resolved::Url(u.to_string()));
    }

    if is_drive_path(&text)
        && let Ok(u) = Url::from_file_path(&text)
    {
        return Some(Resolved::Url(u.to_string()));
    }

    if !has_space && let Some(u) = as_web_address(&text) {
        return Some(Resolved::Url(u));
    }

    Some(Resolved::Search(search_url(&text, search_template)))
}

/// The address that searches for `text`, whatever it looks like.
pub fn search_url(text: &str, search_template: &str) -> String {
    let q: String = form_urlencoded::byte_serialize(text.trim().as_bytes()).collect();
    search_template.replace("{q}", &q)
}

fn is_drive_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// `example.com`, `localhost:5173`, `192.168.1.1` → a URL; anything else → `None`.
fn as_web_address(s: &str) -> Option<String> {
    let mut u = Url::parse(&format!("http://{s}")).ok()?;
    let secure = match u.host()? {
        Host::Ipv4(_) | Host::Ipv6(_) => false,
        Host::Domain(d) if d.eq_ignore_ascii_case("localhost") => false,
        Host::Domain(d) => {
            if !d.contains('.') || !psl::suffix(d.as_bytes()).is_some_and(|x| x.is_known()) {
                return None;
            }
            true
        }
    };
    if secure {
        u.set_scheme("https").ok()?;
    }
    Some(u.to_string())
}
