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
    assert!(!l.add("host"));
    assert!(l.add("localhost:8080"));
    assert!(l.has("http://localhost:3000/a"));
    l.remove("http://localhost");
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
fn the_second_engine_can_have_all_but_a_few() {
    let l = CompatSites::all_but(&list("example.com"));
    assert!(l.is_all() && !CompatSites::default().is_all());
    assert!(l.has("https://www.youtube.com/") && l.has("file:///C:/a.html") && l.has("chrome-extension://abc/options.html"));
    assert!(!l.has("https://www.example.com/x") && !l.has("chrome://settings/clearBrowserData"));
    assert!(changes_engine(&l, true, "https://www.youtube.com/", "https://example.com/", false));
    assert!(changes_engine(&l, false, "chrome://password-manager/passwords", "https://www.youtube.com/", false));
    assert!(!changes_engine(&l, true, "https://a.example/", "https://b.example/", false));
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

#[test]
fn known_sites_need_no_finding_and_can_be_taken_out() {
    let all = CompatSites::default().with_known(&list("twitch.tv"));
    assert!(all.has("https://kick.com/someone") && all.has("https://www.netflix.com/"));
    assert!(!all.has("https://www.twitch.tv/someone"));
    // Every one is a site as `add` understands it.
    assert_eq!(list("").with_known(&list("")).to_text(), KNOWN.join(","));
}

#[test]
fn a_stream_tells_its_formats() {
    let hls = |c: &str| format!("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"{c}\",RESOLUTION=1x1\na.m3u8\n");
    assert!(only_missing_formats(&hls("avc1.64002A,mp4a.40.2")));
    assert!(!only_missing_formats(&(hls("avc1.64002A,mp4a.40.2") + &hls("vp09.00.10.08,opus"))));
    // A picture without sound does not play, either.
    assert!(only_missing_formats(&hls("av01.0.05M.08,mp4a.40.2")));
    assert!(!only_missing_formats(&hls("av01.0.05M.08,mp4a.40.34")));
    assert!(only_missing_formats(r#"<Representation codecs='avc1.4d401f'/>"#));
    // No names: the parts tell.
    assert!(only_missing_formats("#EXTM3U\r\n#EXTINF:2,\r\nlive/a.ts?t=1\r\n#EXTINF:2,\r\nb.ts\r\n"));
    assert!(!only_missing_formats("#EXTM3U\n#EXTINF:2,\na.mp3\n"));
    assert!(!only_missing_formats("#EXTM3U\n#EXT-X-MAP:URI=\"i.mp4\"\n#EXTINF:2,\na.m4s\n"));
    assert!(!only_missing_formats("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n720.m3u8\n"));
    assert!(!only_missing_formats("#EXTM3U\n#EXTINF:2,\n"));
    assert!(!only_missing_formats("codecs="));
}
