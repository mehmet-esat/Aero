//! What the list of downloads hears.

mod common;

use aero_core::engine::{Download, DownloadState, Engine, EngineEvent};
use common::{Browser, TAB, page};
use std::path::PathBuf;
use std::time::Duration;

fn answer(path: &str) -> Option<String> {
    let file = |name: &str, length: &str| {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close";
        Some(format!("{head}\r\nContent-Disposition: attachment; filename={name}\r\n{length}\r\n{}", "MZab".repeat(25_000)))
    };
    match path {
        "/whole" => file("whole.bin", "Content-Length: 100000\r\n"),
        "/program" => file("program.exe", ""),
        "/broken" => file("broken.bin", "Content-Length: 5000000\r\n"),
        _ => page("<title>first</title>"),
    }
}

/// All that was said of downloads, the last of each; and whether the tab closed.
fn listen(b: &Browser, time: u64) -> (Vec<Download>, bool) {
    let (mut all, mut closed): (Vec<Download>, _) = (Vec::new(), false);
    b.hear(Duration::from_millis(time), |ev| {
        match ev {
            EngineEvent::Download(d) => match all.iter_mut().find(|x| x.id == d.id) {
                Some(old) => *old = d,
                None => all.push(d),
            },
            EngineEvent::Closed { .. } => closed = true,
            _ => {}
        }
        None::<()>
    });
    (all, closed)
}

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("aero-downloads-{name}-{}", std::process::id()))
}

#[test]
fn a_file_in_a_tab_of_its_own_is_listed() {
    let Some(b) = Browser::new(answer) else { return };
    let to = folder("whole");
    b.engine.set_download_dir(to.clone());
    b.open("whole");
    let (all, closed) = listen(&b, 4000);
    drop(b);
    let _ = std::fs::remove_dir_all(to);
    assert!(closed);
    assert_eq!(all.iter().map(|d| d.state).collect::<Vec<_>>(), [DownloadState::Done], "{all:?}");
}

#[test]
fn a_file_that_breaks_off_is_listed_once() {
    let Some(b) = Browser::new(answer) else { return };
    let to = folder("broken");
    b.engine.set_download_dir(to.clone());
    b.open("first");
    listen(&b, 1500);
    b.engine.navigate(TAB, &b.at("broken"));
    let (all, _) = listen(&b, 15000);
    drop(b);
    let _ = std::fs::remove_dir_all(to);
    assert_eq!(all.iter().map(|d| d.state).collect::<Vec<_>>(), [DownloadState::Failed], "{all:?}");
}

/// SmartScreen does not know the file; only the user may decide to keep it.
#[test]
fn an_unknown_program_says_that_it_waits() {
    let Some(b) = Browser::new(answer) else { return };
    let to = folder("held");
    b.engine.set_download_dir(to.clone());
    b.open("first");
    listen(&b, 1500);
    b.engine.navigate(TAB, &b.at("program"));
    let (all, _) = listen(&b, 8000);
    assert_eq!(all.iter().map(|d| d.state).collect::<Vec<_>>(), [DownloadState::Held], "{all:?}");
    b.engine.cancel_download(all[0].id);
    let (all, _) = listen(&b, 2000);
    drop(b);
    let _ = std::fs::remove_dir_all(to);
    assert_eq!(all.iter().map(|d| d.state).collect::<Vec<_>>(), [DownloadState::Canceled], "{all:?}");
}

/// WebView2 has a page of its own for a site that does not answer, which must stay hidden.
#[test]
fn a_file_does_not_uncover_a_page_that_failed() {
    let Some(b) = Browser::new(answer) else { return };
    let (to, gone) = (folder("failed"), "http://localhost:65432/");
    b.engine.set_download_dir(to.clone());
    b.open("first");
    listen(&b, 1500);
    b.engine.navigate(TAB, gone);
    listen(&b, 3000);
    b.engine.navigate(TAB, &b.at("whole"));
    // The shell writes a visit down when loading ends, and must know by then.
    let (mut last, mut at_end) = (None, None);
    b.hear(Duration::from_secs(4), |ev| {
        match ev {
            EngineEvent::LoadError { url, .. } => last = Some(url),
            EngineEvent::LoadingState { loading: true, .. } => last = None,
            EngineEvent::LoadingState { loading: false, .. } if at_end.is_none() => at_end = Some(last.clone()),
            _ => {}
        }
        None::<()>
    });
    drop(b);
    let _ = std::fs::remove_dir_all(to);
    assert_eq!(last.as_deref(), Some(gone));
    assert_eq!(at_end.flatten().as_deref(), Some(gone));
}
