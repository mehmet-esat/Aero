//! Aero's own command-line switches. CEF adds its own (`--type=...`) to the
//! sub-processes it starts; anything unknown here is ignored.

use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    pub profile: Option<PathBuf>,
    pub smoke: Option<String>,
    pub open_urls: Vec<String>,
}

impl Cli {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Cli {
        let mut cli = Cli::default();
        let mut it = args.into_iter().peekable();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--profile" => cli.profile = it.next().map(PathBuf::from),
                "--smoke" => cli.smoke = it.next(),
                "--open-urls" => {
                    while let Some(u) = it.next_if(|n| !n.starts_with("--")) {
                        cli.open_urls.push(u);
                    }
                }
                _ => {}
            }
        }
        cli
    }
}

/// `%LOCALAPPDATA%\Aero\Profile`.
pub fn default_profile() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Aero").join("Profile")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[&str]) -> Cli {
        Cli::parse(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_profile_and_smoke() {
        let c = p(&["--profile", "C:\\t", "--smoke", "https://example.com"]);
        assert_eq!(c.profile, Some(PathBuf::from("C:\\t")));
        assert_eq!(c.smoke.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn open_urls_stops_at_next_switch() {
        let c = p(&["--open-urls", "a.com", "b.com", "--profile", "x"]);
        assert_eq!(c.open_urls, vec!["a.com", "b.com"]);
        assert_eq!(c.profile, Some(PathBuf::from("x")));
    }

    #[test]
    fn ignores_unknown_switches() {
        assert_eq!(p(&["--type=renderer", "--lang=tr"]), Cli::default());
    }
}
