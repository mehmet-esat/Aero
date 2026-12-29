use aero_store::{Change, SessionGroup, SessionTab, Store};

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
    let tab = |u: &str, pinned, active| SessionTab { url: u.into(), title: u.to_uppercase(), pinned, active, ..Default::default() };
    let group = |id, name: &str| SessionGroup { id, name: name.into(), color: 3, collapsed: id == 7 };
    let mut tabs = [tab("b", true, false), tab("a", false, true), tab("c", false, false)];
    (tabs[1].group, tabs[2].group, tabs[1].share) = (Some(7), Some(7), Some(65));
    s.save_session(&[tab("old", false, true)], &[group(1, "eski")]).unwrap();
    s.save_session(&tabs, &[group(7, "İş")]).unwrap();
    assert_eq!(s.load_session().unwrap(), tabs);
    assert_eq!(s.load_groups().unwrap(), [group(7, "İş")]);
}

#[test]
fn a_file_of_an_older_aero_keeps_what_it_has() {
    let dir = std::env::temp_dir().join(format!("aero-store-old-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("aero.db");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/schema.sql")).unwrap();
    db.execute("INSERT INTO session (pos, url, title, pinned, active) VALUES (0, 'a', 'A', 1, 1)", []).unwrap();
    drop(db);
    let s = Store::open(&path).unwrap();
    let old = SessionTab { url: "a".into(), title: "A".into(), pinned: true, active: true, ..Default::default() };
    assert_eq!(s.load_session().unwrap(), [old]);
    assert!(s.load_groups().unwrap().is_empty());
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn change<'a>(all: &'a [Change], key: &str) -> &'a Change {
    all.iter().find(|c| c.key == key).unwrap()
}

/// Both take in what the other has.
fn meet(a: &Store, b: &Store) {
    let (of_a, of_b) = (a.changes().unwrap(), b.changes().unwrap());
    a.merge(&of_b).unwrap();
    b.merge(&of_a).unwrap();
}

/// So that two changes do not fall into the same millisecond.
fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

#[test]
fn changes_are_noted_and_only_real_ones() {
    let s = Store::open_in_memory().unwrap();
    s.set_setting("k", "1").unwrap();
    let id = s.add_bookmark("https://a.test/", "A").unwrap();
    let first = s.changes().unwrap();
    assert_eq!(change(&first, "k").value.as_deref(), Some("1"));
    assert!(change(&first, "k").at > 1_700_000_000_000);
    later();
    s.set_setting("k", "1").unwrap();
    s.add_bookmark("https://a.test/", "A").unwrap();
    s.import(&[("https://a.test/".into(), "other".into())], &[]).unwrap();
    assert_eq!(s.changes().unwrap(), first);
    s.remove_bookmark(id).unwrap();
    let gone = s.changes().unwrap();
    assert_eq!(change(&gone, "https://a.test/").value, None);
    assert!(change(&gone, "https://a.test/").at > change(&first, "https://a.test/").at);
    s.forget_removed().unwrap();
    assert_eq!(s.changes().unwrap().len(), 1);
}

#[test]
fn two_computers_end_up_with_the_same() {
    let (a, b) = (Store::open_in_memory().unwrap(), Store::open_in_memory().unwrap());
    a.add_bookmark("https://a.test/", "A").unwrap();
    b.add_bookmark("https://b.test/", "B").unwrap();
    a.set_setting("k", "of a").unwrap();
    later();
    b.set_setting("k", "of b").unwrap();
    meet(&a, &b);
    let same = |a: &Store, b: &Store| {
        assert_eq!(a.changes().unwrap(), b.changes().unwrap());
        let urls = |s: &Store| {
            let mut all: Vec<String> = s.bookmarks().unwrap().into_iter().map(|b| b.url).collect();
            all.sort();
            all
        };
        assert_eq!(urls(a), urls(b));
        urls(a)
    };
    assert_eq!(same(&a, &b), ["https://a.test/", "https://b.test/"]);
    assert_eq!(a.get_setting("k").unwrap().as_deref(), Some("of b"));

    // One removes, the other changes the title after that.
    later();
    let id = a.bookmarks().unwrap().iter().find(|b| b.url.contains("b.test")).unwrap().id;
    a.remove_bookmark(id).unwrap();
    meet(&a, &b);
    assert_eq!(same(&a, &b), ["https://a.test/"]);
    later();
    a.remove_setting("k").unwrap();
    later();
    b.add_bookmark("https://b.test/", "B again").unwrap();
    meet(&a, &b);
    assert_eq!(same(&a, &b).len(), 2);
    assert_eq!(b.get_setting("k").unwrap(), None);
    assert!(!a.merge(&b.changes().unwrap()).unwrap(), "nothing new");
}

#[test]
fn a_computer_that_joins_takes_the_settings_it_finds() {
    let (old, new) = (Store::open_in_memory().unwrap(), Store::open_in_memory().unwrap());
    old.set_setting("k", "chosen").unwrap();
    later();
    new.set_setting("k", "default").unwrap();
    new.yield_settings().unwrap();
    meet(&new, &old);
    assert_eq!(new.get_setting("k").unwrap().as_deref(), Some("chosen"));
    assert_eq!(old.get_setting("k").unwrap().as_deref(), Some("chosen"));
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
    assert_eq!(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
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

#[test]
fn reads_the_icons_of_another_browser() {
    let file = std::env::temp_dir().join(format!("aero-favicons-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute_batch(
        "CREATE TABLE icon_mapping (id INTEGER PRIMARY KEY, page_url TEXT, icon_id INTEGER);
         CREATE TABLE favicon_bitmaps (id INTEGER PRIMARY KEY, icon_id INTEGER, image_data BLOB, width INTEGER);
         INSERT INTO icon_mapping (page_url, icon_id) VALUES ('a/1', 1), ('a/2', 1), ('a/3', 2), ('b/1', 3), ('c/1', 1);
         INSERT INTO favicon_bitmaps (icon_id, image_data, width) VALUES
            (1, x'10', 16), (1, x'20', 32), (2, x'30', 64), (3, x'', 16), (1, NULL, 48);",
    )
    .unwrap();
    drop(db);
    let site = |url: &str| url.split_once('/').map(|(site, _)| site.to_string());
    let wanted = std::collections::HashSet::from(["a".to_string(), "b".to_string()]);
    // The icon most pages have, at its largest; b's was never loaded.
    assert_eq!(aero_store::chromium_icons(&file, &wanted, site).unwrap(), [("a".to_string(), vec![0x20])]);
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn a_damaged_file_is_put_aside_and_kept() {
    let folder = std::env::temp_dir().join(format!("aero-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("aero.db");
    for n in 1..=2 {
        let rubbish = [n; 5000];
        std::fs::write(&file, rubbish).unwrap();
        let (s, aside) = Store::open_or_renew(&file).unwrap();
        assert_eq!(std::fs::read(aside.expect("not put aside")).unwrap(), rubbish);
        s.add_visit("https://a.test/", "A", 1).unwrap();
        drop(s);
        // The new one lasts.
        let (s, aside) = Store::open_or_renew(&file).unwrap();
        assert_eq!((urls(&s, "a.test").len(), aside), (1, None));
    }
    std::fs::remove_dir_all(folder).unwrap();
}
