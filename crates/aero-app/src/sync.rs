//! Keeps bookmarks and settings the same on several computers, without an account
//! or a server: every computer writes one encrypted file of its own into a folder
//! that something else carries over, OneDrive for example, and reads the others'.

use aero_core::lang::{tr, tr_with};
use aero_store::{Change, Kind, Store};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FOLDER: &str = "sync.folder";
/// The password, readable only in this Windows account.
pub const SECRET: &str = "sync.secret";
/// The name of this computer's file.
pub const DEVICE: &str = "sync.device";
pub const SHORTEST: usize = 8;

const ENDING: &str = "aero";
const MAGIC: &[u8; 8] = b"AEROSY01";
/// What OWASP asks for with PBKDF2 and SHA-256. A quarter of a second.
const ROUNDS: u32 = 600_000;
const SALT: usize = 16;
const HEAD: usize = MAGIC.len() + 4 + SALT;
const NONCE: usize = 12;
const TAG: usize = 16;
/// How long the others are told that something was removed.
const YEAR_MS: i64 = 365 * 24 * 60 * 60 * 1000;

/// Settings that make sense on another computer; those that end with a dot stand for
/// all that start with them. Permissions, keys, folders and what depends on the
/// computer's screen and memory stay where they are.
const TRAVEL: [&str; 17] = [
    "look.backdrop", "look.accent", "look.dim", "look.clock", "home.sites", "home.clock", "home.clock_font", "home.pin.",
    "home.hide.", "translate.service", "translate.to", "search.engine", "session.restore", "adblock.enabled",
    "adblock.disabled.", "zoom.", "reader.look",
];

/// Whether another computer gets this, or may give it to us.
fn travels(c: &Change) -> bool {
    match c.kind {
        Kind::Bookmark => c.key.starts_with("https://") || c.key.starts_with("http://"),
        // The user's own picture is only here.
        Kind::Setting if c.key == "look.backdrop" => c.value.as_deref() != Some(crate::settings::Backdrop::Own.name()),
        Kind::Setting => TRAVEL.iter().any(|t| if t.ends_with('.') { c.key.starts_with(t) } else { c.key == *t }),
    }
}

/// What this computer tells the others.
pub fn ours(store: &Store) -> Vec<Change> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    let mut all = store.changes().unwrap_or_default();
    all.retain(|c| travels(c) && (c.value.is_some() || c.at > now - YEAR_MS));
    all
}

/// Names, times and sizes of the others' files.
pub type Seen = Vec<(PathBuf, SystemTime, u64)>;
/// What the others have; `None` if that is what was there before.
pub type Found = Option<(Vec<Change>, Seen)>;
/// Finding a key takes long on purpose, so each is kept, by salt and rounds.
type Keys = HashMap<(Vec<u8>, u32), [u8; 32]>;

pub fn files(folder: &Path) -> std::io::Result<Seen> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(folder)?.flatten() {
        let (path, about) = (entry.path(), entry.metadata()?);
        if about.is_file() && path.extension().is_some_and(|e| e == ENDING) {
            all.push((path, about.modified()?, about.len()));
        }
    }
    all.sort();
    Ok(all)
}

/// The folder, and how to read and write in it.
#[derive(Clone)]
pub struct Place {
    pub folder: PathBuf,
    device: String,
    pub password: String,
    keys: Arc<Mutex<Keys>>,
}

impl Place {
    pub fn new(folder: PathBuf, device: String, password: String) -> Place {
        Place { folder, device, password, keys: Arc::default() }
    }

    fn own(&self) -> PathBuf {
        self.folder.join(&self.device).with_extension(ENDING)
    }

    fn key(&self, salt: &[u8], rounds: u32) -> Result<[u8; 32], String> {
        let id = (salt.to_vec(), rounds);
        if let Some(key) = self.keys.lock().unwrap_or_else(|e| e.into_inner()).get(&id) {
            return Ok(*key);
        }
        let key = crypto::derive(self.password.as_bytes(), salt, rounds).ok_or(tr("Windows could not make a key."))?;
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).insert(id, key);
        Ok(key)
    }

    fn open(&self, file: &Path) -> Result<Vec<Change>, String> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let all = std::fs::read(file).map_err(|e| tr_with("{0} could not be read: {1}", &[&name, &e]))?;
        let strange = || tr_with("{0} is not a sync file of Aero, or it is broken.", &[&name]);
        let (head, rest) = all.split_at_checked(HEAD).ok_or_else(strange)?;
        if head[..6] != MAGIC[..6] {
            return Err(strange());
        }
        if &head[..8] != MAGIC {
            return Err(tr("Aero is newer on the other computer. Update it here, too.").into());
        }
        let rounds = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
        // A made-up number could keep us busy for hours.
        if !(1..=10_000_000).contains(&rounds) {
            return Err(strange());
        }
        let key = self.key(&head[12..], rounds)?;
        let (nonce, sealed) = rest.split_at_checked(NONCE).ok_or_else(strange)?;
        let text = crypto::open(&key, nonce, head, sealed).ok_or(tr("The password is not the one of the other computer."))?;
        read_changes(&text).ok_or_else(strange)
    }

    /// What the other computers have, unless it is what was `seen` before.
    pub fn read(&self, seen: Option<Seen>) -> Result<Found, String> {
        let mut now = files(&self.folder).map_err(|e| tr_with("The sync folder could not be opened: {0}", &[&e]))?;
        now.retain(|(path, ..)| *path != self.own());
        if seen.as_ref() == Some(&now) {
            return Ok(None);
        }
        let mut all = Vec::new();
        for (path, ..) in &now {
            all.extend(self.open(path)?);
        }
        all.retain(travels);
        Ok(Some((all, now)))
    }

    /// Writes this computer's file, unless it says the same already.
    pub fn write(&self, changes: &[Change]) -> Result<(), String> {
        let own = self.own();
        if self.open(&own).is_ok_and(|there| there == changes) {
            return Ok(());
        }
        // The same salt again, so that the others need not find a new key.
        let old = std::fs::read(&own).ok().filter(|f| f.len() > HEAD && f.starts_with(MAGIC));
        let mut head = MAGIC.to_vec();
        head.extend(ROUNDS.to_le_bytes());
        match old {
            Some(old) => head.extend(&old[12..HEAD]),
            None => head.extend(crypto::random::<SALT>().ok_or(tr("Windows could not make a random number."))?),
        }
        let key = self.key(&head[12..], ROUNDS)?;
        let nonce = crypto::random::<NONCE>().ok_or(tr("Windows could not make a random number."))?;
        let sealed = crypto::seal(&key, &nonce, &head, write_changes(changes).as_bytes()).ok_or(tr("The file could not be encrypted."))?;
        head.extend(nonce);
        head.extend(sealed);
        let new = own.with_extension("new");
        std::fs::write(&new, head).and_then(|()| std::fs::rename(&new, &own)).map_err(|e| tr_with("The sync file could not be written: {0}", &[&e]))
    }
}

fn write_changes(all: &[Change]) -> String {
    let rows: Vec<Value> = all.iter().map(|c| json!([(c.kind == Kind::Bookmark) as u8, c.key, c.value, c.at])).collect();
    json!({ "changes": rows }).to_string()
}

fn read_changes(text: &[u8]) -> Option<Vec<Change>> {
    let all: Value = serde_json::from_slice(text).ok()?;
    let read = |row: &Value| {
        let kind = if row[0].as_u64()? == 1 { Kind::Bookmark } else { Kind::Setting };
        let value = if row[2].is_null() { None } else { Some(row[2].as_str()?.to_string()) };
        Some(Change { kind, key: row[1].as_str()?.to_string(), value, at: row[3].as_i64()? })
    };
    all["changes"].as_array()?.iter().map(read).collect()
}

/// A name for this computer's file that says nothing about it.
pub fn new_device() -> Option<String> {
    Some(crypto::random::<8>()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// Where the user is on the way to switching it on.
#[derive(Clone, Default)]
pub struct Chosen {
    pub folder: PathBuf,
    /// Files of other computers are there; their password is needed.
    pub joins: bool,
    /// The password typed once; nobody else could tell of a slip.
    pub first: Option<String>,
}

#[derive(Clone, Default)]
pub struct Sync {
    pub place: Option<Place>,
    pub chosen: Option<Chosen>,
    pub input: String,
    pub busy: bool,
    pub seen: Option<Seen>,
    written: Option<u64>,
    /// When it last went well.
    pub last: Option<String>,
    pub error: Option<String>,
}

impl Sync {
    pub fn load(store: &Store) -> Sync {
        let get = |key| store.get_setting(key).ok().flatten();
        let place = (|| Some(Place::new(get(FOLDER)?.into(), get(DEVICE)?, crate::secret::unlock(&get(SECRET)?)?)))();
        if place.is_none() {
            let _ = store.forget_removed();
        }
        Sync { place, ..Default::default() }
    }

    /// Whether these differ from what the folder got last.
    pub fn is_new(&mut self, changes: &[Change]) -> bool {
        let mut hash = DefaultHasher::new();
        changes.hash(&mut hash);
        self.written.replace(hash.finish()) != Some(hash.finish())
    }

    /// Something went wrong: everything is read and written anew next time.
    pub fn fail(&mut self, why: String) {
        self.busy = false;
        self.error = Some(why);
        (self.seen, self.written) = (None, None);
    }

    /// Other computers whose file is in the folder.
    pub fn others(&self) -> usize {
        self.seen.as_ref().map_or(0, Vec::len)
    }
}

/// Folders on this computer that some program already carries over.
pub fn suggested() -> Vec<(&'static str, PathBuf)> {
    let mut all = Vec::new();
    if let Some(dir) = std::env::var_os("OneDrive").map(PathBuf::from).filter(|d| d.is_dir()) {
        all.push(("OneDrive", dir));
    }
    let dropbox = std::env::var_os("LOCALAPPDATA")
        .and_then(|d| std::fs::read(Path::new(&d).join("Dropbox").join("info.json")).ok())
        .and_then(|t| serde_json::from_slice::<Value>(&t).ok())
        .and_then(|v| Some(PathBuf::from(v["personal"]["path"].as_str()?)));
    all.extend(dropbox.filter(|d| d.is_dir()).map(|d| ("Dropbox", d)));
    all
}

/// The folder for the files inside the one that was chosen.
pub fn choose(folder: &Path) -> std::io::Result<Chosen> {
    let own = if folder.ends_with("Aero") || !files(folder)?.is_empty() { folder.to_path_buf() } else { folder.join("Aero") };
    std::fs::create_dir_all(&own)?;
    Ok(Chosen { joins: !files(&own)?.is_empty(), folder: own, first: None })
}

/// Windows' own window for choosing a folder; blocks until it closes.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
    use windows_sys::Win32::UI::Shell::{BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW};
    let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let mut path = [0u16; 1024];
    let ask = BROWSEINFOW { lpszTitle: title.as_ptr(), ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS, ..Default::default() };
    // SAFETY: `title` outlives the call, `path` is longer than the 260 letters Windows
    // writes at most, and what it hands out is freed.
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let found = SHBrowseForFolderW(&ask);
        if found.is_null() {
            return None;
        }
        let ok = SHGetPathFromIDListW(found, path.as_mut_ptr());
        CoTaskMemFree(found.cast());
        if ok == 0 {
            return None;
        }
    }
    let end = path.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&path[..end]).into())
}

/// AES-256-GCM and PBKDF2 of Windows itself.
mod crypto {
    use super::TAG;
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_AES_GCM_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptDecrypt, BCryptDeriveKeyPBKDF2, BCryptDestroyKey,
        BCryptEncrypt, BCryptGenRandom, BCryptGenerateSymmetricKey,
    };

    pub fn random<const N: usize>() -> Option<[u8; N]> {
        let mut out = [0; N];
        // SAFETY: `out` is as long as it says.
        let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), out.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        (status == 0).then_some(out)
    }

    pub fn derive(password: &[u8], salt: &[u8], rounds: u32) -> Option<[u8; 32]> {
        let mut out = [0; 32];
        // SAFETY: every pointer comes with the length of what it points to.
        let status = unsafe {
            BCryptDeriveKeyPBKDF2(
                BCRYPT_HMAC_SHA256_ALG_HANDLE,
                password.as_ptr(),
                password.len() as u32,
                salt.as_ptr(),
                salt.len() as u32,
                rounds as u64,
                out.as_mut_ptr(),
                32,
                0,
            )
        };
        (status == 0).then_some(out)
    }

    /// `text` with its tag behind it; `known` is not hidden, but may not change either.
    pub fn seal(key: &[u8; 32], nonce: &[u8], known: &[u8], text: &[u8]) -> Option<Vec<u8>> {
        let mut tag = [0; TAG];
        let mut out = run(key, nonce, known, &mut tag, text, true)?;
        out.extend(tag);
        Some(out)
    }

    /// `None` if the key is another one or anything was changed.
    pub fn open(key: &[u8; 32], nonce: &[u8], known: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (text, tag) = sealed.split_at_checked(sealed.len().checked_sub(TAG)?)?;
        run(key, nonce, known, &mut tag.try_into().ok()?, text, false)
    }

    fn run(key: &[u8; 32], nonce: &[u8], known: &[u8], tag: &mut [u8; TAG], text: &[u8], lock: bool) -> Option<Vec<u8>> {
        let mut about = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr().cast_mut(),
            cbNonce: nonce.len() as u32,
            pbAuthData: known.as_ptr().cast_mut(),
            cbAuthData: known.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG as u32,
            ..Default::default()
        };
        let mut out = vec![0; text.len()];
        let (mut handle, mut done) = (std::ptr::null_mut(), 0);
        let (none, len) = (std::ptr::null_mut(), u32::try_from(text.len()).ok()?);
        // SAFETY: all of it outlives the calls, `out` is as long as the text, and only
        // `tag` and `out` are written to.
        unsafe {
            if BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, none, 0, key.as_ptr(), 32, 0) != 0 {
                return None;
            }
            let work = if lock { BCryptEncrypt } else { BCryptDecrypt };
            let info = (&raw mut about).cast();
            let status = work(handle, text.as_ptr(), len, info, std::ptr::null_mut(), 0, out.as_mut_ptr(), len, &mut done, 0);
            BCryptDestroyKey(handle);
            (status == 0 && done == len).then_some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("aero-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn the_ciphers_are_the_ones_everybody_knows() {
        // RFC 7914, section 11.
        let key = crypto::derive(b"passwd", b"salt", 1).unwrap();
        assert_eq!(key.to_vec(), hex("55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"));
        // Test case 14 of the GCM specification: 16 zero bytes under a zero key.
        let sealed = crypto::seal(&[0; 32], &[0; 12], b"", &[0; 16]).unwrap();
        assert_eq!(sealed, hex("cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919"));
        assert_eq!(crypto::open(&[0; 32], &[0; 12], b"", &sealed).unwrap(), [0; 16]);
        assert_eq!(crypto::open(&[0; 32], &[0; 12], b"x", &sealed), None);
        assert_eq!(crypto::open(&[0; 32], &[0; 12], b"", b"short"), None);
    }

    #[test]
    fn only_what_makes_sense_elsewhere_travels() {
        let c = |kind, key: &str, value: &str| Change { kind, key: key.into(), value: Some(value.into()), at: 1 };
        for (key, yes) in [
            ("search.engine", true), ("zoom.a.test", true), ("home.pin.https://a.test/", true), ("permission.camera.https://a.test", false),
            ("sync.secret", false), ("translate.key.DeepL", false), ("downloads.dir", false), ("guard.enabled", false), ("zoom", false),
        ] {
            assert_eq!(travels(&c(Kind::Setting, key, "1")), yes, "{key}");
        }
        assert!(!travels(&c(Kind::Setting, "look.backdrop", crate::settings::Backdrop::Own.name())));
        assert!(travels(&c(Kind::Bookmark, "https://a.test/", "A")));
        assert!(!travels(&c(Kind::Bookmark, "javascript:alert(1)", "A")));
    }

    #[test]
    fn two_computers_meet_in_the_folder() {
        let dir = folder("meet");
        let (a, b) = (Store::open_in_memory().unwrap(), Store::open_in_memory().unwrap());
        let at = |device: &str, password: &str| Place::new(dir.clone(), device.into(), password.into());
        let (pa, pb) = (at("a", "çok gizli bir söz"), at("b", "çok gizli bir söz"));
        a.add_bookmark("https://a.test/", "Gizli başlık").unwrap();
        a.set_setting("search.engine", "Bing").unwrap();
        a.set_setting("downloads.dir", "C:\\Users").unwrap();
        assert!(choose(&dir).is_ok_and(|c| !c.joins && c.folder == dir.join("Aero")));
        pa.write(&ours(&a)).unwrap();
        assert!(choose(&dir).is_ok_and(|c| c.joins && c.folder == dir));

        let file = std::fs::read(dir.join("a.aero")).unwrap();
        assert!(!String::from_utf8_lossy(&file).contains("a.test"));
        // The same again leaves the file alone.
        pa.write(&ours(&a)).unwrap();
        assert_eq!(std::fs::read(dir.join("a.aero")).unwrap(), file);

        assert_eq!(at("b", "başka bir söz").read(None).unwrap_err(), "The password is not the one of the other computer.");
        let (theirs, seen) = pb.read(None).unwrap().unwrap();
        assert!(b.merge(&theirs).unwrap());
        assert_eq!(b.bookmarks().unwrap()[0].title, "Gizli başlık");
        assert_eq!(b.get_setting("search.engine").unwrap().as_deref(), Some("Bing"));
        assert_eq!(b.get_setting("downloads.dir").unwrap(), None);
        assert!(pb.read(Some(seen)).unwrap().is_none(), "nothing new");

        b.remove_bookmark(b.bookmarks().unwrap()[0].id).unwrap();
        pb.write(&ours(&b)).unwrap();
        a.merge(&pa.read(Some(Vec::new())).unwrap().unwrap().0).unwrap();
        assert!(a.bookmarks().unwrap().is_empty());

        // Neither half a file nor a foreign one is taken for an empty one.
        std::fs::write(dir.join("b.aero"), &file[..file.len() - 1]).unwrap();
        assert!(pa.read(None).is_err());
        std::fs::write(dir.join("b.aero"), "hello").unwrap();
        assert!(pa.read(None).unwrap_err().contains("broken"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
