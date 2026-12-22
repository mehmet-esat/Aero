use aero_core::permission::{Permission::*, *};

#[test]
fn only_the_visible_page_keeps_answers() {
    assert!(is_own_request("https://meet.test/", "https://meet.test/oda?x=1"));
    assert!(!is_own_request("https://meet.test/", "https://kotu.test/"));
    assert!(!is_own_request("https://meet.test/", "http://meet.test/"));
    assert!(!is_own_request("https://meet.test/", "https://meet.test:8443/"));
    assert!(!is_own_request("null", "about:blank"));
}

#[test]
fn saved_answers() {
    let both = [Camera, Microphone];
    assert_eq!(settled(&both, |_| Some(true)), Some(true));
    assert_eq!(settled(&both, |k| (k == Camera).then_some(true)), None);
    assert_eq!(settled(&both, |k| (k == Camera).then_some(false)), Some(false));
    assert_eq!(settled(&both, |k| Some(k == Camera)), Some(false));
    assert_eq!(settled(&[], |_| Some(true)), None);
}

#[test]
fn keys_roundtrip() {
    for p in Permission::ALL {
        assert_eq!(Permission::from_key(p.key()), Some(p));
    }
    assert_eq!(Permission::from_key("usb"), None);
}
