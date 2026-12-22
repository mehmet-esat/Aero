use aero_adblock::{Blocker, Fetched, LISTS, refresh};
use aero_core::filter::{RequestFilter, ResourceKind};
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;

const PAGE: &str = "https://news.test/";

fn mini() -> Blocker {
    Blocker::from_lists([include_str!("fixtures/mini.txt")])
}

#[test]
fn blocks_listed_domain_script() {
    assert!(mini().should_block("https://ads.example.com/a.js", PAGE, ResourceKind::Script));
}

#[test]
fn allows_exception_rule() {
    assert!(!mini().should_block("https://ads.example.com/ok.js", PAGE, ResourceKind::Script));
}

#[test]
fn allows_unlisted() {
    assert!(!mini().should_block("https://example.com/", PAGE, ResourceKind::Document));
    assert!(!mini().should_block("data:text/plain,ads.example.com", PAGE, ResourceKind::Image));
    assert!(!mini().should_block("not a url", PAGE, ResourceKind::Other));
}

#[test]
fn third_party_rule_spares_the_site_itself() {
    let b = mini();
    assert!(b.should_block("https://tracker.test/t.js", PAGE, ResourceKind::Script));
    assert!(!b.should_block("https://tracker.test/t.js", "https://www.tracker.test/", ResourceKind::Script));
}

#[test]
fn page_rules_hide_the_sites_selectors() {
    let b = mini();
    let css = b.page_rules(PAGE, PAGE).css;
    assert!(css.contains(".ad-banner{display:none!important}"), "{css}");
    assert!(!b.page_rules("https://other.test/", PAGE).css.contains(".ad-banner"));
    assert_eq!(b.page_rules("about:blank", PAGE), Default::default());
}

#[test]
fn generic_rules_are_found_by_class_and_id() {
    let b = Blocker::from_lists(["##.sponsored-box\n###ad-top\nshop.test#@#.sponsored-box"]);
    assert!(b.page_rules(PAGE, PAGE).generic);
    let mut found = b.hide(PAGE, PAGE, &["menu", "sponsored-box"], &["ad-top"]);
    found.sort();
    assert_eq!(found, ["#ad-top", ".sponsored-box"]);
    assert!(b.hide("https://shop.test/", PAGE, &["sponsored-box"], &[]).is_empty());
}

#[test]
fn youtube_gets_its_script() {
    let script = |u: &str| mini().page_rules(u, u).script;
    assert!(script("https://www.youtube.com/watch?v=x").contains("adPlacements"));
    assert!(script("https://www.youtube-nocookie.com/embed/x").contains("adPlacements"));
    for other in ["https://notyoutube.com/", "https://studio.youtube.com/", "https://news.test/?youtube.com"] {
        assert!(script(other).is_empty(), "{other}");
    }
}

#[test]
fn serialize_roundtrip_same_decisions() {
    let b = Blocker::deserialize(&mini().serialize()).unwrap();
    assert!(b.should_block("https://ads.example.com/a.js", PAGE, ResourceKind::Script));
    assert!(!b.should_block("https://ads.example.com/ok.js", PAGE, ResourceKind::Script));
    assert!(Blocker::deserialize(b"garbage").is_none());
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("aero-adblock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn new(text: &str) -> Result<Fetched, String> {
    Ok(Fetched::New { text: text.into(), etag: Some("\"v1\"".into()) })
}

#[test]
fn refresh_downloads_once_then_revalidates_with_etag() {
    let dir = temp("etag");
    assert!(refresh(&dir, Duration::from_secs(60), &|_, _| new("[Adblock]\n||a.test^")));
    // Fresh lists are not requested at all.
    assert!(!refresh(&dir, Duration::from_secs(60), &|_, _| panic!("should not download")));
    let etags = RefCell::new(Vec::new());
    assert!(!refresh(&dir, Duration::ZERO, &|_, e| {
        etags.borrow_mut().push(e.map(str::to_string));
        Ok(Fetched::NotModified)
    }));
    assert_eq!(etags.into_inner(), [Some("\"v1\"".to_string()), Some("\"v1\"".to_string())]);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn failed_or_bogus_download_keeps_the_old_list() {
    let dir = temp("keep");
    refresh(&dir, Duration::ZERO, &|_, _| new("[Adblock]\nold"));
    assert!(!refresh(&dir, Duration::ZERO, &|_, _| Err("offline".into())));
    assert!(!refresh(&dir, Duration::ZERO, &|_, _| new("<html>Please sign in</html>")));
    assert_eq!(std::fs::read_to_string(dir.join(LISTS[0].0)).unwrap(), "[Adblock]\nold");
    std::fs::remove_dir_all(&dir).unwrap();
}
