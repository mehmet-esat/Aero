//! Warns of pages made to steal passwords or to spread malware.
//!
//! The lists come from the internet, but no address ever goes there: each page is
//! looked up on this computer. An entry is kept as a 64-bit fingerprint, sorted in
//! a file, and searched for in that file. So 430,000 entries take no memory.

use crate::lists::{Fetch, Fetched, age, http_get, touch, write_atomic};
use aero_core::filter::{Danger, host_and_parents};
use std::collections::HashSet;
use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use url::Url;

/// How often it is seen whether a list is due.
const LOOK: Duration = Duration::from_secs(10 * 60);

enum From {
    One(&'static str),
    /// A file that names the parts, and what goes before a part's name.
    Parts(&'static str, &'static str),
}

struct List {
    file: &'static str,
    from: From,
    danger: Danger,
    max_age: Duration,
}

/// Fake pages live for hours, so their lists are looked at more often than those for ads.
const LISTS: [List; 3] = [
    List {
        file: "phishing.bin",
        from: From::One("https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt"),
        danger: Danger::Phishing,
        max_age: Duration::from_secs(12 * 60 * 60),
    },
    List {
        file: "malware.bin",
        from: From::One("https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains.txt"),
        danger: Danger::Malware,
        max_age: Duration::from_secs(12 * 60 * 60),
    },
    List {
        file: "phishing-more.bin",
        from: From::Parts(
            "https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE/phishing-domains-ACTIVE.manifest.txt",
            "https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE/",
        ),
        danger: Danger::Phishing,
        max_age: Duration::from_secs(24 * 60 * 60),
    },
];
/// A shorter one is not a list but a hotel's sign-in page.
const LEAST: usize = 1000;

/// Services on which some pages are bad and most are not. The lists name a few of them as a
/// whole; here only the address of the bad page counts.
const SHARED: &str = include_str!("shared_hosts.txt");

/// Google's harmless pages for trying out such warnings.
const TESTS: &str = "testsafebrowsing.appspot.com";

#[derive(Default)]
pub struct Guard {
    dir: PathBuf,
    off: Arc<AtomicBool>,
    /// Sites the user opened all the same. Until Aero ends.
    allowed: Mutex<HashSet<String>>,
}

impl Guard {
    pub fn new(dir: PathBuf) -> Guard {
        Guard { dir, ..Default::default() }
    }

    /// Fetches the lists in the background, and again when they get old.
    pub fn keep_fresh(&self) {
        let (dir, off) = (self.dir.clone(), self.off.clone());
        std::thread::spawn(move || {
            // Not while Aero starts.
            std::thread::sleep(Duration::from_secs(8));
            loop {
                if !off.load(Ordering::Relaxed) {
                    refresh(&dir, &http_get);
                }
                std::thread::sleep(LOOK);
            }
        });
    }

    pub fn set_enabled(&self, on: bool) {
        self.off.store(!on, Ordering::Relaxed);
    }

    /// No more warnings for the site at `url`.
    pub fn allow(&self, url: &str) {
        if let Some(host) = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)) {
            self.allowed.lock().unwrap_or_else(|e| e.into_inner()).insert(host);
        }
    }

    pub fn check(&self, url: &str) -> Option<Danger> {
        if self.off.load(Ordering::Relaxed) {
            return None;
        }
        let url = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
        let host = url.host_str()?;
        if self.allowed.lock().unwrap_or_else(|e| e.into_inner()).contains(host) {
            return None;
        }
        if host == TESTS {
            return match url.path() {
                "/s/phishing.html" => Some(Danger::Phishing),
                "/s/malware.html" | "/s/content.exe" => Some(Danger::Malware),
                _ => None,
            };
        }
        let keys: Vec<u64> = names(host, &url).iter().map(|n| fingerprint(n)).collect();
        LISTS.iter().find(|l| has_any(&self.dir.join(l.file), &keys).unwrap_or(false)).map(|l| l.danger)
    }
}

/// Everything a list may call this page: its host and the sites above it, and its
/// address with less and less at the end.
fn names(host: &str, url: &Url) -> Vec<String> {
    let mut all: Vec<String> = host_and_parents(host).filter(|h| !is_shared(h)).map(str::to_string).collect();
    let path = url.path().to_lowercase();
    let short = host.strip_prefix("www.").unwrap_or(host);
    if let Some(q) = url.query() {
        all.push(format!("{short}{path}?{}", q.to_lowercase()));
    }
    let mut rest = path.trim_end_matches('/');
    while !rest.is_empty() && all.len() < 40 {
        all.push(format!("{short}{rest}"));
        rest = rest.rsplit_once('/').map_or("", |(before, _)| before);
    }
    all
}

fn is_shared(host: &str) -> bool {
    SHARED.lines().any(|l| l == host)
}

/// One line of a list: a host, or `||host/path^$all` as ad blockers write it.
fn entry(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with(['!', '#', '[', '@']) {
        return None;
    }
    let name = line.strip_prefix("||").unwrap_or(line);
    let name = name.split_once("^$").map_or(name, |(n, _)| n).trim_end_matches('^').replace("&amp;", "&");
    // The parser writes the address the way it does for a page.
    let url = Url::parse(&format!("http://{name}")).ok()?;
    let host = url.host_str().filter(|h| h.contains('.'))?;
    if name.contains(['*', '|', ' ', '@']) {
        return None;
    }
    if url.path() == "/" && url.query().is_none() {
        return Some(host.to_string());
    }
    let host = host.strip_prefix("www.").unwrap_or(host);
    Some(match url.query() {
        Some(q) => format!("{host}{}?{}", url.path(), q).to_lowercase(),
        None => format!("{host}{}", url.path().trim_end_matches('/')).to_lowercase(),
    })
}

/// FNV-1a, stirred once more. Written to files, so it must never change.
fn fingerprint(name: &str) -> u64 {
    let h = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^ (h >> 33)
}

const ONE: u64 = size_of::<u64>() as u64;

fn has_any(file: &Path, keys: &[u64]) -> io::Result<bool> {
    let file = File::open(file)?;
    let count = file.metadata()?.len() / ONE;
    for key in keys {
        if has(&file, count, *key)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has(file: &File, count: u64, key: u64) -> io::Result<bool> {
    let mut block = [0u8; 4096];
    let (mut from, mut to) = (0, count);
    while to - from > block.len() as u64 / ONE {
        let mid = from.midpoint(to);
        let mut one = [0u8; ONE as usize];
        file.seek_read(&mut one, mid * ONE)?;
        if u64::from_le_bytes(one) <= key { from = mid } else { to = mid }
    }
    let part = &mut block[..((to - from) * ONE) as usize];
    let read = file.seek_read(part, from * ONE)?;
    Ok(part[..read].as_chunks::<{ ONE as usize }>().0.contains(&key.to_le_bytes()))
}

/// Updates the lists that are due. One that cannot be fetched stays as it is.
pub fn refresh(dir: &Path, fetch: Fetch) {
    let _ = std::fs::create_dir_all(dir);
    for list in &LISTS {
        let file = dir.join(list.file);
        let old = age(&file);
        if old.is_some_and(|a| a < list.max_age) {
            continue;
        }
        let tag = file.with_extension("etag");
        let etag = old.and_then(|_| std::fs::read_to_string(&tag).ok());
        match entries(&list.from, etag.as_deref(), fetch) {
            Ok(Some((all, etag))) if all.len() >= LEAST => {
                let bytes: Vec<u8> = all.iter().flat_map(|k| k.to_le_bytes()).collect();
                if write_atomic(&file, &bytes) {
                    let _ = std::fs::write(&tag, etag.unwrap_or_default());
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => touch(&file),
            Err(e) => eprintln!("guard: {}: {e}", list.file),
        }
    }
}

type Entries = Option<(Vec<u64>, Option<String>)>;

/// `None` if the list has not changed.
fn entries(from: &From, etag: Option<&str>, fetch: Fetch) -> Result<Entries, String> {
    let mut all = Vec::new();
    let mut add = |text: &str| all.extend(text.lines().filter_map(entry).map(|e| fingerprint(&e)));
    let mut tag = None;
    match from {
        From::One(url) => match fetch(url, etag)? {
            Fetched::NotModified => return Ok(None),
            Fetched::New { text, etag } => {
                add(&text);
                tag = etag;
            }
        },
        From::Parts(names, base) => {
            let Fetched::New { text, .. } = fetch(names, None)? else { return Ok(None) };
            let mut parts: Vec<&str> = text.lines().map(str::trim).filter(|n| n.ends_with(".txt") && !n.contains('/')).collect();
            parts.sort_unstable();
            parts.dedup();
            for part in parts.iter().take(20) {
                if let Fetched::New { text, .. } = fetch(&format!("{base}{part}"), None)? {
                    add(&text);
                }
            }
        }
    }
    all.sort_unstable();
    all.dedup();
    Ok(Some((all, tag)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_both_kinds_are_read() {
        let is = |line, name: &str| assert_eq!(entry(line).as_deref(), Some(name), "{line}");
        is("evil.test", "evil.test");
        is("||evil.test^$all", "evil.test");
        is("||www.shop.test/Login/^$all", "shop.test/login");
        is("||shop.test/a?x=1&amp;y=2^$all", "shop.test/a?x=1&y=2");
        for no in ["! Title", "# comment", "[Adblock Plus]", "", "@@||good.test^", "||evil.*/x^$all", "one word", "nodot"] {
            assert_eq!(entry(no), None, "{no}");
        }
    }

    #[test]
    fn a_page_goes_by_its_site_and_its_address() {
        let of = |u: &str| {
            let u = Url::parse(u).unwrap();
            names(u.host_str().unwrap(), &u)
        };
        let all = of("https://www.a.evil.co.uk/X/y/?q=1");
        for name in ["www.a.evil.co.uk", "a.evil.co.uk", "evil.co.uk", "a.evil.co.uk/x/y/?q=1", "a.evil.co.uk/x/y", "a.evil.co.uk/x"] {
            assert!(all.iter().any(|n| n == name), "{name} in {all:?}");
        }
        assert!(!all.iter().any(|n| n == "co.uk"));
        // Only the page itself, not everyone's.
        assert_eq!(of("https://sites.google.com/view/bad"), ["google.com", "sites.google.com/view/bad", "sites.google.com/view"]);
    }
}
