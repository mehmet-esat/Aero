//! The browser, built as `aero.dll`. `aero.exe` is CEF's `bootstrap.exe` under
//! our name (see `scripts/build.ps1`): it carries Chromium's sandbox, loads the
//! DLL named like itself and calls [`RunWinMain`].

mod adfilter;
mod app;
mod cli;
mod downloads;
mod extensions;
mod import;
mod home;
mod icons;
mod permissions;
mod secret;
mod settings;
mod site_icons;
mod settings_page;
mod smoke;
mod theme;
mod translate;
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

    if let Some(url) = &cli.smoke {
        return smoke::run(&profile, url, &sandbox);
    }

    if let Some(pid) = cli.restart_after {
        wait_for(pid);
    }
    let (engine, events) = match aero_engine::init(&profile, &extensions::folders(&profile), &sandbox) {
        Ok(v) => v,
        // The running Aero opens what we were given.
        Err(aero_engine::InitError::AlreadyRunning) => return 0,
        Err(aero_engine::InitError::Failed(e)) => {
            eprintln!("Aero başlatılamadı: {e}");
            return 2;
        }
    };
    extensions::tidy(&profile);
    let result = app::run(engine.clone(), events, profile, cli.open_urls, cli.open);
    if app::RESTART.load(std::sync::atomic::Ordering::Relaxed) {
        start_again(cli.profile, cli.test_window);
    }
    if engine.live_count() == 0 {
        engine.shutdown();
    } else {
        // CEF's shutdown would wait forever for a page that did not close.
        eprintln!("Aero: bir sayfa kapanmadı, süreç sonlandırılıyor");
        std::process::exit(0);
    }
    if let Err(e) = result {
        eprintln!("Aero penceresi hata verdi: {e}");
        return 1;
    }
    0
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
        eprintln!("Aero yeniden başlatılamadı: {e}");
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
