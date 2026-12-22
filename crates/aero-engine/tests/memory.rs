use aero_engine::process_tree_private_bytes;
use std::process::{Command, Stdio};

#[test]
fn tree_includes_child_process() {
    let me = std::process::id();
    let alone = process_tree_private_bytes(me);
    assert!(alone > 0);
    let mut child = Command::new("ping").args(["-n", "3", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (tree, only_child) = (process_tree_private_bytes(me), process_tree_private_bytes(child.id()));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(only_child > 0);
    // Half, because our own size moves a little between the two readings.
    assert!(tree > alone + only_child / 2, "{tree} vs {alone} + {only_child}");
}

#[test]
fn unknown_process_counts_as_zero() {
    assert_eq!(process_tree_private_bytes(u32::MAX), 0);
}
