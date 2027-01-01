//! The icons a page names are read whole, not at the 16 pixels WebView2 gives.

mod common;

use aero_core::engine::{Engine, EngineEvent};
use common::{Browser, TAB, page};
use std::time::Duration;

const ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9"/></svg>"#;

fn answer(path: &str) -> Option<String> {
    match path {
        "/a" => page("<link rel='Shortcut Icon' href='/icon.svg'><link rel=stylesheet href='/no.css'><title>a</title>"),
        "/icon.svg" => Some(format!("HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\n\r\n{ICON}", ICON.len())),
        _ => Some("HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\nno".into()),
    }
}

#[test]
fn icons_a_page_names_are_read() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("a");
    b.engine.set_visible(TAB, true);
    let links = b.hear(Duration::from_secs(20), |ev| match ev {
        EngineEvent::IconLinks { page, links, .. } => Some((page, links)),
        _ => None,
    });
    let (of, links) = links.expect("no links");
    assert!(of == b.at("a") && links.contains("/icon.svg") && !links.contains("no.css"), "{of} {links}");
    // One that is not there does not stop the next.
    b.engine.read_icons(TAB, of.clone(), vec![b.at("gone.png"), b.at("icon.svg")]);
    let file = b.hear(Duration::from_secs(20), |ev| match ev {
        EngineEvent::IconFile { page, file, .. } => Some((page, file)),
        _ => None,
    });
    assert_eq!(file, Some((of, ICON.as_bytes().to_vec())));
}

/// `cargo test -p aero-webview --test icons -- --ignored --nocapture`
#[test]
#[ignore = "opens sites on the internet"]
fn icons_of_real_sites() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("a");
    b.engine.set_muted(TAB, true);
    b.engine.set_visible(TAB, true);
    for url in ["https://www.udemy.com/", "https://kick.com/", "https://steamrip.com/", "https://dribbble.com/", "https://play.google.com/store", "https://www.instagram.com/"] {
        b.engine.navigate(TAB, url);
        let host = url.trim_start_matches("https://").trim_end_matches('/').split('/').next().unwrap();
        let links = b.hear(Duration::from_secs(9), |ev| match ev {
            EngineEvent::IconLinks { page, links, .. } if page.contains(host) => Some((page, links)),
            _ => None,
        });
        let Some((of, links)) = links else {
            println!("{host}: no links");
            continue;
        };
        println!("{host}: {links}");
        let urls = links.split("href=\"").skip(1).filter_map(|l| l.split('"').next()).map(|u| u.replace("&amp;", "&"));
        let urls: Vec<String> = urls.map(|u| if u.starts_with("//") { format!("https:{u}") } else if u.starts_with('/') { format!("https://{host}{u}") } else { u }).collect();
        b.engine.read_icons(TAB, of, urls);
        b.hear(Duration::from_secs(2), |ev| {
            if let EngineEvent::IconFile { file, .. } = ev {
                println!("   {} bytes, {:?}", file.len(), String::from_utf8_lossy(&file[..file.len().min(4)]));
            }
            None::<()>
        });
    }
}
