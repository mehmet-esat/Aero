use aero_core::omnibox::{Resolved, resolve};

const G: &str = "https://www.google.com/search?q={q}";

fn url(s: &str) -> Option<Resolved> {
    Some(Resolved::Url(s.to_string()))
}
fn search(q: &str) -> Option<Resolved> {
    Some(Resolved::Search(format!("https://www.google.com/search?q={q}")))
}

#[test]
fn bare_domain_gets_https() {
    assert_eq!(resolve("example.com", G), url("https://example.com/"));
}

#[test]
fn domain_with_path_keeps_path() {
    assert_eq!(resolve("example.com/a?b=1", G), url("https://example.com/a?b=1"));
}

#[test]
fn full_url_is_kept() {
    assert_eq!(
        resolve("https://rust-lang.org/learn", G),
        url("https://rust-lang.org/learn")
    );
}

#[test]
fn localhost_with_port_gets_http() {
    assert_eq!(resolve("localhost:5173", G), url("http://localhost:5173/"));
}

#[test]
fn ipv4_gets_http() {
    assert_eq!(resolve("192.168.1.1", G), url("http://192.168.1.1/"));
}

#[test]
fn words_become_search() {
    assert_eq!(
        resolve("rust ownership nedir", G),
        search("rust+ownership+nedir")
    );
}

#[test]
fn unknown_tld_is_search() {
    assert_eq!(resolve("dosya.txt", G), search("dosya.txt"));
}

#[test]
fn single_word_is_search() {
    assert_eq!(resolve("rust", G), search("rust"));
}

#[test]
fn turkish_domain_is_punycoded() {
    match resolve("türkçe.com", G) {
        Some(Resolved::Url(u)) => assert!(u.starts_with("https://xn--"), "{u}"),
        other => panic!("expected Url, got {other:?}"),
    }
}

#[test]
fn windows_path_becomes_file_url() {
    assert_eq!(
        resolve("C:\\Users\\a\\x.html", G),
        url("file:///C:/Users/a/x.html")
    );
}

#[test]
fn internal_and_about_schemes_are_kept() {
    assert_eq!(resolve("about:blank", G), url("about:blank"));
    assert_eq!(resolve("aero://settings", G), url("aero://settings"));
}

#[test]
fn blank_input_is_none() {
    assert_eq!(resolve("   ", G), None);
    assert_eq!(resolve("", G), None);
}

#[test]
fn multi_line_paste_is_joined() {
    assert_eq!(
        resolve("satır bir\r\n  satır iki\n", G),
        search("sat%C4%B1r+bir+sat%C4%B1r+iki")
    );
}

#[test]
fn plus_signs_are_escaped() {
    assert_eq!(resolve("c++ ref", G), search("c%2B%2B+ref"));
}

#[test]
fn surrounding_spaces_are_trimmed() {
    assert_eq!(resolve("  example.com  ", G), url("https://example.com/"));
}

#[test]
fn custom_template_is_used() {
    assert_eq!(
        resolve("merhaba", "https://duckduckgo.com/?q={q}"),
        Some(Resolved::Search("https://duckduckgo.com/?q=merhaba".into()))
    );
}
