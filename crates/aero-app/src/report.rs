//! When something goes wrong. An error in our own code is written to a file in the
//! profile; nothing is ever sent. The user can open a form on GitHub, which comes with
//! the versions and the place in the code, and with nothing about the pages.

use aero_core::lang::{tr, tr_with};
use std::panic::PanicHookInfo;
use std::path::Path;
use std::sync::OnceLock;
use url::Url;

const FORM: &str = "https://github.com/mehmet-esat/Aero-Releases/issues/new";
const FILE: &str = "crash.txt";
/// The one the user is being told about.
const SEEN: &str = "crash-last.txt";
/// Where in the code the run before this one ended, if it ended with an error.
static LAST: OnceLock<String> = OnceLock::new();

/// Looks for an error of the last run, and writes down one of this run.
pub fn watch(profile: &Path) {
    let (file, seen) = (profile.join(FILE), profile.join(SEEN));
    if std::fs::rename(&file, &seen).is_ok() {
        let text = std::fs::read_to_string(&seen).unwrap_or_default();
        let _ = LAST.set(text.lines().next().unwrap_or_default().to_string());
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |error: &PanicHookInfo| {
        let at = error.location().map(|l| place(l.file(), l.line())).unwrap_or_default();
        let _ = std::fs::write(&file, format!("{at}\n{}\n{error}\n", versions()));
        usual(error);
    }));
}

pub fn crashed() -> bool {
    LAST.get().is_some()
}

/// Aero and the engines it can use, with their versions.
pub fn engines() -> String {
    let web = aero_webview::version().and_then(|v| Some(format!(" · WebView2 {}", v.split('.').next()?)));
    format!("Aero {} · Chromium {}{}", env!("CARGO_PKG_VERSION"), aero_engine::CHROMIUM, web.unwrap_or_default())
}

/// The end of the path is enough to find the line, and holds no name of an account.
fn place(file: &str, line: u32) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    format!("{}:{line}", parts[parts.len().saturating_sub(3)..].join("/"))
}

fn versions() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    // SAFETY: a structure of numbers, whose size is passed in it as Windows wants it.
    let windows = unsafe {
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        RtlGetVersion(&mut v);
        format!("{}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
    };
    format!("{} · Windows {windows}", engines())
}

/// The form for telling us, filled in as far as we can.
pub fn form() -> String {
    form_with(&versions(), LAST.get().map(String::as_str))
}

fn form_with(versions: &str, last: Option<&str>) -> String {
    let (what, how) = (tr("What happened?"), tr("What were you doing?"));
    let mut body = format!("**{what}**\n\n\n**{how}**\n\n\n---\n{versions}\n");
    if let Some(at) = last.filter(|at| !at.is_empty()) {
        body = body + &tr_with("Place of the error: `{0}`", &[&at]) + "\n";
    }
    Url::parse_with_params(FORM, [("body", body)]).map_or(FORM.into(), String::from)
}

/// The address of a text that the installer puts beside Aero.
pub fn text_beside(name: &str) -> Option<String> {
    let file = std::env::current_exe().ok()?.with_file_name(name);
    file.exists().then(|| Url::from_file_path(&file).ok().map(String::from))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_in_the_code_names_nobody() {
        let file = r"C:\Users\somebody\.cargo\registry\src\index\iced_core-0.14.0\src\text.rs";
        assert_eq!(place(file, 12), "iced_core-0.14.0/src/text.rs:12");
        assert_eq!(place("src/a.rs", 3), "src/a.rs:3");
    }

    #[test]
    fn the_form_is_filled_in() {
        let filled = Url::parse(&form_with("Aero 1.0.0", Some("src/a.rs:3"))).unwrap();
        let body = filled.query_pairs().next().unwrap().1.into_owned();
        assert!(body.contains("Aero 1.0.0\n") && body.contains("`src/a.rs:3`"), "{body}");
        assert!(!form_with("Aero 1.0.0", None).contains("src"));
        assert!(versions().contains("Windows 10.0."), "{}", versions());
    }
}
