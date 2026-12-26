use aero_core::compat::*;

fn list(text: &str) -> CompatSites {
    CompatSites::from_text(text)
}

#[test]
fn a_site_brings_all_below_it() {
    let l = CompatSites::default();
    assert!(l.has("https://www.netflix.com/browse"));
    assert!(l.has("https://open.spotify.com/track/1"));
    assert!(!l.has("https://notnetflix.com/"));
    assert!(!l.has("https://netflix.com.evil.example/"));
    assert!(!l.has("https://example.com/?u=netflix.com"));
    assert!(!l.has("aero:settings"));
}

#[test]
fn the_list_survives_being_saved() {
    let mut l = CompatSites::default();
    assert!(l.add(" https://www.Example.com/watch?v=1 "));
    assert!(!l.add("example.com"));
    assert!(!l.add("no host"));
    assert!(!l.add(""));
    assert!(!l.add("localhost"));
    assert_eq!(l.to_text(), "example.com,instagram.com,netflix.com,spotify.com");
    assert_eq!(list(&l.to_text()), l);
    assert_eq!(list("").iter().count(), 0);
}

#[test]
fn removing_a_page_removes_what_put_it_there() {
    let mut l = CompatSites::default();
    l.remove("https://open.spotify.com/");
    assert_eq!(l.to_text(), "instagram.com,netflix.com");
}

#[test]
fn links_change_the_engine_both_ways() {
    let l = CompatSites::default();
    let (g, i) = ("https://www.google.com/search?q=x", "https://www.instagram.com/p/1/");
    assert!(changes_engine(&l, false, g, i, false));
    assert!(changes_engine(&l, true, i, "https://example.com/", false));
    assert!(!changes_engine(&l, false, g, "https://example.com/", false));
    assert!(!changes_engine(&l, true, i, "https://www.netflix.com/", false));
    assert!(!changes_engine(&l, true, i, "about:blank", false));
    assert!(!changes_engine(&l, false, g, i, true));
}

#[test]
fn signing_in_stays_where_it_began() {
    let l = CompatSites::default();
    let google = "https://accounts.google.com/o/oauth2/v2/auth?client_id=1";
    let step = "https://www.google.com/signin/continue";
    assert!(!changes_engine(&l, true, "https://accounts.spotify.com/login", google, false));
    // Whatever Google opens in between, too.
    assert!(!changes_engine(&l, true, google, "https://myaccount.google.com/x", false));
    assert!(!changes_engine(&l, true, step, "https://example.com/", false));
    // Another site signs in with Instagram.
    let there = "https://www.instagram.com/oauth/authorize?redirect_uri=https://shop.example/";
    assert!(!changes_engine(&l, false, "https://shop.example/", there, false));
}
