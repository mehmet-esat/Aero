//! Bookmarks, history and extensions from the other browsers on this computer. All of them
//! are built on Chromium and keep them in the same places.

use crate::extensions::{self, Extension};
use crate::site_icons;
use aero_core::filter::site_of;
use aero_core::lang::tr_with;
use aero_store::Visit;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where each browser keeps its profiles, below `%LOCALAPPDATA%`.
const BROWSERS: [(&str, &str); 4] = [
    ("Chrome", r"Google\Chrome\User Data"),
    ("Edge", r"Microsoft\Edge\User Data"),
    ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
    ("Vivaldi", r"Vivaldi\User Data"),
];

/// One profile of another browser.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    dir: PathBuf,
}

#[derive(Debug)]
pub struct Found {
    /// Address and title.
    pub bookmarks: Vec<(String, String)>,
    pub history: Vec<Visit>,
    /// Copied and ready to be added.
    pub extensions: Vec<Extension>,
    /// Names of extensions Chromium no longer runs.
    pub left_out: Vec<String>,
}

/// The profiles there is something to take from.
pub fn sources() -> Vec<Source> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return Vec::new() };
    BROWSERS.iter().flat_map(|(name, dir)| profiles(name, &local.join(dir))).collect()
}

fn profiles(browser: &str, data: &Path) -> Vec<Source> {
    let state = std::fs::read_to_string(data.join("Local State")).unwrap_or_default();
    let state: Value = serde_json::from_str(&state).unwrap_or_default();
    let mut all: Vec<(String, PathBuf)> = std::fs::read_dir(data)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| name == "Default" || name.starts_with("Profile "))
        .filter(|(_, dir)| ["Bookmarks", "History", "Extensions"].iter().any(|f| dir.join(f).exists()))
        .collect();
    all.sort();
    let one = all.len() == 1;
    all.into_iter()
        .map(|(folder, dir)| {
            let own = state["profile"]["info_cache"][&folder]["name"].as_str().unwrap_or(&folder);
            Source { name: if one { browser.to_string() } else { format!("{browser} · {own}") }, dir }
        })
        .collect()
}

/// Reads a profile without changing it. `own` is Aero's: the copied extensions
/// go there, and a copy of the history, which the other browser keeps locked
/// while it runs.
pub fn read(from: &Source, own: &Path) -> Result<Found, String> {
    let bookmarks = std::fs::read_to_string(from.dir.join("Bookmarks")).unwrap_or_default();
    let history = from.dir.join("History");
    let mut visits = Vec::new();
    if history.exists() {
        let copy = own.join("import.db");
        let read = std::fs::copy(&history, &copy).map_err(|e| e.to_string());
        let read = read.and_then(|_| aero_store::chromium_history(&copy).map_err(|e| e.to_string()));
        let _ = std::fs::remove_file(&copy);
        visits = read.map_err(|e| {
        tr_with("The history of {0} could not be read. Close that browser and try again. ({1})", &[&from.name, &e])
    })?;
    }
    if let Err(e) = icons(from, own, &visits) {
        // The sites show their first letter then, until they are opened.
        eprintln!("import: {e}");
    }
    let (extensions, left_out) = extensions::from_browser(&from.dir, own);
    Ok(Found { bookmarks: flat(&bookmarks), history: visits, extensions, left_out })
}

/// Takes over the icons of the most visited sites, for the new-tab page.
fn icons(from: &Source, own: &Path, visits: &[Visit]) -> Result<(), String> {
    const MOST: usize = 300;
    let file = from.dir.join("Favicons");
    if visits.is_empty() || !file.exists() {
        return Ok(());
    }
    let mut count: HashMap<String, i64> = HashMap::new();
    for v in visits {
        if let Some(site) = site_of(&v.url) {
            *count.entry(site).or_default() += v.visits;
        }
    }
    let mut sites: Vec<(String, i64)> = count.into_iter().collect();
    sites.sort_by_key(|(_, n)| -n);
    let sites = sites.into_iter().take(MOST).map(|(site, _)| site).collect();
    let copy = own.join("import-icons.db");
    let read = std::fs::copy(&file, &copy).map_err(|e| e.to_string());
    let read = read.and_then(|_| aero_store::chromium_icons(&copy, &sites, site_of).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&copy);
    for (site, icon) in read? {
        site_icons::take_over(own, &site, &icon);
    }
    Ok(())
}

/// All bookmarks of the file in their order; Aero has no folders.
fn flat(json: &str) -> Vec<(String, String)> {
    fn walk(node: &Value, all: &mut Vec<(String, String)>) {
        if let Some(url) = node["url"].as_str()
            && (url.starts_with("http://") || url.starts_with("https://"))
        {
            all.push((url.to_string(), node["name"].as_str().unwrap_or_default().to_string()));
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, all);
        }
    }
    let file: Value = serde_json::from_str(json).unwrap_or_default();
    let mut all = Vec::new();
    for root in ["bookmark_bar", "other", "synced"] {
        walk(&file["roots"][root], &mut all);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_profiles_and_reads_bookmarks() {
        let data = std::env::temp_dir().join(format!("aero-import-{}", std::process::id()));
        for p in ["Default", "Profile 1", "System Profile"] {
            std::fs::create_dir_all(data.join(p)).unwrap();
        }
        let marks = r#"{"roots":{"bookmark_bar":{"children":[
            {"type":"folder","name":"İş","children":[{"type":"url","name":"A","url":"https://a.com/"}]},
            {"type":"url","name":"JS","url":"javascript:alert(1)"},
            {"type":"url","name":"B","url":"https://b.com/"}]},"other":{"children":[]}}}"#;
        std::fs::write(data.join("Default/Bookmarks"), marks).unwrap();
        let one = profiles("Chrome", &data);
        assert_eq!(one.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Chrome"]);
        let found = read(&one[0], &data).unwrap();
        assert_eq!(found.bookmarks, [("https://a.com/".into(), "A".into()), ("https://b.com/".into(), "B".into())]);
        assert!(found.history.is_empty());

        std::fs::write(data.join("Profile 1/Bookmarks"), "{}").unwrap();
        std::fs::write(data.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Ev"}}}}"#).unwrap();
        let names: Vec<_> = profiles("Chrome", &data).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Chrome · Ev", "Chrome · Profile 1"]);
        std::fs::write(data.join("Default/History"), "bozuk").unwrap();
        assert!(read(&one[0], &data).is_err());
        std::fs::remove_dir_all(&data).unwrap();
    }
}
