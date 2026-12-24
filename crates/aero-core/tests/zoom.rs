use aero_core::zoom::{Wheel, Zoom, zoom_level, zoom_step};

#[test]
fn steps_up_down_and_back() {
    assert_eq!(zoom_step(100, Zoom::In), 110);
    assert_eq!(zoom_step(100, Zoom::Out), 90);
    assert_eq!(zoom_step(175, Zoom::Reset), 100);
    assert_eq!(zoom_step(105, Zoom::In), 110);
}

#[test]
fn every_step_is_ten_points() {
    let mut p = 30;
    while p < 500 {
        assert_eq!(zoom_step(p, Zoom::In), p + 10);
        assert_eq!(zoom_step(p + 10, Zoom::Out), p);
        p += 10;
    }
}

/// Versions up to 0.3.1 stored Chrome's steps.
#[test]
fn old_values_go_to_the_next_ten() {
    assert_eq!(zoom_step(125, Zoom::In), 130);
    assert_eq!(zoom_step(125, Zoom::Out), 120);
    assert_eq!(zoom_step(33, Zoom::In), 40);
    assert_eq!(zoom_step(33, Zoom::Out), 30);
}

#[test]
fn stops_at_the_ends() {
    assert_eq!(zoom_step(500, Zoom::In), 500);
    assert_eq!(zoom_step(25, Zoom::Out), 25);
    assert_eq!(zoom_step(30, Zoom::Out), 25);
    assert_eq!(zoom_step(25, Zoom::In), 30);
}

#[test]
fn level_is_chromiums_scale() {
    assert_eq!(zoom_level(100), 0.0);
    assert!((zoom_level(120) - 1.0).abs() < 1e-9);
    assert!(zoom_level(50) < 0.0);
    assert_eq!(zoom_level(0), zoom_level(25));
}

fn turn(notches: &[f64]) -> Vec<i32> {
    let mut w = Wheel::default();
    notches.iter().map(|n| w.turn(*n)).collect()
}

#[test]
fn a_notch_is_a_step() {
    assert_eq!(turn(&[1.0, 1.0, -1.0, -1.0, 1.0]), [1, 1, -1, -1, 1]);
    // The page rounds what it reports.
    assert_eq!(turn(&[0.99; 40]), [1; 40]);
    assert_eq!(turn(&[1.01; 40]), [1; 40]);
}

#[test]
fn fine_wheels_step_once_a_notch() {
    for parts in [2, 4, 8] {
        let steps = turn(&vec![1.0 / parts as f64; parts * 5]);
        assert_eq!(steps.iter().sum::<i32>(), 5, "{parts} parts");
        assert!(steps.iter().all(|s| (0..=1).contains(s)));
    }
}

#[test]
fn turning_back_starts_anew() {
    // Half a notch up has made its step already; the way back is one step, not two.
    assert_eq!(turn(&[0.5, -1.0]), [1, -1]);
    assert_eq!(turn(&[0.4, -0.4, 0.4, -0.4]), [0; 4]);
}

#[test]
fn nonsense_from_a_page_does_nothing() {
    assert_eq!(turn(&[f64::NAN, f64::INFINITY, 0.0, 1.0]), [0, 0, 0, 1]);
}
