//! Which pages the second engine shows. Aero's own Chromium has no H.264, AAC or
//! copy protection; the WebView2 that comes with Windows does. Either only the sites
//! that need it go there, or everything but the sites the user keeps in the first.

use crate::filter::{host_and_parents, site_of};
use url::Url;

/// What a new profile starts with.
pub const DEFAULT: [&str; 3] = ["instagram.com", "netflix.com", "spotify.com"];

/// Sites that live on video and offer it only in formats or with copy protection that
/// Aero's own Chromium lacks. They open in the second engine from the first visit.
pub const KNOWN: [&str; 29] = [
    "atv.com.tr",
    "cnnturk.com",
    "crunchyroll.com",
    "dailymotion.com",
    "disneyplus.com",
    "exxen.com",
    "gain.tv",
    "halktv.com.tr",
    "hbomax.com",
    "hulu.com",
    "kanald.com.tr",
    "kick.com",
    "max.com",
    "mubi.com",
    "nowtv.com.tr",
    "paramountplus.com",
    "peacocktv.com",
    "primevideo.com",
    "puhutv.com",
    "showtv.com.tr",
    "startv.com.tr",
    "tabii.com",
    "tidal.com",
    "tiktok.com",
    "todtv.com.tr",
    "tv8.com.tr",
    "twitch.tv",
    "udemy.com",
    "vimeo.com",
];

/// The sites shown by the second engine, each with all below it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompatSites(Vec<String>, /** The list is of what stays out. */ bool);

impl Default for CompatSites {
    fn default() -> Self {
        Self(DEFAULT.map(String::from).to_vec(), false)
    }
}

impl CompatSites {
    /// As written by [`Self::to_text`]. An empty text is an empty list.
    pub fn from_text(text: &str) -> Self {
        let mut all = Self(Vec::new(), false);
        for site in text.split(',') {
            all.add(site);
        }
        all
    }

    /// Everything belongs to the second engine but these sites, and Chromium's own pages.
    pub fn all_but(these: &CompatSites) -> CompatSites {
        Self(these.0.clone(), true)
    }

    /// Made by [`Self::all_but`].
    pub fn is_all(&self) -> bool {
        self.1
    }

    pub fn to_text(&self) -> String {
        self.0.join(",")
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// Whether [`Self::add`] would understand it.
    pub fn takes(typed: &str) -> bool {
        typed_site(typed).is_some()
    }

    /// Takes an address or a bare host. `false` if it is neither, or already there.
    pub fn add(&mut self, typed: &str) -> bool {
        let Some(site) = typed_site(typed) else { return false };
        if self.0.contains(&site) {
            return false;
        }
        self.0.push(site);
        self.0.sort();
        true
    }

    /// Takes out whatever puts `url` on the list, the site itself or one above it.
    pub fn remove(&mut self, url: &str) {
        if let Some(host) = web_host(url) {
            self.0.retain(|s| !host_and_parents(&host).any(|h| h == s));
        }
    }

    /// Together with the known ones, but without those the user took out.
    pub fn with_known(&self, without: &CompatSites) -> CompatSites {
        let mut all = self.clone();
        for site in KNOWN {
            if !without.0.iter().any(|w| w == site) {
                all.add(site);
            }
        }
        all
    }

    pub fn has(&self, url: &str) -> bool {
        let listed = web_host(url).is_some_and(|host| host_and_parents(&host).any(|h| self.0.iter().any(|s| s == h)));
        if self.1 { !listed && !url.starts_with("chrome://") } else { listed }
    }
}

fn web_host(url: &str) -> Option<String> {
    let u = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    Some(u.host_str()?.to_string())
}

/// Steps of signing in go from site to site and back, and must stay where they
/// began: the other engine has other cookies and does not know what was typed.
pub fn is_sign_in(url: &str) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or_default();
    let first = host.split('.').next().unwrap_or_default();
    if matches!(first, "accounts" | "account" | "login" | "signin" | "auth" | "sso" | "id" | "appleid" | "idmsa") {
        return true;
    }
    let told = |k: &str| matches!(k, "redirect_uri" | "client_id" | "SAMLRequest" | "oauth_token");
    u.query_pairs().any(|(k, _)| told(&k))
        || u.path().split('/').any(|p| {
            let p = p.trim_end_matches(".php").to_ascii_lowercase();
            p.starts_with("oauth") || matches!(p.as_str(), "authorize" | "login" | "signin" | "checkpoint" | "saml")
        })
}

/// Whether a page's own way from `from` to `to` changes the engine. `second` says
/// which one shows `from` now. A sent form never does: its data would be lost.
pub fn changes_engine(sites: &CompatSites, second: bool, from: &str, to: &str, sends_form: bool) -> bool {
    if sends_form || web_host(to).is_none() || is_sign_in(to) {
        return false;
    }
    // In the middle of signing in the second engine shows other sites, too, and
    // what follows belongs to it.
    let settled = if second { sites.has(from) } else { true };
    settled && sites.has(to) != second
}

/// Whether a stream's list says that this engine cannot play it: it names its formats,
/// and there is none for the picture, or none for the sound, that Aero's own Chromium
/// has. Without names, the parts tell: MPEG-TS holds none of the formats it has, except
/// MP3. Anything else says nothing.
pub fn only_missing_formats(list: &str) -> bool {
    let (mut picture, mut sound) = ((false, false), (false, false));
    let lower = list.to_ascii_lowercase();
    for part in lower.split("codecs=").skip(1) {
        let Some(quote @ ('"' | '\'')) = part.chars().next() else { continue };
        for codec in part[1..].split(quote).next().unwrap_or_default().split(',') {
            let codec = codec.trim();
            match codec.split('.').next().unwrap_or_default() {
                "avc1" | "avc3" | "hvc1" | "hev1" | "dvh1" | "dvhe" => picture.0 = true,
                "vp8" | "vp9" | "vp08" | "vp09" | "av01" => picture.1 = true,
                // MP3 goes by the same name.
                "mp4a" if !matches!(codec, "mp4a.69" | "mp4a.6b" | "mp4a.40.34") => sound.0 = true,
                "ac-3" | "ec-3" | "ac-4" => sound.0 = true,
                "opus" | "vorbis" | "flac" | "mp3" | "mp4a" => sound.1 = true,
                _ => {}
            }
        }
    }
    let missing = |(lacks, has): (bool, bool)| lacks && !has;
    missing(picture) || missing(sound) || picture == (false, false) && sound == (false, false) && in_mpeg_ts(&lower)
}

/// For a list of parts, not one of lists.
fn in_mpeg_ts(list: &str) -> bool {
    if !list.starts_with("#extm3u") || !list.contains("#extinf") || list.contains("#ext-x-map") {
        return false;
    }
    let mut parts = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
    parts.peek().is_some() && parts.all(|p| p.split(['?', '#']).next().is_some_and(|p| p.ends_with(".ts")))
}

fn typed_site(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let url = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
    site_of(&url).filter(|s| (s.contains('.') || s == "localhost") && !s.contains(','))
}
