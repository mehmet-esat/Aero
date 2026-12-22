//! Sites whose ads no filter list of plain addresses can catch, because they
//! come from the same servers as the content.

use url::Url;

pub struct Site {
    pub script: &'static str,
    /// Selectors to hide, one per line.
    pub hide: &'static str,
}

const YOUTUBE: Site = Site { script: include_str!("sites/youtube.js"), hide: include_str!("sites/youtube.css") };

pub fn site(url: &str) -> Option<&'static Site> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?;
    let is = |d: &str| host == d || host.strip_suffix(d).is_some_and(|h| h.ends_with('.'));
    // Studio and the account pages show the user's own ad settings.
    let own = host == "studio.youtube.com" || host == "accounts.youtube.com";
    (!own && ["youtube.com", "youtube-nocookie.com", "youtubekids.com"].into_iter().any(is)).then_some(&YOUTUBE)
}
