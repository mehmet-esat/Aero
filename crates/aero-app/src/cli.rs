//! Aero's own command-line switches. CEF adds its own (`--type=...`) to the
//! sub-processes it starts; anything unknown here is ignored.

use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    pub profile: Option<PathBuf>,
    pub smoke: Option<String>,
    /// A private window: nothing of it stays after closing. See `Aero::private`.
    pub private: bool,
    /// Test switch: opens only these and leaves the saved session alone.
    pub open_urls: Vec<String>,
    /// Test switch: the window opens at this place (`x,y`) without coming to the
    /// front, and takes clicks sent as messages. See `app::test_window`.
    pub test_window: Option<(i32, i32)>,
    /// Aero restarts itself: wait for this process to end, then open the tabs
    /// it had.
    pub restart_after: Option<u32>,
    /// Addresses or files given by Windows or the user, opened as new tabs.
    pub open: Vec<String>,
}

impl Cli {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Cli {
        let mut cli = Cli::default();
        let mut it = args.into_iter().peekable();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--profile" => cli.profile = it.next().map(PathBuf::from),
                "--private" => cli.private = true,
                "--smoke" => cli.smoke = it.next(),
                "--test-window" => {
                    let at = it.next().unwrap_or_default();
                    cli.test_window = at.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                }
                "--restart-after" => cli.restart_after = it.next().and_then(|p| p.parse().ok()),
                "--open-urls" => {
                    while let Some(u) = it.next_if(|n| !n.starts_with("--")) {
                        cli.open_urls.push(u);
                    }
                }
                _ if !a.starts_with("--") => cli.open.push(a),
                _ => {}
            }
        }
        cli
    }

    /// Reads this process's command line. Windows starts the default browser
    /// with `--single-argument <address>`: all that follows is one address, so
    /// quotes or switches inside a link from another program mean nothing.
    /// Chromium reads the switch the same way.
    pub fn from_env() -> Cli {
        const SINGLE: &str = " --single-argument ";
        // SAFETY: Windows returns a NUL-terminated string that lives as long as the process.
        let line = unsafe {
            let p = windows_sys::Win32::System::Environment::GetCommandLineW();
            let len = (0..).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
        };
        let args = std::env::args().skip(1).take_while(|a| a != SINGLE.trim());
        let mut cli = Cli::parse(args);
        if let Some((_, address)) = line.split_once(SINGLE) {
            cli.open.push(address.trim().to_string());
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
    fn plain_arguments_are_opened() {
        let c = p(&["C:\\sayfa.html", "--profile", "x", "https://a.test"]);
        assert_eq!(c.open, ["C:\\sayfa.html", "https://a.test"]);
        assert!(c.open_urls.is_empty());
    }

    #[test]
    fn ignores_unknown_switches() {
        assert_eq!(p(&["--type=renderer", "--lang=tr"]), Cli::default());
        assert_eq!(p(&["--test-window", "-540,-2100"]).test_window, Some((-540, -2100)));
        assert_eq!(p(&["--test-window", "left"]).test_window, None);
    }
}
