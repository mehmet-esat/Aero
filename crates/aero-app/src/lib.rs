//! The browser, built as `aero.dll`. `aero.exe` is CEF's `bootstrap.exe` under
//! our name (see `scripts/build.ps1`): it carries Chromium's sandbox, loads the
//! DLL named like itself and calls [`RunWinMain`].

mod adfilter;
mod anim;
mod app;
mod cli;
mod downloads;
mod extensions;
mod frame;
mod import;
mod home;
mod icons;
mod permissions;
mod report;
mod secret;
mod settings;
mod setup;
mod site_icons;
mod settings_page;
mod smoke;
mod split;
mod strip;
mod sync;
mod theme;
mod translate;
mod update;
mod view;
mod wallpaper;

use cli::Cli;
use std::ffi::c_void;

/// Called by `aero.exe` in every process: the browser and Chromium's helpers.
///
/// # Safety
/// `sandbox_info` must be the pointer the bootstrap passed in.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn RunWinMain(
    _instance: *mut c_void,
    _command_line: *mut u16,
    _show: i32,
    sandbox_info: *mut c_void,
    _version: *mut c_void,
) -> i32 {
    // SAFETY: passed on from the bootstrap.
    let sandbox = unsafe { aero_engine::Sandbox::from_bootstrap(sandbox_info) };
    run(sandbox)
}

fn run(sandbox: aero_engine::Sandbox) -> i32 {
    if let Some(code) = aero_engine::run_subprocess_if_needed(&sandbox) {
        return code;
    }
    let cli = Cli::from_env();
    let profile = cli.profile.clone().unwrap_or_else(cli::default_profile);

    aero_core::lang::set(settings::language(&profile));
    if let Some(url) = &cli.smoke {
        return smoke::run(&profile, url, &sandbox);
    }

    if let Some(pid) = cli.restart_after {
        wait_for(pid);
    }
    if !cli.private {
        report::watch(&profile);
    }
    let private = profile.join("private");
    // Left behind by one that did not end properly.
    remove_private(&private, 1);
    let started = if cli.private {
        aero_engine::init(&private, &[], true, &sandbox)
    } else {
        extensions::prepare(&profile);
        aero_engine::init(&profile, &extensions::folders(&profile), false, &sandbox)
    };
    let (engine, events) = match started {
        Ok(v) => v,
        // The running Aero opens what we were given.
        Err(aero_engine::InitError::AlreadyRunning) => return 0,
        Err(aero_engine::InitError::Failed(e)) => {
            eprintln!("Aero could not start: {e}");
            return 2;
        }
    };
    if !cli.private {
        extensions::tidy(&profile);
    }
    let result = app::windows::run(engine.clone(), events, profile, cli.private, cli.open_urls, cli.open);
    let installer = app::INSTALL.lock().unwrap().take();
    if let Some(installer) = installer {
        update::install(&installer);
    } else if app::RESTART.load(std::sync::atomic::Ordering::Relaxed) {
        start_again(cli.profile, cli.test_window);
    }
    if engine.live_count() == 0 {
        engine.shutdown();
        if cli.private {
            remove_private(&private, 20);
        }
    } else {
        // CEF's shutdown would wait forever for a page that did not close.
        eprintln!("Aero: a page did not close, ending the process");
        std::process::exit(0);
    }
    if let Err(e) = result {
        eprintln!("Aero window: {e}");
        return 1;
    }
    0
}

/// Deletes what a private window left on the disk: Chromium's lists and logs, no
/// pages. While one is open the folder is in use, cannot be renamed and stays.
/// Chromium's processes take a moment to end, so it can take several tries.
fn remove_private(dir: &std::path::Path, tries: u32) {
    let old = dir.with_extension("old");
    for left in (0..tries).rev() {
        let _ = std::fs::remove_dir_all(&old);
        if !dir.exists() || std::fs::rename(dir, &old).is_ok() {
            break;
        }
        if left > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let _ = std::fs::remove_dir_all(&old);
}

/// Starts another Aero, which waits until this one has ended.
fn start_again(profile: Option<std::path::PathBuf>, test_window: Option<(i32, i32)>) {
    let Ok(exe) = std::env::current_exe() else { return };
    let mut next = std::process::Command::new(exe);
    next.arg("--restart-after").arg(std::process::id().to_string());
    if let Some(p) = profile {
        next.arg("--profile").arg(p);
    }
    if let Some((x, y)) = test_window {
        next.arg("--test-window").arg(format!("{x},{y}"));
    }
    if let Err(e) = next.spawn() {
        eprintln!("Aero could not start again: {e}");
    }
}

/// Waits for a process to end, ten seconds at most.
fn wait_for(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: plain Win32 calls; the handle is closed again.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, 10_000);
            CloseHandle(process);
        }
    }
}
