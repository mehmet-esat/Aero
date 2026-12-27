//! Chrome extensions. Aero fetches them from the Chrome Web Store (or takes a
//! folder), checks them, asks the user and keeps them unpacked in the profile.
//! Chromium reads the folders when it starts, so a change needs a restart.
//!
//! `<profile>/extensions/list.json` says what is there; each extension lies in
//! `<id>/<version>` beside it.

use crate::translate::agent;
use aero_core::engine::WantedExtension;
use aero_core::lang::{self, tr, tr_with};
use iced::widget::image::Handle;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const STORE: &str = "https://chromewebstore.google.com/";
const SERVICE: &str = "https://clients2.google.com/service/update2/crx";
/// Neither a download nor its unpacked files may be larger.
const MAX_BYTES: u64 = 300 << 20;
const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Debug)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub about: String,
    pub folder: PathBuf,
    /// Pages inside the extension.
    pub popup: Option<String>,
    pub options: Option<String>,
    pub icon: Option<Handle>,
    /// What it will be able to do, in words.
    pub powers: Vec<String>,
    /// Wants only the page it is clicked on, which Aero cannot grant.
    pub needs_click: bool,
    pub on: bool,
    /// From the store, which also has its updates.
    pub from_store: bool,
}

impl Extension {
    /// The address of one of its pages.
    pub fn page(&self, path: &str) -> String {
        format!("chrome-extension://{}/{}", self.id, path.trim_start_matches('/'))
    }
}

#[derive(Clone)]
pub struct Extensions {
    dir: PathBuf,
    pub list: Vec<Extension>,
    /// What Chromium has loaded: id and version.
    running: BTreeSet<(String, String)>,
    /// Whose files changed since.
    fresh: BTreeSet<String>,
    /// Chromium is taking in a change, and another one came meanwhile.
    setting: bool,
    again: bool,
    /// When the store was last asked for updates, in seconds since 1970.
    checked: u64,
}

/// The extension a page of the store is about.
pub fn in_store(url: &str) -> Option<&str> {
    let path = url.strip_prefix(STORE)?.split(['?', '#']).next()?;
    path.strip_prefix("detail/")?.split('/').find(|p| is_id(p))
}

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

fn is_version(s: &str) -> bool {
    !s.is_empty() && s.len() < 40 && s.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn dir(profile: &Path) -> PathBuf {
    profile.join("extensions")
}

fn read_list(dir: &Path) -> Value {
    let text = std::fs::read_to_string(dir.join("list.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Keeps Chromium from installing what other programs registered for Chrome. It
/// looks for that at its start, so the preference has to be there before.
pub fn prepare(profile: &Path) {
    let file = profile.join("cef").join("Default").join("Preferences");
    let mut all = match std::fs::read(&file) {
        Ok(text) => match serde_json::from_slice(&text) {
            Ok(Value::Object(all)) => all,
            // Chromium knows what to do with a damaged one.
            _ => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(_) => return,
    };
    let Some(ours) = all.entry("extensions").or_insert_with(|| json!({})).as_object_mut() else { return };
    if ours.insert("block_external_extensions".into(), true.into()) == Some(true.into()) {
        return;
    }
    let new = file.with_extension("aero");
    let done = std::fs::create_dir_all(profile.join("cef").join("Default"))
        .and_then(|()| std::fs::write(&new, Value::Object(all).to_string()))
        .and_then(|()| std::fs::rename(&new, &file));
    if let Err(e) = done {
        eprintln!("Preferences: {e}");
    }
}

/// The folders Chromium should load at its start.
pub fn folders(profile: &Path) -> Vec<PathBuf> {
    let all = Extensions::load(profile).list;
    // The folders are handed over in one line, separated by commas.
    let folders: Vec<PathBuf> =
        all.into_iter().filter(|e| e.on).map(|e| e.folder).filter(|f| !f.to_string_lossy().contains(',')).collect();
    // Those added before 0.2.2 still have it.
    for f in &folders {
        if let Ok(mut m) = read_manifest(f)
            && fix_addresses(&mut m)
        {
            let _ = write_manifest(f, &m);
        }
    }
    folders
}

/// The same for WebView2, which gets them with its first page.
pub fn to_load(profile: &Path) -> Vec<WantedExtension> {
    let folders = folders(profile);
    let all = Extensions::load(profile).list.into_iter().filter(|e| folders.contains(&e.folder));
    all.map(|e| WantedExtension { id: e.id, version: e.version, folder: e.folder, fresh: false }).collect()
}

/// What the extensions stored in CEF, once for each: WebView2 keeps it the same way,
/// in a place of its own.
pub fn bring_settings(profile: &Path) {
    fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)?.flatten() {
            let to = to.join(e.file_name());
            if e.file_type()?.is_dir() {
                copy(&e.path(), &to)?;
            } else if e.file_name() != "LOCK" {
                std::fs::copy(e.path(), to)?;
            }
        }
        Ok(())
    }
    let (from, to) = (profile.join("cef").join("Default"), profile.join("webview").join("EBWebView").join("Default"));
    for e in Extensions::load(profile).list {
        let stores = [
            format!("Local Extension Settings/{}", e.id),
            format!("Sync Extension Settings/{}", e.id),
            format!("IndexedDB/chrome-extension_{}_0.indexeddb.leveldb", e.id),
            format!("IndexedDB/chrome-extension_{}_0.indexeddb.blob", e.id),
        ];
        // One it has started to fill is not touched.
        if stores.iter().any(|s| to.join(s).exists()) {
            continue;
        }
        for s in stores.iter().filter(|s| from.join(s).is_dir()) {
            if let Err(e) = copy(&from.join(s), &to.join(s)) {
                eprintln!("settings of an extension: {e}");
                // Half of it would be worse than nothing.
                let _ = std::fs::remove_dir_all(to.join(s));
            }
        }
    }
}

/// Some extensions ask for an address that changes with every start for the
/// pictures they put into pages. CEF does not find the file behind such an
/// address, and the page shows a broken picture; so they get the fixed one.
fn fix_addresses(manifest: &mut Value) -> bool {
    // `[..]` would add an empty entry where there is none.
    let shared = manifest.get_mut("web_accessible_resources").and_then(Value::as_array_mut).into_iter().flatten();
    shared.filter_map(|r| r.as_object_mut()?.remove("use_dynamic_url")).count() > 0
}

fn write_manifest(folder: &Path, manifest: &Value) -> Result<(), String> {
    std::fs::write(folder.join("manifest.json"), manifest.to_string()).map_err(|e| tr_with("manifest.json could not be written: {0}", &[&e]))
}

/// Deletes what removed extensions and old versions left behind. Only once
/// Chromium has started with the current list.
pub fn tidy(profile: &Path) {
    let dir = dir(profile);
    let kept: Vec<(String, PathBuf)> = Extensions::load(profile).list.into_iter().map(|e| (e.id, e.folder)).collect();
    let inside = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    for of_one in inside(&dir) {
        let id = of_one.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !is_id(&id) {
            // A download the user said no to.
            let _ = std::fs::remove_dir_all(&of_one);
            continue;
        }
        match kept.iter().find(|(k, _)| *k == id) {
            Some((_, folder)) => {
                for old in inside(&of_one).filter(|p| p != folder) {
                    let _ = std::fs::remove_dir_all(old);
                }
            }
            None => {
                for chromium in [profile.join("cef").join("Default"), profile.join("webview").join("EBWebView").join("Default")] {
                    for kind in ["Local Extension Settings", "Sync Extension Settings", "Managed Extension Settings"] {
                        let _ = std::fs::remove_dir_all(chromium.join(kind).join(&id));
                    }
                    for kind in ["leveldb", "blob"] {
                        let _ = std::fs::remove_dir_all(
                            chromium.join("IndexedDB").join(format!("chrome-extension_{id}_0.indexeddb.{kind}")),
                        );
                    }
                }
                let _ = std::fs::remove_dir_all(&of_one);
            }
        }
    }
}

impl Extensions {
    pub fn load(profile: &Path) -> Extensions {
        let dir = dir(profile);
        let saved = read_list(&dir);
        let list: Vec<Extension> = saved["list"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let (id, version) = (e["id"].as_str()?, e["version"].as_str()?);
                if !is_id(id) || !is_version(version) {
                    return None;
                }
                let mut ext = describe(&dir.join(id).join(version), id).ok()?;
                ext.on = e["on"].as_bool().unwrap_or(true);
                ext.from_store = e["store"].as_bool().unwrap_or(false);
                Some(ext)
            })
            .collect();
        let running = state(&list);
        let checked = saved["checked"].as_u64().unwrap_or(0);
        Extensions { dir, list, running, fresh: BTreeSet::new(), setting: false, again: false, checked }
    }

    fn save(&self) -> Result<(), String> {
        let list: Vec<Value> = self
            .list
            .iter()
            .map(|e| json!({ "id": e.id, "version": e.version, "on": e.on, "store": e.from_store }))
            .collect();
        let text = json!({ "list": list, "checked": self.checked }).to_string();
        let file = self.dir.join("list.json");
        let new = self.dir.join("list.new");
        std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&new, text))
            .and_then(|()| std::fs::rename(&new, &file))
            .map_err(|e| tr_with("The list of extensions could not be written: {0}", &[&e]))
    }

    pub fn get(&self, id: &str) -> Option<&Extension> {
        self.list.iter().find(|e| e.id == id)
    }

    /// Those that work right now.
    pub fn working(&self) -> impl Iterator<Item = &Extension> {
        self.list.iter().filter(|e| self.running.contains(&(e.id.clone(), e.version.clone())))
    }

    /// Chromium has another list, and could not be brought to take this one.
    pub fn restart_due(&self) -> bool {
        !self.setting && state(&self.list) != self.running
    }

    /// A change is on its way to Chromium.
    pub fn setting(&self) -> bool {
        self.setting
    }

    /// What to ask Chromium for, where it has something else.
    pub fn wanted(&mut self) -> Option<Vec<WantedExtension>> {
        if self.setting {
            self.again = true;
            return None;
        }
        if self.fresh.is_empty() && state(&self.list) == self.running {
            return None;
        }
        self.setting = true;
        let fresh = std::mem::take(&mut self.fresh);
        let on = self.list.iter().filter(|e| e.on);
        Some(
            on.map(|e| WantedExtension {
                id: e.id.clone(),
                version: e.version.clone(),
                folder: e.folder.clone(),
                fresh: fresh.contains(&e.id),
            })
            .collect(),
        )
    }

    /// Takes in the answer, and says what to ask for next.
    pub fn set(&mut self, working: Option<Vec<(String, String)>>) -> Option<Vec<WantedExtension>> {
        self.setting = false;
        if let Some(working) = working {
            self.running = working.into_iter().collect();
        }
        std::mem::take(&mut self.again).then(|| self.wanted()).flatten()
    }

    /// Takes in what [`fetch`] or [`from_folder`] has prepared.
    pub fn add(&mut self, new: Extension) -> Result<(), String> {
        let folder = self.dir.join(&new.id).join(&new.version);
        let moved = (|| {
            if folder.exists() {
                std::fs::remove_dir_all(&folder)?;
            }
            std::fs::create_dir_all(self.dir.join(&new.id))?;
            std::fs::rename(&new.folder, &folder)
        })();
        moved.map_err(|e| tr_with("The extension could not be put in place: {0}", &[&e]))?;
        let on = self.get(&new.id).map_or(new.on, |old| old.on);
        if self.running.contains(&(new.id.clone(), new.version.clone())) {
            self.fresh.insert(new.id.clone());
        }
        self.list.retain(|e| e.id != new.id);
        self.list.push(Extension { folder, on, ..new });
        self.list.sort_by_key(|e| e.name.to_lowercase());
        self.save()
    }

    pub fn switch(&mut self, id: &str, on: bool) -> Result<(), String> {
        if let Some(e) = self.list.iter_mut().find(|e| e.id == id) {
            e.on = on;
        }
        self.save()
    }

    /// Its files go at the next start, see [`tidy`].
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.list.retain(|e| e.id != id);
        self.save()
    }

    /// What to ask the store about, once a day.
    pub fn due_updates(&mut self) -> Vec<Extension> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if now.abs_diff(self.checked) < DAY {
            return Vec::new();
        }
        let all: Vec<Extension> = self.list.iter().filter(|e| e.from_store).cloned().collect();
        if !all.is_empty() {
            self.checked = now;
            let _ = self.save();
        }
        all
    }
}

fn state(list: &[Extension]) -> BTreeSet<(String, String)> {
    list.iter().filter(|e| e.on).map(|e| (e.id.clone(), e.version.clone())).collect()
}

fn service(kind: &str, id: &str, version: &str) -> String {
    let chromium = aero_engine::CHROMIUM;
    let v = if version.is_empty() { String::new() } else { format!("%26v%3D{version}") };
    format!("{SERVICE}?response={kind}&prodversion={chromium}.0.0.0&acceptformat=crx3&x=id%3D{id}{v}%26uc")
}

/// Downloads an extension from the store and unpacks it, not yet added.
pub fn fetch(id: &str, profile: &Path) -> Result<Extension, String> {
    let failed = |e: &dyn std::fmt::Display| tr_with("The extension could not be downloaded: {0}", &[&e]);
    let mut answer = agent().get(service("redirect", id, "")).call().map_err(|e| failed(&e))?;
    match answer.status().as_u16() {
        200 => {}
        204 => return Err(tr("The store does not give this extension to this version of Chromium.").into()),
        code => return Err(failed(&tr_with("the store said {0}", &[&code]))),
    }
    let crx = answer.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| failed(&e))?;
    unpack(&crx, id, &staging(profile, id)?)
}

/// The newer version of an extension, if the store has one. One that wants
/// more than before is left out: the user has to agree to that first.
pub fn update(old: &Extension, profile: &Path) -> Option<Extension> {
    let answer = agent().get(service("updatecheck", &old.id, &old.version)).call().ok()?.body_mut().read_to_string().ok()?;
    let check = answer.split("<updatecheck").nth(1)?;
    let version = check.split(" version=\"").nth(1)?.split('"').next()?;
    if version == old.version || !check.contains("status=\"ok\"") {
        return None;
    }
    let new = fetch(&old.id, profile).map_err(|e| eprintln!("{}: {e}", old.name)).ok()?;
    (new.version != old.version && new.powers.iter().all(|p| old.powers.contains(p))).then_some(new)
}

/// An empty folder to unpack into, in the profile so that it can be renamed.
fn staging(profile: &Path, name: &str) -> Result<PathBuf, String> {
    let to = dir(profile).join(format!("new-{name}"));
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).map_err(|e| tr_with("The folder could not be opened: {0}", &[&e]))?;
    Ok(to)
}

/// Copies an unpacked extension, named by its manifest file.
pub fn from_folder(manifest: &Path, profile: &Path) -> Result<Extension, String> {
    fn copy(from: &Path, to: &Path, left: &mut u64) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)?.flatten() {
            let (kind, to) = (entry.file_type()?, to.join(entry.file_name()));
            if kind.is_dir() {
                copy(&entry.path(), &to, left)?;
            } else if kind.is_file() {
                *left = left.checked_sub(entry.metadata()?.len()).ok_or_else(|| std::io::Error::other(tr("the folder is too big")))?;
                std::fs::copy(entry.path(), to)?;
            }
        }
        Ok(())
    }
    let from = manifest.parent().ok_or(tr("The folder was not found."))?;
    // More than one can be on its way.
    let name = from.to_string_lossy().bytes().fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
    let to = staging(profile, &format!("folder-{name}"))?;
    copy(from, &to, &mut MAX_BYTES.clone()).map_err(|e| tr_with("The folder could not be copied: {0}", &[&e]))?;
    // Without a key Chromium would make the id from the path. This one stays the
    // same for the same folder, so choosing it again replaces the extension.
    let key = read_manifest(&to)?["key"].as_str().and_then(from_base64);
    let key = key.unwrap_or_else(|| from.to_string_lossy().to_lowercase().into_bytes());
    set_key(&to, &key)?;
    describe(&to, &id_of(&key)?)
}

/// Every Chrome has these two, not by the user's choice: Docs offline and payments.
const CHROMES_OWN: [&str; 2] = ["ghbmnnjooekpmoecnnnilnnbdlolhkhi", "nmmhkkegccagdldgiimedpiccmgmieda"];

/// Copies the extensions in a profile of another browser, except those in the
/// profile already. Also returns the names of those too old to run.
pub fn from_browser(other: &Path, profile: &Path) -> (Vec<Extension>, Vec<String>) {
    let have = read_list(&dir(profile));
    let have = |id: &str| have["list"].as_array().is_some_and(|l| l.iter().any(|e| e["id"] == id));
    // The newer browsers keep the list in the second file.
    let settings: Vec<Value> = ["Preferences", "Secure Preferences"]
        .iter()
        .filter_map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(other.join(f)).ok()?).ok())
        .map(|mut p| p["extensions"]["settings"].take())
        .collect();
    let folders = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let (mut new, mut old) = (Vec::new(), Vec::new());
    for of_one in folders(&other.join("Extensions")) {
        let id = of_one.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !is_id(&id) || CHROMES_OWN.contains(&id.as_str()) || have(&id) {
            continue;
        }
        // "1.2.3_0"; an update leaves the last version beside it for a while.
        let number = |p: &Path| -> Vec<u32> {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            name.split('_').next().unwrap_or_default().split('.').filter_map(|n| n.parse().ok()).collect()
        };
        let Some(newest) = folders(&of_one).max_by_key(|p| number(p)) else { continue };
        let Ok(manifest) = read_manifest(&newest) else { continue };
        if manifest.get("theme").is_some() || manifest.get("app").is_some() {
            continue;
        }
        if manifest["manifest_version"].as_u64() != Some(3) {
            let words = words(&newest, manifest["default_locale"].as_str());
            old.push(localize(manifest["name"].as_str().unwrap_or(&id), &words));
            continue;
        }
        match from_folder(&newest.join("manifest.json"), profile) {
            // Without the store's key it would be another extension.
            Ok(mut e) if e.id == id => {
                let state = settings.iter().map(|s| &s[&id]).find(|s| s.is_object());
                let stopped = |s: &Value| {
                    s["state"] == 0
                        || s["disable_reasons"].as_array().is_some_and(|r| !r.is_empty())
                        || s["disable_reasons"].as_u64().is_some_and(|r| r != 0)
                };
                e.on = !state.is_some_and(stopped);
                e.from_store = manifest["update_url"].as_str().is_some_and(|u| u.contains("google.com/"));
                new.push(e);
            }
            Ok(_) => {}
            Err(e) => eprintln!("{id}: {e}"),
        }
    }
    (new, old)
}

/// Checks a package of the store and unpacks it.
fn unpack(crx: &[u8], id: &str, to: &Path) -> Result<Extension, String> {
    let (key, zip) = check_crx(crx, id).ok_or(tr("The signature of the package could not be verified, so the extension was not installed."))?;
    let broken = |e: &dyn std::fmt::Display| tr_with("The package could not be opened: {0}", &[&e]);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| broken(&e))?;
    let mut left = MAX_BYTES;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| broken(&e))?;
        // `None` for a path that leads out of the folder.
        let Some(path) = file.enclosed_name() else { return Err(broken(&file.name())) };
        let path = to.join(path);
        if file.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| broken(&e))?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| broken(&e))?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| broken(&e))?;
        let n = std::io::copy(&mut file.by_ref().take(left + 1), &mut out).map_err(|e| broken(&e))?;
        left = left.checked_sub(n).ok_or_else(|| broken(&tr("too big")))?;
    }
    // With the store's own key it keeps the id it has in Chrome.
    set_key(to, key)?;
    let mut new = describe(to, id)?;
    new.from_store = true;
    Ok(new)
}

fn read_manifest(folder: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).map_err(|e| tr_with("manifest.json could not be read: {0}", &[&e]))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| tr_with("manifest.json is broken: {0}", &[&e]))
}

fn set_key(folder: &Path, key: &[u8]) -> Result<(), String> {
    let mut manifest = read_manifest(folder)?;
    let all = manifest.as_object_mut().ok_or(tr("manifest.json is broken."))?;
    all.insert("key".into(), to_base64(key).into());
    // Chromium refuses a folder with these; they are the store's.
    all.remove("update_url");
    let _ = std::fs::remove_dir_all(folder.join("_metadata"));
    fix_addresses(&mut manifest);
    write_manifest(folder, &manifest)
}

/// Reads an unpacked extension.
fn describe(folder: &Path, id: &str) -> Result<Extension, String> {
    let m = read_manifest(folder)?;
    if m.get("theme").is_some() || m.get("app").is_some() {
        return Err(tr("This is a theme or an app; Aero installs only extensions.").into());
    }
    if m["manifest_version"].as_u64() != Some(3) {
        return Err(tr("This extension is of the old kind (Manifest V2). Chromium no longer runs these.").into());
    }
    let version = m["version"].as_str().filter(|v| is_version(v)).ok_or(tr("The version of the extension could not be read."))?;
    let words = words(folder, m["default_locale"].as_str());
    let text = |v: &Value| localize(v.as_str().unwrap_or_default(), &words);
    let page = |v: &Value| v.as_str().filter(|p| !p.is_empty()).map(str::to_string);
    let icons = m["icons"].as_object().into_iter().flatten();
    let icon = icons
        .filter_map(|(size, path)| Some((size.parse::<u32>().ok()?, path.as_str()?)))
        // The smallest that is still sharp on a scaled screen.
        .min_by_key(|(size, _)| if *size >= 48 { *size } else { 10_000 - size });
    Ok(Extension {
        id: id.to_string(),
        name: text(&m["name"]),
        version: version.to_string(),
        about: text(&m["description"]),
        icon: icon.and_then(|(_, path)| read_icon(folder, path)),
        folder: folder.to_path_buf(),
        popup: page(&m["action"]["default_popup"]),
        options: page(&m["options_ui"]["page"]).or_else(|| page(&m["options_page"])),
        needs_click: m["permissions"].as_array().is_some_and(|p| p.iter().any(|p| p == "activeTab"))
            && m["host_permissions"].as_array().is_none_or(|h| h.is_empty()),
        powers: powers(&m),
        on: true,
        from_store: false,
    })
}

fn read_icon(folder: &Path, path: &str) -> Option<Handle> {
    let path = Path::new(path.trim_start_matches('/'));
    if !path.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
        return None;
    }
    let img = image::open(folder.join(path)).ok()?.thumbnail(64, 64).into_rgba8();
    Some(Handle::from_rgba(img.width(), img.height(), img.into_raw()))
}

/// The extension's own texts, in the language of the interface where it has them.
fn words(folder: &Path, default: Option<&str>) -> Value {
    let read = |lang: &str| {
        let text = std::fs::read_to_string(folder.join("_locales").join(lang).join("messages.json")).ok()?;
        serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()
    };
    let default = default.filter(|d| d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    let mut all = serde_json::Map::new();
    let own = lang::current().code;
    let own = read(own).or_else(|| read(lang::current().chromium.replace('-', "_").as_str()));
    for found in [default.and_then(read), own].into_iter().flatten() {
        for (name, v) in found.as_object().into_iter().flatten() {
            all.insert(name.to_lowercase(), v["message"].clone());
        }
    }
    Value::Object(all)
}

fn localize(text: &str, words: &Value) -> String {
    let name = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__"));
    let found = name.and_then(|n| words[n.to_lowercase()].as_str());
    found.unwrap_or(text).trim().to_string()
}

/// What the user agrees to, from what the manifest asks for.
fn powers(m: &Value) -> Vec<String> {
    let strings = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(str::to_string).collect()
    };
    let asked = strings(&m["permissions"]);
    let mut hosts: Vec<String> = asked.iter().filter(|p| p.contains("://") || *p == "<all_urls>").cloned().collect();
    hosts.extend(strings(&m["host_permissions"]));
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        hosts.extend(strings(&script["matches"]));
    }
    let host = |h: &str| h.split_once("://").map_or(h, |(_, r)| r).split('/').next().unwrap_or_default().to_string();
    let sites: BTreeSet<String> = hosts.iter().map(|h| host(h).trim_start_matches("*.").to_string()).collect();

    let mut all = Vec::new();
    if sites.iter().any(|s| s == "*" || s == "<all_urls>") {
        all.push(tr("Read and change your data on all sites").to_string());
    } else if !sites.is_empty() {
        let first: Vec<&str> = sites.iter().take(4).map(String::as_str).collect();
        let more = sites.len().saturating_sub(4);
        let first = first.join(", ");
        let first = if more > 0 { tr_with("{0} and more: {1}", &[&first, &more]) } else { first };
        all.push(tr_with("Read and change your data on these sites: {0}", &[&first]));
    }
    for (name, words) in [
        ("history", tr("Read and change your browsing history")),
        ("tabs", tr("See the addresses of your open tabs")),
        ("webNavigation", tr("See which pages you visit")),
        ("topSites", tr("See the sites you visit most")),
        ("bookmarks", tr("Read and change Chromium’s bookmarks")),
        ("downloads", tr("Manage your downloads")),
        ("clipboardRead", tr("Read what you copy")),
        ("geolocation", tr("See your location")),
        ("nativeMessaging", tr("Talk to other programs on your computer")),
        ("proxy", tr("Send your internet connection through another server")),
        ("privacy", tr("Change your privacy settings")),
        ("contentSettings", tr("Change the permissions of sites")),
        ("management", tr("Manage other extensions")),
        ("desktopCapture", tr("Capture your screen")),
        ("tabCapture", tr("Capture the picture of your tabs")),
        ("debugger", tr("Reach everything in your pages (debugger)")),
        ("declarativeNetRequest", tr("Block requests of pages")),
        ("notifications", tr("Show notifications")),
    ] {
        if asked.iter().any(|a| a == name) {
            all.push(words.to_string());
        }
    }
    all
}

/// The public key and the zip inside a CRX3 package, if it is signed with the
/// key that belongs to `id`.
fn check_crx<'a>(crx: &'a [u8], id: &str) -> Option<(&'a [u8], &'a [u8])> {
    let number = |at: usize| Some(u32::from_le_bytes(crx.get(at..at + 4)?.try_into().ok()?) as usize);
    if crx.get(..4)? != b"Cr24" || number(4)? != 3 {
        return None;
    }
    let header = crx.get(12..12usize.checked_add(number(8)?)?)?;
    let zip = crx.get(12 + header.len()..)?;
    let fields = protobuf(header)?;
    // Field 10000 holds the id again, and is signed together with the zip.
    let signed = fields.iter().find(|(n, _)| *n == 10_000)?.1;
    let mut data = b"CRX3 SignedData\0".to_vec();
    data.extend((signed.len() as u32).to_le_bytes());
    data.extend(signed);
    data.extend(zip);
    let hash = sha256(&data)?;
    // Field 2: signatures with RSA. The store adds its own to the author's.
    fields.iter().filter(|(n, _)| *n == 2).find_map(|(_, proof)| {
        let proof = protobuf(proof)?;
        let key = proof.iter().find(|(n, _)| *n == 1)?.1;
        let signature = proof.iter().find(|(n, _)| *n == 2)?.1;
        (id_of(key).ok()? == id && verify_rsa(key, &hash, signature)).then_some((key, zip))
    })
}

/// The byte fields of a protobuf message; the ones we read have no others.
fn protobuf(mut m: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn number(m: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for shift in (0..63).step_by(7) {
            let (b, rest) = m.split_first()?;
            *m = rest;
            n |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }
    let mut all = Vec::new();
    while !m.is_empty() {
        let tag = number(&mut m)?;
        if tag & 7 != 2 {
            return None;
        }
        let len = usize::try_from(number(&mut m)?).ok()?;
        let (field, rest) = m.split_at_checked(len)?;
        m = rest;
        all.push((tag >> 3, field));
    }
    Some(all)
}

/// An extension's id: the start of its key's hash, written with a to p.
fn id_of(key: &[u8]) -> Result<String, String> {
    let hash = sha256(key).ok_or(tr("The identity of the extension could not be worked out."))?;
    Ok(hash[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect())
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    // SAFETY: both buffers outlive the call and are passed with their lengths.
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), u32::try_from(data.len()).ok()?, out.as_mut_ptr(), 32)
    };
    (status == 0).then_some(out)
}

/// `key` is an X.509 public key, the signature RSA PKCS#1 v1.5 over SHA-256.
fn verify_rsa(key: &[u8], hash: &[u8; 32], signature: &[u8]) -> bool {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::*;
    let mut info: *mut CERT_PUBLIC_KEY_INFO = std::ptr::null_mut();
    let mut size = 0;
    let mut handle: BCRYPT_KEY_HANDLE = std::ptr::null_mut();
    // SAFETY: Windows allocates `info`, which is freed below; every buffer is
    // passed with its length and outlives the calls.
    unsafe {
        let decoded = CryptDecodeObjectEx(
            X509_ASN_ENCODING,
            X509_PUBLIC_KEY_INFO,
            key.as_ptr(),
            key.len() as u32,
            CRYPT_DECODE_ALLOC_FLAG,
            std::ptr::null(),
            (&raw mut info).cast(),
            &mut size,
        );
        if decoded == 0 {
            return false;
        }
        let imported = CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, 0, std::ptr::null(), &mut handle);
        LocalFree(info.cast());
        if imported == 0 {
            return false;
        }
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: BCRYPT_SHA256_ALGORITHM };
        let status = BCryptVerifySignature(
            handle,
            (&raw const padding).cast(),
            hash.as_ptr(),
            32,
            signature.as_ptr(),
            signature.len() as u32,
            BCRYPT_PAD_PKCS1,
        );
        BCryptDestroyKey(handle);
        status == 0
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(data: &[u8]) -> String {
    let mut out = String::new();
    for part in data.chunks(3) {
        let n = part.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - part.len()));
        for i in 0..4 {
            out.push(if i <= part.len() { BASE64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::new();
    for part in text.chunks(4) {
        let mut n = 0u32;
        for b in part {
            n = n << 6 | BASE64.iter().position(|x| x == b)? as u32;
        }
        n <<= 6 * (4 - part.len());
        out.extend(&n.to_be_bytes()[1..part.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRX: &[u8] = include_bytes!("../tests/data/sample.crx");
    const ID: &str = include_str!("../tests/data/sample.id");

    fn profile(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("aero-ext-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn extensions_of_another_browser_are_copied() {
        let (p, other) = (profile("own"), profile("other"));
        let made = unpack(CRX, ID, &staging(&p, ID).unwrap()).unwrap();
        // As Chrome keeps it: the version folder, the key and the store's address.
        let of_one = other.join("Extensions").join(ID);
        std::fs::create_dir_all(&of_one).unwrap();
        let mut m = read_manifest(&made.folder).unwrap();
        m["update_url"] = "https://clients2.google.com/service/update2/crx".into();
        std::fs::write(made.folder.join("manifest.json"), m.to_string()).unwrap();
        std::fs::rename(&made.folder, of_one.join("1.2.0_0")).unwrap();
        let old = other.join("Extensions").join("a".repeat(32)).join("1.0_0");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("manifest.json"), r#"{"name":"Eski","version":"1.0","manifest_version":2}"#).unwrap();

        let (new, left_out) = from_browser(&other, &p);
        assert_eq!(left_out, ["Eski"]);
        assert_eq!(new.iter().map(|e| (e.id.as_str(), e.on, e.from_store)).collect::<Vec<_>>(), [(ID, true, true)]);
        assert!(of_one.join("1.2.0_0").exists(), "the other browser keeps its own");

        // Switched off there means switched off here.
        let state = json!({ "extensions": { "settings": { ID: { "disable_reasons": [1] } } } });
        std::fs::write(other.join("Secure Preferences"), state.to_string()).unwrap();
        let (new, _) = from_browser(&other, &p);
        assert!(!new[0].on);
        let mut all = Extensions::load(&p);
        all.add(new[0].clone()).unwrap();
        assert!(!all.get(ID).unwrap().on);
        assert!(from_browser(&other, &p).0.is_empty(), "already there");
        for dir in [p, other] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_package_is_checked_unpacked_and_kept() {
        let p = profile("store");
        let new = unpack(CRX, ID, &staging(&p, ID).unwrap()).unwrap();
        assert_eq!((new.name.as_str(), new.version.as_str()), ("Sample extension", "1.2.0"));
        assert_eq!(new.popup.as_deref(), Some("popup.html"));
        assert!(new.icon.is_some());
        // Chromium gets the same id from the key we put in.
        let key = read_manifest(&new.folder).unwrap()["key"].as_str().and_then(from_base64).unwrap();
        assert_eq!(id_of(&key).unwrap(), ID);

        let mut all = Extensions::load(&p);
        assert!(!all.restart_due());
        assert_eq!(all.wanted(), None);
        all.add(new).unwrap();
        assert!(all.restart_due());
        assert_eq!(all.working().count(), 0);
        // Chromium takes it in; a change meanwhile waits for the answer.
        let want = all.wanted().unwrap();
        assert_eq!((want[0].id.as_str(), want[0].version.as_str(), want[0].fresh), (ID, "1.2.0", false));
        assert!(!all.restart_due());
        assert_eq!(all.wanted(), None);
        let works = vec![(ID.to_string(), "1.2.0".to_string())];
        assert_eq!(all.set(Some(works.clone())), None);
        assert_eq!(all.working().count(), 1);
        // The same version once more, with other files.
        all.add(unpack(CRX, ID, &staging(&p, ID).unwrap()).unwrap()).unwrap();
        assert!(all.wanted().unwrap()[0].fresh);
        assert_eq!(all.set(Some(works)), None);
        // One Chromium does not take waits for a restart.
        all.switch(ID, false).unwrap();
        assert_eq!(all.wanted(), Some(vec![]));
        assert_eq!(all.set(None), None);
        assert!(all.restart_due());
        all.switch(ID, true).unwrap();
        assert_eq!(folders(&p), [p.join("extensions").join(ID).join("1.2.0")]);
        all.switch(ID, false).unwrap();
        assert!(folders(&p).is_empty());
        all.remove(ID).unwrap();
        tidy(&p);
        assert!(!p.join("extensions").join(ID).exists());
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn settings_come_along_once() {
        let p = profile("bring");
        let id = "a".repeat(32);
        let old = p.join("extensions").join(&id).join("1");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("manifest.json"), r#"{"manifest_version":3,"name":"x","version":"1"}"#).unwrap();
        std::fs::write(p.join("extensions").join("list.json"), json!({ "list": [{ "id": id, "version": "1", "on": true }] }).to_string()).unwrap();
        let from = p.join("cef/Default/Local Extension Settings").join(&id);
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("1.log"), "old").unwrap();
        std::fs::write(from.join("LOCK"), "").unwrap();
        bring_settings(&p);
        let to = p.join("webview/EBWebView/Default/Local Extension Settings").join(&id);
        assert_eq!(std::fs::read_to_string(to.join("1.log")).unwrap(), "old");
        assert!(!to.join("LOCK").exists());
        std::fs::write(to.join("1.log"), "new").unwrap();
        bring_settings(&p);
        assert_eq!(std::fs::read_to_string(to.join("1.log")).unwrap(), "new");
        assert_eq!(to_load(&p).len(), 1);
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn a_changed_or_wrong_package_is_refused() {
        assert!(check_crx(CRX, ID).is_some());
        assert!(check_crx(CRX, &"a".repeat(32)).is_none());
        let mut changed = CRX.to_vec();
        *changed.last_mut().unwrap() ^= 1;
        assert!(check_crx(&changed, ID).is_none());
        for cut in [0, 3, 11, 20, 400] {
            assert!(check_crx(&CRX[..cut], ID).is_none(), "{cut}");
        }
    }

    #[test]
    fn chromium_is_told_to_leave_other_programs_extensions_alone() {
        let p = profile("prefs");
        let file = p.join("cef").join("Default").join("Preferences");
        let read = || -> Value { serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap() };
        prepare(&p);
        assert_eq!(read()["extensions"]["block_external_extensions"], true);
        std::fs::write(&file, r#"{"a":[1,2.5],"extensions":{"b":"c"}}"#).unwrap();
        prepare(&p);
        assert_eq!(read(), json!({"a": [1, 2.5], "extensions": {"b": "c", "block_external_extensions": true}}));
        std::fs::write(&file, "broken").unwrap();
        prepare(&p);
        assert_eq!(std::fs::read(&file).unwrap(), b"broken");
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn pictures_in_pages_get_a_fixed_address() {
        let p = profile("address");
        let new = unpack(CRX, ID, &staging(&p, ID).unwrap()).unwrap();
        let mut all = Extensions::load(&p);
        all.add(new).unwrap();
        // As one added by an older Aero.
        let folder = all.get(ID).unwrap().folder.clone();
        let mut m = read_manifest(&folder).unwrap();
        m["web_accessible_resources"] =
            json!([{ "matches": ["<all_urls>"], "resources": ["a.svg"], "use_dynamic_url": true }]);
        write_manifest(&folder, &m).unwrap();

        assert!(!fix_addresses(&mut json!({ "name": "x" })) && !m.is_null());
        assert_eq!(folders(&p), std::slice::from_ref(&folder));
        let after = read_manifest(&folder).unwrap();
        assert_eq!(after["web_accessible_resources"], json!([{ "matches": ["<all_urls>"], "resources": ["a.svg"] }]));
        assert_eq!(after["key"], m["key"]);
        std::fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn a_folder_keeps_its_id() {
        let p = profile("folder");
        let from = p.join("mine");
        std::fs::create_dir_all(from.join("js")).unwrap();
        std::fs::write(from.join("js/a.js"), "1").unwrap();
        std::fs::write(from.join("manifest.json"), r#"{"manifest_version":3,"name":"Benim","version":"1"}"#).unwrap();
        let first = from_folder(&from.join("manifest.json"), &p).unwrap();
        assert!(first.folder.join("js/a.js").exists() && is_id(&first.id) && !first.from_store);
        assert_eq!(from_folder(&from.join("manifest.json"), &p).unwrap().id, first.id);
        std::fs::write(from.join("manifest.json"), r#"{"manifest_version":2,"name":"Eski","version":"1"}"#).unwrap();
        assert!(from_folder(&from.join("manifest.json"), &p).unwrap_err().contains("V2"));
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn the_store_page_names_its_extension() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(in_store(&format!("{STORE}detail/ublock-origin-lite/{id}?hl=tr")), Some(id));
        assert_eq!(in_store(&format!("{STORE}detail/{id}")), Some(id));
        assert_eq!(in_store(&format!("{STORE}category/extensions")), None);
        assert_eq!(in_store(&format!("https://example.com/detail/x/{id}")), None);
    }

    #[test]
    fn permissions_are_told_in_words() {
        let all = powers(&json!({ "permissions": ["tabs", "storage"], "host_permissions": ["*://*/*"] }));
        assert_eq!(all.len(), 2);
        assert!(all[0].starts_with("Read and change your data on all sites"));
        let some = powers(&json!({ "content_scripts": [{ "matches": ["https://*.youtube.com/*", "https://youtube.com/a"] }] }));
        assert_eq!(some, ["Read and change your data on these sites: youtube.com"]);
        assert!(powers(&json!({ "permissions": ["storage", "activeTab"] })).is_empty());
    }

    #[test]
    fn base64_goes_both_ways() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"abcd\xff\x00"] {
            assert_eq!(from_base64(&to_base64(data)).unwrap(), data);
        }
        assert_eq!(to_base64(b"ab"), "YWI=");
    }
}
