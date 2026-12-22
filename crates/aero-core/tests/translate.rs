use aero_core::translate::{google_original, google_page};

#[test]
fn google_there_and_back() {
    let page = "https://www.rust-lang.org/learn?a=1&b=x%20y#top";
    let asked = google_page(page, "tr").unwrap();
    assert!(asked.starts_with("https://translate.google.com/translate?sl=auto&tl=tr"), "{asked}");
    assert_eq!(google_original(&asked).as_deref(), Some(page));
    assert_eq!(google_page("aero://settings", "tr"), None);
}

#[test]
fn proxy_address_names_the_original() {
    let of = |u| google_original(u);
    assert_eq!(
        of("https://www-rust--lang-org.translate.goog/learn?_x_tr_sl=auto&_x_tr_tl=tr&_x_tr_hl=tr").as_deref(),
        Some("https://www.rust-lang.org/learn")
    );
    assert_eq!(
        of("https://a-test.translate.goog/s?q=1&_x_tr_tl=tr&_x_tr_sch=http").as_deref(),
        Some("http://a.test/s?q=1")
    );
    assert_eq!(of("https://www.rust-lang.org/"), None);
}
