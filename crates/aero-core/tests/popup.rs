use aero_core::engine::PopupKind;
use aero_core::popup::{Disposition, PopupRequest, classify_popup};

fn req(user_gesture: bool, disposition: Disposition, size: Option<(i32, i32)>) -> PopupRequest {
    PopupRequest { user_gesture, disposition, size, blank: false }
}

#[test]
fn target_blank_click_opens_foreground_tab() {
    let k = classify_popup(req(true, Disposition::NewForegroundTab, None));
    assert_eq!(k, PopupKind::Tab { foreground: true });
}

#[test]
fn middle_or_ctrl_click_opens_background_tab() {
    let k = classify_popup(req(true, Disposition::NewBackgroundTab, None));
    assert_eq!(k, PopupKind::Tab { foreground: false });
}

#[test]
fn sized_window_open_stays_a_window() {
    let k = classify_popup(req(true, Disposition::NewPopup, Some((500, 600))));
    assert_eq!(k, PopupKind::Window { w: 500, h: 600 });
    // `window.open(url, name, "popup")` gives no size but still wants a window.
    assert!(matches!(classify_popup(req(true, Disposition::NewPopup, None)), PopupKind::Window { .. }));
}

#[test]
fn popup_without_user_gesture_is_a_background_tab() {
    for d in [Disposition::NewPopup, Disposition::NewForegroundTab, Disposition::NewWindow] {
        let k = classify_popup(req(false, d, Some((300, 300))));
        assert_eq!(k, PopupKind::Tab { foreground: false });
    }
}

#[test]
fn blank_window_the_page_fills_later_keeps_its_opener() {
    // `w = window.open(''); w.location = ...`: cancelling it would hand the page null.
    let r = PopupRequest { blank: true, ..req(true, Disposition::NewForegroundTab, None) };
    assert!(matches!(classify_popup(r), PopupKind::Window { .. }));
}
