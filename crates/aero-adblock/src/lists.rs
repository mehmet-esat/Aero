//! Downloads the filter lists into the profile and keeps them fresh.

use crate::Blocker;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// (file name, address)
pub const LISTS: [(&str, &str); 2] = [
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
];
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const ENGINE: &str = "engine.bin";

/// What a download gave back.
pub enum Fetched {
    New { text: String, etag: Option<String> },
    NotModified,
}

pub type Fetch<'a> = &'a dyn Fn(&str, Option<&str>) -> Result<Fetched, String>;

/// Loads the saved blocker, then updates the lists if they are over a week old.
/// `on_ready` gets every new blocker, on a background thread.
pub fn start(dir: PathBuf, on_ready: impl Fn(Blocker) + Send + 'static) {
    std::thread::spawn(move || {
        let saved = std::fs::read(dir.join(ENGINE)).ok().and_then(|b| Blocker::deserialize(&b));
        let missing = saved.is_none();
        if let Some(b) = saved {
            on_ready(b);
        }
        let changed = refresh(&dir, MAX_AGE, &http_get);
        if (changed || missing)
            && let Some(b) = compile(&dir)
        {
            on_ready(b);
        }
    });
}

/// Updates lists older than `max_age`; `true` if any text changed. A list that
/// cannot be downloaded keeps its old copy and is tried again next time.
pub fn refresh(dir: &Path, max_age: Duration, fetch: Fetch) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let mut changed = false;
    for (name, url) in LISTS {
        let path = dir.join(name);
        let etag_path = dir.join(format!("{name}.etag"));
        let age = age(&path);
        if age.is_some_and(|a| a < max_age) {
            continue;
        }
        let etag = age.and_then(|_| std::fs::read_to_string(&etag_path).ok());
        match fetch(url, etag.as_deref()) {
            // A sign-in page of a hotel network is not a filter list.
            Ok(Fetched::New { text, .. }) if !text.trim_start().starts_with("[Adblock") => {}
            Ok(Fetched::New { text, etag }) => {
                if write_atomic(&path, text.as_bytes()) {
                    changed = true;
                    let _ = std::fs::write(&etag_path, etag.unwrap_or_default());
                }
            }
            Ok(Fetched::NotModified) => touch(&path),
            Err(e) => eprintln!("adblock: {name}: {e}"),
        }
    }
    changed
}

/// Builds the blocker from the lists on disk and saves its compiled form.
fn compile(dir: &Path) -> Option<Blocker> {
    let texts: Vec<String> = LISTS.iter().filter_map(|(n, _)| std::fs::read_to_string(dir.join(n)).ok()).collect();
    if texts.is_empty() {
        return None;
    }
    let blocker = Blocker::from_lists(texts);
    write_atomic(&dir.join(ENGINE), &blocker.serialize());
    Some(blocker)
}

/// `None` if there is no such file.
pub fn age(path: &Path) -> Option<Duration> {
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(SystemTime::now().duration_since(changed).unwrap_or_default())
}

/// It is as good as new.
pub fn touch(path: &Path) {
    let file = std::fs::File::options().write(true).open(path);
    let _ = file.and_then(|f| f.set_modified(SystemTime::now()));
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> bool {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path)).is_ok()
}

pub fn http_get(url: &str, etag: Option<&str>) -> Result<Fetched, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .tls_config(tls)
        .user_agent("Aero")
        .build()
        .into();
    let mut req = agent.get(url);
    if let Some(e) = etag.filter(|e| !e.is_empty()) {
        req = req.header("If-None-Match", e);
    }
    let mut res = req.call().map_err(|e| e.to_string())?;
    if res.status() == 304 {
        return Ok(Fetched::NotModified);
    }
    let etag = res.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
    let text = res.body_mut().with_config().limit(32 << 20).read_to_string().map_err(|e| e.to_string())?;
    Ok(Fetched::New { text, etag })
}
