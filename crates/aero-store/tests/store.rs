use aero_store::{SessionTab, Store};

fn urls(s: &Store, q: &str) -> Vec<String> {
    s.suggest(q, 6).unwrap().into_iter().map(|e| e.url).collect()
}

#[test]
fn suggest_matches_url_and_title_prefix_ranked_by_visits() {
    let s = Store::open_in_memory().unwrap();
    s.add_visit("https://www.github.com/", "GitHub", 1).unwrap();
    s.add_visit("https://news.ycombinator.com/", "Hacker News", 2).unwrap();
    s.add_visit("https://example.com/", "My github notes", 3).unwrap();
    s.add_visit("https://example.com/", "", 4).unwrap();
    assert_eq!(urls(&s, "git"), ["https://example.com/", "https://www.github.com/"]);
    assert_eq!(urls(&s, "https://www.git"), ["https://www.github.com/"]);
    // A later label of the host, and a later word of the title.
    assert_eq!(urls(&s, "ycomb"), ["https://news.ycombinator.com/"]);
    assert_eq!(urls(&s, "news"), ["https://news.ycombinator.com/"]);
    assert!(urls(&s, "  ").is_empty());
}

#[test]
fn suggest_ignores_case_and_turkish_i() {
    let s = Store::open_in_memory().unwrap();
    s.add_visit("https://a.test/", "İstanbul", 1).unwrap();
    s.add_visit("https://b.test/", "Işık Hızı", 1).unwrap();
    assert_eq!(urls(&s, "ist"), ["https://a.test/"]);
    assert_eq!(urls(&s, "İST"), ["https://a.test/"]);
    assert_eq!(urls(&s, "isik"), ["https://b.test/"]);
}

#[test]
fn wildcards_in_the_query_are_plain_text() {
    let s = Store::open_in_memory().unwrap();
    s.add_visit("https://a.test/", "Alpha", 1).unwrap();
    assert!(urls(&s, "%").is_empty());
    assert!(urls(&s, "_lpha").is_empty());
}

#[test]
fn set_title_only_touches_visited_pages() {
    let s = Store::open_in_memory().unwrap();
    s.set_title("https://a.test/", "Ghost").unwrap();
    assert!(urls(&s, "ghost").is_empty());
    s.add_visit("https://a.test/", "", 1).unwrap();
    s.set_title("https://a.test/", "Real").unwrap();
    assert_eq!(s.suggest("real", 6).unwrap()[0].visits, 1);
}

#[test]
fn session_roundtrip_preserves_order_and_flags() {
    let s = Store::open_in_memory().unwrap();
    let tab = |u: &str, pinned, active| SessionTab { url: u.into(), title: u.to_uppercase(), pinned, active };
    let tabs = [tab("b", true, false), tab("a", false, true), tab("c", false, false)];
    s.save_session(&[tab("old", false, true)]).unwrap();
    s.save_session(&tabs).unwrap();
    assert_eq!(s.load_session().unwrap(), tabs);
}

#[test]
fn schema_migrates_from_empty_file() {
    let dir = std::env::temp_dir().join(format!("aero-store-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("aero.db");
    std::fs::write(&path, b"").unwrap();
    {
        let s = Store::open(&path).unwrap();
        s.set_setting("k", "v").unwrap();
    }
    // Opening again must not run the schema a second time.
    let s = Store::open(&path).unwrap();
    assert_eq!(s.get_setting("k").unwrap().as_deref(), Some("v"));
    drop(s);
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    drop(db);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn clear_history_keeps_bookmarks() {
    let s = Store::open_in_memory().unwrap();
    s.add_visit("https://a.test/", "A", 1).unwrap();
    let id = s.add_bookmark("https://a.test/", "A").unwrap();
    assert_eq!(s.add_bookmark("https://a.test/", "A2").unwrap(), id);
    s.clear_history().unwrap();
    assert!(urls(&s, "a").is_empty());
    assert_eq!(s.bookmarks().unwrap()[0].title, "A2");
    s.remove_bookmark(id).unwrap();
    assert!(s.bookmarks().unwrap().is_empty());
}

#[test]
fn settings_by_prefix() {
    let s = Store::open_in_memory().unwrap();
    s.set_setting("adblock.disabled.a.test", "1").unwrap();
    s.set_setting("tabs.layout", "left").unwrap();
    assert_eq!(s.settings_with_prefix("adblock.disabled.").unwrap(), [("a.test".to_string(), "1".to_string())]);
    s.remove_setting("adblock.disabled.a.test").unwrap();
    assert!(s.settings_with_prefix("adblock.disabled.").unwrap().is_empty());
}

#[test]
fn recent_is_newest_first_and_forgets_single_pages() {
    let s = Store::open_in_memory().unwrap();
    s.add_visit("https://a.test/", "A", 1).unwrap();
    s.add_visit("https://b.test/", "B", 2).unwrap();
    s.add_visit("https://a.test/", "", 3).unwrap();
    let all: Vec<String> = s.recent(10).unwrap().into_iter().map(|e| e.title).collect();
    assert_eq!(all, ["A", "B"]);
    s.remove_visit("https://a.test/").unwrap();
    assert_eq!(s.recent(10).unwrap().len(), 1);
}

#[test]
fn takes_in_another_browsers_history_once() {
    let file = std::env::temp_dir().join(format!("aero-chromium-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, typed_count INTEGER,
                            last_visit_time INTEGER, hidden INTEGER);
         INSERT INTO urls VALUES (1, 'https://a.com/', 'Şirket', 7, 0, 13344473601000000, 0),
                                 (2, 'chrome://settings/', 'x', 3, 0, 13344473602000000, 0),
                                 (3, 'https://frame.com/', 'x', 3, 0, 13344473602000000, 1);",
    )
    .unwrap();
    drop(db);
    let history = aero_store::chromium_history(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!((history[0].visits, history[0].last_unix), (7, 1_700_000_001));

    let s = aero_store::Store::open_in_memory().unwrap();
    s.add_bookmark("https://a.com/", "Benim adım").unwrap();
    let marks = [("https://a.com/".to_string(), "A".to_string()), ("https://b.com/".to_string(), "B".to_string())];
    assert_eq!(s.import(&marks, &history).unwrap(), (1, 1));
    assert_eq!(s.import(&marks, &history).unwrap(), (0, 0));
    assert_eq!(s.bookmarks().unwrap()[0].title, "Benim adım");
    assert_eq!(s.suggest("sirket", 5).unwrap()[0].visits, 7);
}
