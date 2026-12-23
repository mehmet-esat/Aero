//! Downloads: where files go, how far they are, and keeping them alive when
//! their tab is closed.

use crate::client::{Shared, is_popup, s, uf};
use aero_core::download::{safe_file_name, unique_download_name};
use aero_core::engine::{Download, DownloadState, EngineEvent};
use aero_core::ids::TabId;
use cef::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub struct Downloads {
    pub dir: PathBuf,
    running: HashMap<u32, Running>,
}

struct Running {
    path: PathBuf,
    /// Comes with the first progress report.
    control: Option<DownloadItemCallback>,
    cancel: bool,
}

impl Downloads {
    /// Picks the file's final path and holds it until the download ends: the
    /// file itself appears under that name only then.
    fn reserve(&mut self, id: u32, suggested: &str) -> PathBuf {
        let name = unique_download_name(&safe_file_name(suggested), |n| {
            let p = self.dir.join(n);
            p.exists() || self.running.values().any(|r| same_path(&r.path, &p))
        });
        let path = self.dir.join(name);
        self.running.insert(id, Running { path: path.clone(), control: None, cancel: false });
        path
    }

    /// What to cancel the download with; before its first report there is
    /// nothing yet, and that report then does it.
    pub fn cancel(&mut self, id: u32) -> Option<DownloadItemCallback> {
        let r = self.running.get_mut(&id)?;
        r.cancel = true;
        r.control.clone()
    }
}

/// Windows file names ignore case.
fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

wrap_download_handler! {
    pub struct AeroDownloads {
        shared: Arc<Shared>,
        tab: TabId,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> i32 {
            let url = s(url);
            if self.shared.filter().and_then(|f| f.danger(&url)).is_none() {
                return 1;
            }
            self.shared.send(EngineEvent::DownloadRefused { tab: self.tab, url });
            0
        }

        fn on_before_download(
            &self,
            browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> i32 {
            let (Some(browser), Some(item), Some(callback)) = (browser, download_item, callback) else { return 0 };
            let id = item.id();
            let path = {
                let mut d = self.shared.downloads();
                if let Err(e) = std::fs::create_dir_all(&d.dir) {
                    eprintln!("downloads: {}: {e}", d.dir.display());
                }
                d.reserve(id, &s(suggested_name))
            };
            self.shared.send(EngineEvent::Download(Download {
                id,
                path: path.clone(),
                received: 0,
                total: u64::try_from(item.total_bytes()).ok().filter(|t| *t > 0),
                state: DownloadState::Running,
            }));
            callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
            if browser.is_popup() == 0 {
                let empty = self.shared.page_use(self.tab, |u| {
                    u.downloads.insert(id);
                    !u.committed
                });
                if empty {
                    // The tab was opened by a link that turned out to be a file.
                    self.shared.retire(self.tab, browser);
                }
            }
            1
        }

        fn on_download_updated(
            &self,
            browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let id = item.id();
            let state = if item.is_complete() != 0 {
                DownloadState::Done
            } else if item.is_canceled() != 0 {
                DownloadState::Canceled
            } else if item.is_interrupted() != 0 {
                DownloadState::Failed
            } else {
                DownloadState::Running
            };
            let mut cancel = None;
            let path = {
                let mut d = self.shared.downloads();
                // Reports also come before a path is chosen.
                let Some(r) = d.running.get_mut(&id) else { return };
                if state == DownloadState::Running {
                    if let Some(c) = callback {
                        cancel = r.cancel.then(|| c.clone());
                        r.control = Some(c.clone());
                    }
                    r.path.clone()
                } else {
                    let path = r.path.clone();
                    d.running.remove(&id);
                    path
                }
            };
            if let Some(c) = cancel {
                c.cancel();
                return;
            }
            if state == DownloadState::Done {
                mark_from_web(&path, &uf(&item.url()));
            }
            self.shared.send(EngineEvent::Download(Download {
                id,
                path,
                received: item.received_bytes().max(0) as u64,
                total: u64::try_from(item.total_bytes()).ok().filter(|t| *t > 0),
                state,
            }));
            if state != DownloadState::Running
                && let Some(browser) = browser
                && !is_popup(Some(browser))
            {
                let over = self.shared.page_use(self.tab, |u| {
                    u.downloads.remove(&id);
                    u.retired && u.downloads.is_empty()
                });
                if over && let Some(host) = browser.host() {
                    host.close_browser(1);
                }
            }
        }
    }
}

/// Marks a file as coming from the internet, so Windows warns before running
/// it, unless Chromium has already done so.
fn mark_from_web(path: &Path, url: &str) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let stream = PathBuf::from(stream);
    if std::fs::metadata(&stream).is_ok() {
        return;
    }
    let host = if url.starts_with("http") && !url.contains(['\r', '\n']) { format!("HostUrl={url}\r\n") } else { String::new() };
    if let Err(e) = std::fs::write(&stream, format!("[ZoneTransfer]\r\nZoneId=3\r\n{host}")) {
        eprintln!("downloads: {}: {e}", stream.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_downloads_hold_their_name() {
        let mut d = Downloads { dir: PathBuf::from("no-such-folder"), ..Default::default() };
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(d.reserve(1, "a.zip")), "a.zip");
        assert_eq!(name(d.reserve(2, "A.zip")), "A (1).zip");
        d.running.remove(&1);
        assert_eq!(name(d.reserve(3, "a.zip")), "a.zip");
    }
}
