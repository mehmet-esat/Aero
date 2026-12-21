mod cli;
mod smoke;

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
    eprintln!("UI not built yet; use --smoke <url>");
}
