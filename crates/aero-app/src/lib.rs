//! The browser, built as `aero.dll`. `aero.exe` is CEF's `bootstrap.exe` under
//! our name (see `scripts/build.ps1`): it carries Chromium's sandbox, loads the
//! DLL named like itself and calls [`RunWinMain`].

mod adfilter;
mod anim;
mod app;
mod cli;
mod downloads;
mod engines;
mod extensions;
mod frame;
mod import;
mod home;
mod icons;
mod permissions;
mod report;
mod reveal;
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
    remove_private(&private);
    // Only one engine loads the extensions: the one that shows most pages.
    let web_main = settings::windows_engine(&profile) && aero_webview::version().is_some();
    let started = if cli.private {
        aero_engine::init(&private, &[], true, &sandbox)
    } else {
        extensions::prepare(&profile);
        let folders = if web_main { Vec::new() } else { extensions::folders(&profile) };
        aero_engine::init(&profile, &folders, false, &sandbox)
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
        if web_main {
            // CEF runs without them, so nothing has these files open.
            extensions::bring_settings(&profile);
        }
    }
    let web = aero_webview::Options {
        folder: if cli.private { private.join("webview") } else { profile.join("webview") },
        private: cli.private,
        language: aero_core::lang::current().chromium.into(),
        extensions: (web_main && !cli.private).then(|| extensions::to_load(&profile)),
        never_focus: &aero_engine::NEVER_FOCUS,
    };
    let (engine, events) = engines::Engines::join(engine, events, web, web_main);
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
            // WebView2's part in this process keeps a handle there: the folder cannot be
            // renamed, but it can be deleted. It is ours, no other window uses it now.
            for _ in 0..20 {
                if std::fs::remove_dir_all(&private).is_ok() || !private.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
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
fn remove_private(dir: &std::path::Path) {
    let old = dir.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    if dir.exists() && std::fs::rename(dir, &old).is_ok() {
        let _ = std::fs::remove_dir_all(&old);
    }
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
