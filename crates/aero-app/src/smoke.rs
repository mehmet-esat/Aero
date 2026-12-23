//! `aero --smoke <url>`: load one page without UI, report, exit. Used to check
//! that CEF starts, loads and shuts down without leaving processes behind.

use aero_core::engine::EngineEvent;
use aero_core::ids::TabId;
use std::path::Path;
use std::time::{Duration, Instant};

pub fn run(profile: &Path, url: &str, sandbox: &aero_engine::Sandbox) -> i32 {
    let (engine, events) = match aero_engine::init(profile, &[], false, sandbox) {
        Ok(v) => v,
        Err(aero_engine::InitError::AlreadyRunning) => {
            eprintln!("error init: this profile is in use");
            return 2;
        }
        Err(aero_engine::InitError::Failed(e)) => {
            eprintln!("error init {e}");
            return 2;
        }
    };
    let start = Instant::now();
    engine.create_hidden_tab(TabId(1), url);

    let deadline = Duration::from_secs(15);
    let mut code = 1;
    while let Some(left) = deadline.checked_sub(start.elapsed()) {
        match events.recv_timeout(left) {
            Ok(EngineEvent::LoadEnd { http_status, .. }) => {
                println!("loaded {http_status} {}", start.elapsed().as_millis());
                code = 0;
                break;
            }
            Ok(EngineEvent::LoadError { code: c, text, .. }) => {
                println!("error {c} {text}");
                code = 1;
                break;
            }
            Ok(_) => {}
            Err(_) => {
                println!("timeout");
                break;
            }
        }
    }
    if !engine.close_all_and_wait(Duration::from_secs(5)) {
        eprintln!("warning: browsers still open at shutdown");
    }
    engine.shutdown();
    code
}
