use aero_core::geometry::{PhysRect, logical_to_physical};

#[test]
fn logical_to_physical_rounds_at_150_percent() {
    // Position rounds down and size rounds up, so the page never leaves a gap.
    assert_eq!(
        logical_to_physical(0.0, 40.0, 800.5, 600.0, 1.5),
        PhysRect { x: 0, y: 60, w: 1201, h: 900 }
    );
}

#[test]
fn logical_to_physical_identity_at_100_percent() {
    assert_eq!(
        logical_to_physical(62.0, 98.0, 1024.0, 700.0, 1.0),
        PhysRect { x: 62, y: 98, w: 1024, h: 700 }
    );
}

#[test]
fn logical_to_physical_never_negative_size() {
    let r = logical_to_physical(0.0, 0.0, -5.0, -1.0, 1.25);
    assert_eq!((r.w, r.h), (0, 0));
}
