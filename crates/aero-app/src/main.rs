#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adfilter;
mod app;
mod cli;
mod downloads;
mod icons;
mod permissions;
mod settings;
mod settings_page;
mod smoke;
mod theme;
mod view;

use cli::Cli;

fn main() {
    if let Some(code) = aero_engine::run_subprocess_if_needed() {
        std::process::exit(code);
    }
    let cli = Cli::parse(std::env::args().skip(1));
    let profile = cli.profile.clone().unwrap_or_else(cli::default_profile);

    if let Some(url) = &cli.smoke {
        std::process::exit(smoke::run(&profile, url));
    }

    let (engine, events) = match aero_engine::init(&profile) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Aero başlatılamadı: {e}");
            std::process::exit(2);
        }
    };
    let result = app::run(engine.clone(), events, profile, cli.open_urls);
    if engine.live_count() == 0 {
        engine.shutdown();
    } else {
        // CEF's shutdown would wait forever for a page that did not close.
        eprintln!("Aero: bir sayfa kapanmadı, süreç sonlandırılıyor");
        std::process::exit(0);
    }
    if let Err(e) = result {
        eprintln!("Aero penceresi hata verdi: {e}");
        std::process::exit(1);
    }
}
