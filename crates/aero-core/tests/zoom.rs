use aero_core::zoom::{Zoom, zoom_level, zoom_step};

#[test]
fn steps_up_down_and_back() {
    assert_eq!(zoom_step(100, Zoom::In), 110);
    assert_eq!(zoom_step(100, Zoom::Out), 90);
    assert_eq!(zoom_step(175, Zoom::Reset), 100);
    assert_eq!(zoom_step(105, Zoom::In), 110);
}

#[test]
fn stops_at_the_ends() {
    assert_eq!(zoom_step(500, Zoom::In), 500);
    assert_eq!(zoom_step(25, Zoom::Out), 25);
}

#[test]
fn level_is_chromiums_scale() {
    assert_eq!(zoom_level(100), 0.0);
    assert!((zoom_level(120) - 1.0).abs() < 1e-9);
    assert!(zoom_level(50) < 0.0);
    assert_eq!(zoom_level(0), zoom_level(25));
}
