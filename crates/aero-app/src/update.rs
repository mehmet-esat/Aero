//! New versions of Aero. Once a day it reads a small file beside the latest
//! installer; nothing is downloaded or installed before the user says so.

use crate::extensions::sha256;
use crate::translate::agent;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Where `scripts/package.ps1`'s files are published.
const RELEASES: &str = "https://github.com/mehmet-esat/Aero-Releases/releases/latest/download/";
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
    Ready(Update),
    Loading(Update),
    Failed(String),
}

/// A test build can be pointed at another place.
fn releases() -> String {
    let other = if cfg!(debug_assertions) { std::env::var("AERO_RELEASES").ok() } else { None };
    other.unwrap_or_else(|| RELEASES.into())
}

/// Only what the installer put on this computer can be replaced by it.
pub fn possible() -> bool {
    let installed = std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").exists());
    installed || cfg!(debug_assertions) && std::env::var_os("AERO_RELEASES").is_some()
}

/// The version that is newer than this one, if there is one.
pub fn look() -> Result<Option<Update>, String> {
    let failed = |e: &dyn std::fmt::Display| format!("Güncelleme sorulamadı: {e}");
    let mut answer = agent().get(releases() + "latest.json").call().map_err(|e| failed(&e))?;
    match answer.status().as_u16() {
        200 => {}
        // Nothing has been published yet.
        404 => return Ok(None),
        code => return Err(failed(&format!("sunucu {code} dedi"))),
    }
    let text = answer.body_mut().read_to_string().map_err(|e| failed(&e))?;
    let found = parse(&text).ok_or_else(|| failed(&"yanıt anlaşılamadı"))?;
    Ok(newer(&found.version, env!("CARGO_PKG_VERSION")).then_some(found))
}

fn parse(text: &str) -> Option<Update> {
    let all: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let field = |name: &str| all[name].as_str().map(str::to_string);
    let u = Update { version: field("version")?, file: field("file")?, sha256: field("sha256")?.to_lowercase() };
    // The name becomes part of an address and of a path.
    let plain = u.file.ends_with(".exe") && u.file.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    (plain && numbers(&u.version).is_some() && u.sha256.len() == 64).then_some(u)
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
    let failed = |e: &dyn std::fmt::Display| format!("Güncelleme indirilemedi: {e}");
    let request = agent().get(releases() + &update.file).config().timeout_global(Some(SLOWEST)).build();
    let mut answer = request.call().map_err(|e| failed(&e))?;
    if answer.status() != 200 {
        return Err(failed(&format!("sunucu {} dedi", answer.status().as_u16())));
    }
    let installer = answer.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|e| failed(&e))?;
    let hash: String = sha256(&installer).unwrap_or_default().iter().map(|b| format!("{b:02x}")).collect();
    if hash != update.sha256 {
        return Err(failed(&"dosya bozuk ya da değiştirilmiş"));
    }
    let dir = folder(profile);
    let file = dir.join(&update.file);
    std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, installer)).map_err(|e| failed(&e))?;
    Ok(file)
}

fn folder(profile: &Path) -> PathBuf {
    profile.join("update")
}

/// Deletes the installer of an update that is done.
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
        let u = parse(&text).unwrap();
        let dir = std::env::temp_dir().join("aero-published");
        let file = download(&u, &dir).unwrap();
        println!("{} {} bytes", u.version, std::fs::metadata(file).unwrap().len());
        tidy(&dir);
        look().unwrap();
    }

    #[test]
    fn the_announcement_is_checked() {
        let hash = "A".repeat(64);
        let text = |file: &str| format!("\u{feff}{{\"version\":\"0.3.0\",\"file\":\"{file}\",\"sha256\":\"{hash}\"}}");
        assert_eq!(parse(&text("Aero-Setup-0.3.0.exe")).unwrap().sha256, "a".repeat(64));
        for bad in ["../x.exe", "a/b.exe", "x.msi", "x?.exe"] {
            assert!(parse(&text(bad)).is_none(), "{bad}");
        }
        assert!(parse("{}").is_none());
    }
}
