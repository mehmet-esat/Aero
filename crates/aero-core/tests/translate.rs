use aero_core::translate::google_original;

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
    assert_eq!(
        of("https://translate.google.com/translate?sl=auto&tl=tr&u=https%3A%2F%2Fwww.rust-lang.org%2Flearn%3Fa%3D1").as_deref(),
        Some("https://www.rust-lang.org/learn?a=1")
    );
    assert_eq!(of("https://www.rust-lang.org/"), None);
}
