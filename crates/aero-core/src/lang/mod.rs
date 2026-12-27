//! The languages of the interface. The code holds the English texts, `tr("New tab")`;
//! each language has a file with what they are in it. A text that a language does not
//! have shows in English. How to add one: docs/notes/languages.md.

mod de;
mod en;
mod es;
mod fr;
mod ru;
mod tr;

use std::collections::HashMap;
use std::fmt::{Debug, Display, Formatter, Result, Write};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Language {
    /// What is stored, and what translators and Wikipedia call it.
    pub code: &'static str,
    /// Its own name.
    pub name: &'static str,
    /// For the instructions of a language model.
    pub english: &'static str,
    /// Of Chromium's own dialogs: a file in `locales`.
    pub chromium: &'static str,
    /// For Windows and for JavaScript, which write the dates.
    pub locale: &'static str,
    /// Today, as `GetDateFormatEx` takes it.
    pub date: &'static str,
    pub decimal: char,
    /// From 1024 bytes on.
    pub units: [&'static str; 4],
    /// Names on the keyboard that are not the English ones.
    pub keys: &'static [(&'static str, &'static str)],
    pub texts: &'static [(&'static str, &'static str)],
}

/// The first one stands in for all others.
pub const ALL: [&Language; 6] = [&en::EN, &tr::TR, &de::DE, &fr::FR, &es::ES, &ru::RU];

static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// The first one that was set: Chromium started with it and cannot change it.
static STARTED: OnceLock<usize> = OnceLock::new();

impl PartialEq for Language {
    fn eq(&self, other: &Language) -> bool {
        self.code == other.code
    }
}

impl Debug for Language {
    fn fmt(&self, f: &mut Formatter) -> Result {
        f.write_str(self.code)
    }
}

impl Language {
    /// What sites are asked for.
    pub fn accept(&self) -> String {
        if self.code == "en" { "en-US,en".into() } else { format!("{},{},en-US,en", self.locale, self.code) }
    }
}

pub fn find(code: &str) -> Option<&'static Language> {
    ALL.into_iter().find(|l| l.code == code)
}

/// For a name like "de-AT".
pub fn closest(locale: &str) -> &'static Language {
    let of = |name: &str| name.split('-').next().unwrap_or_default().to_ascii_lowercase();
    ALL.into_iter().find(|l| of(l.locale) == of(locale)).unwrap_or(ALL[0])
}

pub fn current() -> &'static Language {
    ALL[CURRENT.load(Relaxed)]
}

pub fn set(language: &Language) {
    let at = ALL.iter().position(|l| l.code == language.code).unwrap_or(0);
    STARTED.get_or_init(|| at);
    CURRENT.store(at, Relaxed);
}

/// Whether Chromium still speaks another language.
pub fn restart_due() -> bool {
    STARTED.get().is_some_and(|at| *at != CURRENT.load(Relaxed))
}

/// The text in the current language. Takes a literal, a test looks for them.
pub fn tr(text: &'static str) -> &'static str {
    static WORDS: [OnceLock<HashMap<&str, &str>>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];
    let at = CURRENT.load(Relaxed);
    let words = WORDS[at].get_or_init(|| ALL[at].texts.iter().copied().collect());
    words.get(text).copied().unwrap_or(text)
}

/// The same with `parts` for `{0}`, `{1}`...
pub fn tr_with(text: &'static str, parts: &[&dyn Display]) -> String {
    put(tr(text), parts)
}

fn put(text: &str, parts: &[&dyn Display]) -> String {
    let mut all = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        all += before;
        rest = after;
        let part = after.split_once('}').and_then(|(n, after)| Some((parts.get(n.parse::<usize>().ok()?)?, after)));
        match part {
            Some((part, after)) => {
                let _ = write!(all, "{part}");
                rest = after;
            }
            None => all.push('{'),
        }
    }
    all + rest
}

/// "Ctrl+Shift+N" as it stands on the keyboard.
pub fn keys(keys: &str) -> String {
    let known = current().keys;
    let name = |k| known.iter().find(|(en, _)| *en == k).map_or(k, |(_, own)| *own);
    keys.split('+').map(|k| name(k.trim())).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    /// Every literal the interface passes to `tr` and `tr_with`.
    fn used() -> BTreeSet<String> {
        let mut dirs: Vec<_> =
            ["aero-app/src", "aero-engine/src", "aero-webview/src", "aero-core/src/menu"].map(|c| Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(c)).into();
        let mut all = BTreeSet::new();
        while let Some(dir) = dirs.pop() {
            for file in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
                if file.is_dir() {
                    dirs.push(file);
                } else if file.extension().is_some_and(|e| e == "rs") {
                    let code = std::fs::read_to_string(&file).unwrap();
                    for call in ["tr(", "tr_with("] {
                        for (at, _) in code.match_indices(call) {
                            if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                                continue;
                            }
                            let rest = code[at + call.len()..].trim_start();
                            let rest = rest.strip_prefix('"').unwrap_or_else(|| panic!("{file:?}: {call} wants a literal"));
                            let text = &rest[..rest.find('"').unwrap()];
                            assert!(!text.contains('\\'), "{file:?}: no escapes in {text}");
                            all.insert(text.to_string());
                        }
                    }
                }
            }
        }
        all
    }

    fn places(text: &str) -> BTreeSet<&str> {
        text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(n, _)| n).collect()
    }

    #[test]
    fn every_language_has_every_text() {
        let used = used();
        assert!(used.len() > 300, "{}", used.len());
        let mut wrong = Vec::new();
        for l in &ALL[1..] {
            let mut has = BTreeSet::new();
            for (en, own) in l.texts {
                if !has.insert(en.to_string()) {
                    wrong.push(format!("{}: twice: {en}", l.code));
                }
                if own.trim().is_empty() || places(en) != places(own) {
                    wrong.push(format!("{}: other places: {en}", l.code));
                }
            }
            wrong.extend(used.difference(&has).map(|t| format!("{}: missing: {t}", l.code)));
            wrong.extend(has.difference(&used).map(|t| format!("{}: used nowhere: {t}", l.code)));
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn parts_go_to_their_places() {
        assert_eq!(put("{1} of {0}", &[&"{1}", &2]), "2 of {1}");
        assert_eq!(put("{0} {x} {7", &[&1]), "1 {x} {7");
        assert_eq!(tr_with("no such {0}", &[&"text"]), "no such text");
    }

    #[test]
    fn a_language_is_found() {
        assert_eq!(closest("de-AT").code, "de");
        assert_eq!(closest("TR").code, "tr");
        assert_eq!(closest("ja-JP").code, "en");
        assert_eq!(closest("").code, "en");
        assert!(find("xx").is_none());
        assert_eq!(find("tr").unwrap().accept(), "tr-TR,tr,en-US,en");
        assert_eq!(find("en").unwrap().accept(), "en-US,en");
    }
}
