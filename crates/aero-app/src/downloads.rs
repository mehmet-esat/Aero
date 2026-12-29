//! The list behind the downloads panel. Lives as long as Aero runs.

use aero_core::engine::{Download, DownloadState};
use aero_core::lang::{self, tr, tr_with};
use aero_store::Store;
use std::path::{Path, PathBuf};

/// Overrides the Windows folder; there is no switch for it in the settings.
const DIR: &str = "downloads.dir";

#[derive(Clone, Default)]
pub struct Downloads {
    /// Newest first.
    pub list: Vec<Download>,
    /// Something started or ended since the panel was last open.
    pub unseen: bool,
}

impl Downloads {
    pub fn update(&mut self, d: Download) {
        match self.list.iter_mut().find(|x| x.id == d.id) {
            Some(old) => {
                self.unseen |= old.state != d.state;
                *old = d;
            }
            None => {
                self.unseen = true;
                self.list.insert(0, d);
            }
        }
    }

    /// Those that have not ended.
    pub fn running(&self) -> usize {
        self.list.iter().filter(|d| open(d)).count()
    }

    pub fn clear_finished(&mut self) {
        self.list.retain(open);
    }
}

fn open(d: &Download) -> bool {
    matches!(d.state, DownloadState::Running | DownloadState::Held)
}

pub fn file_name(d: &Download) -> String {
    d.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn status_text(d: &Download) -> String {
    match (d.state, d.total) {
        (DownloadState::Running, Some(t)) => format!("{} / {}", size_text(d.received), size_text(t)),
        (DownloadState::Running, None) => size_text(d.received),
        (DownloadState::Held, _) => tr("Windows does not know this file and waits for your answer.").into(),
        (DownloadState::Done, _) => tr_with("Finished, {0}", &[&size_text(d.received)]),
        (DownloadState::Canceled, _) => tr("Cancelled").into(),
        (DownloadState::Failed, _) => tr("Could not be downloaded").into(),
    }
}

fn size_text(bytes: u64) -> String {
    let lang::Language { units, decimal, .. } = lang::current();
    if bytes < 1024 {
        return tr_with("{0} bytes", &[&bytes]);
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1023.95 && unit + 1 < units.len() {
        v /= 1024.0;
        unit += 1;
    }
    format!("{v:.1} {}", units[unit]).replacen('.', &decimal.to_string(), 1)
}

/// Opens the folder with the file selected.
pub fn show_in_folder(path: &Path) {
    use std::os::windows::process::CommandExt;
    let arg = format!("/select,\"{}\"", path.display());
    if let Err(e) = std::process::Command::new("explorer.exe").raw_arg(arg).spawn() {
        eprintln!("explorer: {e}");
    }
}

/// The user's own Downloads folder, wherever they have moved it.
pub fn folder(store: &Store) -> PathBuf {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
    if let Some(dir) = store.get_setting(DIR).ok().flatten() {
        return dir.into();
    }
    let mut wide = std::ptr::null_mut();
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut wide) >= 0;
        let text = found.then(|| {
            let len = (0..).take_while(|i| *wide.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(wide, len))
        });
        CoTaskMemFree(wide as _);
        text.map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("Aero"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: u32, state: DownloadState) -> Download {
        Download { id, path: format!("C:\\x\\{id}.zip").into(), received: 1536, total: Some(5 << 20), state }
    }

    #[test]
    fn updates_replace_and_new_ones_come_first() {
        let mut d = Downloads::default();
        d.update(at(1, DownloadState::Running));
        d.update(at(2, DownloadState::Running));
        d.unseen = false;
        d.update(at(1, DownloadState::Running));
        assert!(!d.unseen, "progress alone is not news");
        d.update(at(1, DownloadState::Done));
        assert!(d.unseen);
        assert_eq!(d.list.iter().map(|x| x.id).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(d.running(), 1);
        d.clear_finished();
        assert_eq!(d.list.len(), 1);
    }

    #[test]
    fn texts() {
        assert_eq!(file_name(&at(7, DownloadState::Done)), "7.zip");
        assert_eq!(status_text(&at(1, DownloadState::Running)), "1.5 KB / 5.0 MB");
        assert_eq!(size_text(12), "12 bytes");
        assert_eq!(size_text((1 << 20) - 1), "1.0 MB");
    }
}
