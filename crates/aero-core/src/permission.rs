//! What pages may ask for, and when an earlier answer still counts.

use url::Url;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Permission {
    Camera,
    Microphone,
    Location,
    Notifications,
    /// More files after the first, without a click for each.
    Downloads,
}

impl Permission {
    pub const ALL: [Permission; 5] = [
        Permission::Camera,
        Permission::Microphone,
        Permission::Location,
        Permission::Notifications,
        Permission::Downloads,
    ];

    /// Name in the settings database.
    pub fn key(self) -> &'static str {
        match self {
            Permission::Camera => "camera",
            Permission::Microphone => "microphone",
            Permission::Location => "location",
            Permission::Notifications => "notifications",
            Permission::Downloads => "downloads",
        }
    }

    pub fn from_key(key: &str) -> Option<Permission> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }
}

/// `https://site.example`, without path; `None` for pages without an origin.
pub fn origin_of(url: &str) -> Option<String> {
    let o = Url::parse(url).ok()?.origin();
    o.is_tuple().then(|| o.ascii_serialization())
}

/// Whether a request comes from the page the user sees. Only then is an answer
/// kept or reused: a frame inside another site must be allowed each time.
pub fn is_own_request(origin: &str, page_url: &str) -> bool {
    origin_of(origin).is_some_and(|o| origin_of(page_url) == Some(o))
}

/// The answer that follows from saved ones: one refusal refuses all, and only
/// if everything was allowed before is it allowed again.
pub fn settled(kinds: &[Permission], saved: impl Fn(Permission) -> Option<bool>) -> Option<bool> {
    let answers: Vec<_> = kinds.iter().map(|k| saved(*k)).collect();
    if answers.contains(&Some(false)) {
        Some(false)
    } else {
        (!answers.is_empty() && answers.iter().all(Option::is_some)).then_some(true)
    }
}
