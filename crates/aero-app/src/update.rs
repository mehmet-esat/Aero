//! New versions of Aero. Every few hours it reads a small file beside the latest
//! installer, downloads a newer one behind the user's back and then says so.
//! Installing closes Aero for a moment, so that waits for the user.
//!
//! The file and the installer come from the same place, so a hash alone would only
//! find damage. The file is signed with a key that is not kept there, see
//! `scripts/update-key.ps1`; without its signature nothing is downloaded.

use aero_core::lang::{tr, tr_with};
use crate::translate::agent;
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Where `scripts/package.ps1`'s files are published.
const RELEASES: &str = "https://github.com/mehmet-esat/Aero-Releases/releases/latest/download/";
/// What is new in a version, for people.
const NOTES: &str = "https://github.com/mehmet-esat/Aero-Releases/releases/tag/v";
/// Who may announce an update: the public halves of the keys (ECDSA P-256, X and Y), one per line.
const KEYS: &str = include_str!("../assets/update-key.txt");
/// Between two looks.
pub const EVERY: Duration = Duration::from_secs(3 * 60 * 60);
const MAX_BYTES: u64 = 500 << 20;
/// The installer is about 140 MB; a slow connection needs its time.
const SLOWEST: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    file: String,
    sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Unknown,
    Looking,
    Current,
    /// There is one, and the user wants to be asked before the download.
    Found(Update),
    Loading(Update),
    /// Downloaded and checked.
    Ready(Update, PathBuf),
    Failed(String),
}

impl State {
    /// The version to tell the user about.
    pub fn new_version(&self) -> Option<&str> {
        match self {
            State::Found(u) | State::Ready(u, _) => Some(&u.version),
            _ => None,
        }
    }
}

pub fn notes(version: &str) -> String {
    format!("{NOTES}{version}")
}

/// A test build can be pointed at another place.
fn releases() -> String {
    let other = if cfg!(debug_assertions) { std::env::var("AERO_RELEASES").ok() } else { None };
    other.unwrap_or_else(|| RELEASES.into())
}

fn keys() -> String {
    let other = if cfg!(debug_assertions) { std::env::var("AERO_UPDATE_KEY").ok() } else { None };
    other.unwrap_or_else(|| KEYS.into())
}

/// Only what the installer put on this computer can be replaced by it.
pub fn possible() -> bool {
    let installed = std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").exists());
    installed || cfg!(debug_assertions) && std::env::var_os("AERO_RELEASES").is_some()
}

/// The version that is newer than this one, if there is one.
pub fn look() -> Result<Option<Update>, String> {
    let failed = |e: &dyn std::fmt::Display| tr_with("Could not ask for an update: {0}", &[&e]);
    let mut answer = agent().get(releases() + "latest.json").call().map_err(|e| failed(&e))?;
    match answer.status().as_u16() {
        200 => {}
        // Nothing has been published yet.
        404 => return Ok(None),
        code => return Err(failed(&tr_with("the server said {0}", &[&code]))),
    }
    let text = answer.body_mut().read_to_string().map_err(|e| failed(&e))?;
    let (found, signature) = parse(&text).ok_or_else(|| failed(&tr("the answer was not understood")))?;
    if !newer(&found.version, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    if !signed(&found, &signature, &keys()) {
        return Err(tr_with(
            "Aero {0} was found, but its signature is not Aero’s. It was not downloaded, for your safety.",
            &[&found.version],
        ));
    }
    Ok(Some(found))
}

/// The announced version and the signature of the announcement.
fn parse(text: &str) -> Option<(Update, String)> {
    let all: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let field = |name: &str| all[name].as_str().map(str::to_string);
    let u = Update { version: field("version")?, file: field("file")?, sha256: field("sha256")?.to_lowercase() };
    // The name becomes part of an address and of a path.
    let plain = u.file.ends_with(".exe") && u.file.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    let signature = field("signature").unwrap_or_default();
    (plain && numbers(&u.version).is_some() && u.sha256.len() == 64).then_some((u, signature))
}

/// Whether one of the keys has signed exactly this version, file and hash.
fn signed(u: &Update, signature: &str, keys: &str) -> bool {
    let text = format!("Aero\n{}\n{}\n{}", u.version, u.file, u.sha256);
    let (Ok(hash), Some(signature)) = (sha256(text.as_bytes()), unhex(signature)) else { return false };
    keys.lines().filter_map(|k| unhex(k.trim())).any(|key| verify(&key, &hash, &signature))
}

/// ECDSA over P-256, by Windows.
fn verify(key: &[u8; 64], hash: &[u8; 32], signature: &[u8; 64]) -> bool {
    use windows_sys::Win32::Security::Cryptography::*;
    // What Windows wants before X and Y: the kind of key and the length of one of them.
    let mut blob = [BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes(), 32u32.to_le_bytes()].concat();
    blob.extend_from_slice(key);
    let mut handle: BCRYPT_KEY_HANDLE = std::ptr::null_mut();
    // SAFETY: every buffer is passed with its length and outlives the calls; the key
    // is only used if Windows made it, and destroyed afterwards.
    unsafe {
        let (kind, size) = (BCRYPT_ECCPUBLIC_BLOB, blob.len() as u32);
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, std::ptr::null_mut(), kind, &mut handle, blob.as_ptr(), size, 0) != 0 {
            return false;
        }
        let right = BCryptVerifySignature(handle, std::ptr::null(), hash.as_ptr(), 32, signature.as_ptr(), 64, 0) == 0;
        BCryptDestroyKey(handle);
        right
    }
}

fn unhex(text: &str) -> Option<[u8; 64]> {
    let mut out = [0; 64];
    if text.len() != 128 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let all: Vec<u32> = version.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    all.try_into().ok()
}

fn newer(found: &str, own: &str) -> bool {
    numbers(found) > numbers(own)
}

/// Downloads the installer and checks that it is the one that was announced.
pub fn download(update: &Update, profile: &Path) -> Result<PathBuf, String> {
    let failed = |e: &dyn std::fmt::Display| tr_with("The update could not be downloaded: {0}", &[&e]);
    let file = folder(profile).join(&update.file);
    // From an earlier run that ended before it was installed.
    if hash_of(&file).is_ok_and(|h| h == update.sha256) {
        return Ok(file);
    }
    tidy(profile);
    let request = agent().get(releases() + &update.file).config().timeout_global(Some(SLOWEST)).build();
    let mut answer = request.call().map_err(|e| failed(&e))?;
    if answer.status() != 200 {
        return Err(failed(&tr_with("the server said {0}", &[&answer.status().as_u16()])));
    }
    // Straight to the disk: it is larger than all of Aero in memory.
    let part = file.with_extension("part");
    let mut installer = answer.body_mut().with_config().limit(MAX_BYTES).reader();
    let save = || {
        std::fs::create_dir_all(folder(profile))?;
        std::io::copy(&mut installer, &mut File::create(&part)?)
    };
    let hash = { save }().and_then(|_| hash_of(&part)).map_err(|e| failed(&e))?;
    if hash != update.sha256 {
        tidy(profile);
        return Err(failed(&tr("the file is broken or was changed")));
    }
    std::fs::rename(&part, &file).map_err(|e| failed(&e))?;
    Ok(file)
}

fn hash_of(file: &Path) -> std::io::Result<String> {
    Ok(sha256(File::open(file)?)?.iter().map(|b| format!("{b:02x}")).collect())
}

/// Reads to the end, piece by piece.
fn sha256(mut from: impl Read) -> std::io::Result<[u8; 32]> {
    use windows_sys::Win32::Security::Cryptography::*;
    let mut piece = vec![0u8; 1 << 20];
    let mut out = [0u8; 32];
    let mut hash: BCRYPT_HASH_HANDLE = std::ptr::null_mut();
    // SAFETY: Windows allocates the hash, which is destroyed below; every buffer
    // is passed with its length and outlives the calls.
    unsafe {
        let made = BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, std::ptr::null_mut(), 0, std::ptr::null(), 0, 0);
        let mut read = if made == 0 { Ok(()) } else { Err(std::io::Error::other("SHA-256")) };
        while read.is_ok() {
            match from.read(&mut piece) {
                Ok(0) => break,
                Ok(n) => _ = BCryptHashData(hash, piece.as_ptr(), n as u32, 0),
                Err(e) => read = Err(e),
            }
        }
        BCryptFinishHash(hash, out.as_mut_ptr(), 32, 0);
        BCryptDestroyHash(hash);
        read?;
    }
    Ok(out)
}

fn folder(profile: &Path) -> PathBuf {
    profile.join("update")
}

/// Deletes the installers of updates that are done.
pub fn tidy(profile: &Path) {
    let _ = std::fs::remove_dir_all(folder(profile));
}

/// Starts the installer, which waits for Aero to end and then opens it again.
pub fn install(installer: &Path) {
    if let Err(e) = Command::new(installer).args(["/S", "/UPDATE"]).spawn() {
        eprintln!("{}: {e}", installer.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_later_version_is_an_update() {
        assert!(newer("0.10.0", "0.9.9") && newer("1.0.0", "0.9.9"));
        assert!(!newer("0.2.0", "0.2.0") && !newer("0.1.9", "0.2.0") && !newer("yeni", "0.2.0"));
    }

    /// After publishing: `cargo test -p aero-app published -- --ignored`.
    #[test]
    #[ignore = "downloads the published installer"]
    fn the_published_version_can_be_downloaded() {
        let text = agent().get(releases() + "latest.json").call().unwrap().body_mut().read_to_string().unwrap();
        let (u, signature) = parse(&text).unwrap();
        assert!(signed(&u, &signature, KEYS));
        let dir = std::env::temp_dir().join("aero-published");
        let file = download(&u, &dir).unwrap();
        println!("{} {} bytes", u.version, std::fs::metadata(file).unwrap().len());
        tidy(&dir);
        look().unwrap();
    }

    #[test]
    fn a_downloaded_installer_is_taken_again() {
        let dir = std::env::temp_dir().join(format!("aero-update-{}", std::process::id()));
        std::fs::create_dir_all(folder(&dir)).unwrap();
        let file = folder(&dir).join("Aero-Setup-9.0.0.exe");
        std::fs::write(&file, "abc").unwrap();
        let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(hash_of(&file).unwrap(), sha256);
        let u = Update { version: "9.0.0".into(), file: "Aero-Setup-9.0.0.exe".into(), sha256: sha256.into() };
        assert_eq!(download(&u, &dir).unwrap(), file);
        tidy(&dir);
        assert!(!file.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_announcement_is_checked() {
        let hash = "A".repeat(64);
        let text = |file: &str| format!("\u{feff}{{\"version\":\"0.3.0\",\"file\":\"{file}\",\"sha256\":\"{hash}\"}}");
        assert_eq!(parse(&text("Aero-Setup-0.3.0.exe")).unwrap().0.sha256, "a".repeat(64));
        for bad in ["../x.exe", "a/b.exe", "x.msi", "x?.exe"] {
            assert!(parse(&text(bad)).is_none(), "{bad}");
        }
        assert!(parse("{}").is_none());
    }

    /// Made by the functions `scripts/update-key.ps1` uses, with a key that was thrown away.
    #[test]
    fn only_the_own_key_can_announce_an_update() {
        let key = "0cda68dfb6a6c958811952934065ec07091f7b8964d1034e3cb96be9fc0c0c51\
                   43f2fdf85b6b62dffbc6c70527eca32214150caa041260ce40f1feeceff421a8";
        let signature = "f7505f20054ec4356a1d0ead476d6d79702d08e46af22fa655a7dc2cf0181d03\
                         5a48fbd6983866cc2742d9b9ee3d17989d72cd50a5edd7246a1c8e2348cd67ee";
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let u = |version: &str, file: &str, sha256: &str| Update {
            version: version.into(),
            file: file.into(),
            sha256: sha256.into(),
        };
        let right = u("9.0.0", "Aero-Setup-9.0.0.exe", hash);
        assert!(signed(&right, signature, key));
        // While one key follows another, both are known.
        let other = KEYS.lines().next().map_or("ab".repeat(64), str::to_string);
        assert!(signed(&right, signature, &format!("{other}\r\n{key}\n")));
        assert!(!signed(&right, signature, &other) && !signed(&right, signature, ""));
        assert!(!signed(&right, "", key) && !signed(&right, &"0".repeat(128), key));
        assert!(!signed(&right, &signature.replace("f75", "f76"), key));
        for wrong in [
            u("9.0.1", "Aero-Setup-9.0.0.exe", hash),
            u("9.0.0", "Aero-Setup-9.0.1.exe", hash),
            u("9.0.0", "Aero-Setup-9.0.0.exe", &"a".repeat(64)),
        ] {
            assert!(!signed(&wrong, signature, key), "{wrong:?}");
        }
    }
}
