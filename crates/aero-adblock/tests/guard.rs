use aero_adblock::{Fetched, Guard, refresh_guard};
use aero_core::filter::Danger;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aero-guard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn new(text: String) -> Result<Fetched, String> {
    Ok(Fetched::New { text, etag: Some("\"v1\"".into()) })
}

/// Enough lines to pass for a list, and `more`.
fn list(more: &str) -> String {
    (0..5000).map(|i| format!("||site{i}.test^$all\n")).collect::<String>() + more
}

fn serve(url: &str) -> Result<Fetched, String> {
    match url.rsplit('/').next().unwrap() {
        "phishing-filter.txt" => new(list("||bank.test/login^$all\n||fake-bank.test^$all\n")),
        "urlhaus-filter-domains.txt" => new(list("").replace("||", "").replace("^$all", "") + "files.virus.test\n10.1.2.3\n"),
        // The first is named twice, as on the real one.
        "phishing-domains-ACTIVE.manifest.txt" => new("p1.txt\np1.txt\np2.txt\n".into()),
        "p1.txt" => new(list("sites.google.com\n")),
        "p2.txt" => new("second-part.test\n".into()),
        other => panic!("{other}"),
    }
}

#[test]
fn dangerous_pages_are_found_and_others_are_not() {
    let dir = temp("find");
    refresh_guard(&dir, &|url, _| serve(url));
    let guard = Guard::new(dir.clone());
    let phishing = ["https://fake-bank.test/", "http://www.fake-bank.test/a?b", "https://bank.test/login/", "https://bank.test/Login?x=1", "https://bank.test/login/step2", "https://second-part.test/", "https://site0.test", "https://site4999.test/"];
    for url in phishing {
        assert_eq!(guard.check(url), Some(Danger::Phishing), "{url}");
    }
    assert_eq!(guard.check("https://files.virus.test/a.exe"), Some(Danger::Malware));
    assert_eq!(guard.check("http://10.1.2.3/x"), Some(Danger::Malware));
    let fine = ["https://bank.test/", "https://bank.test/log", "https://virus.test/", "https://sites.google.com/view/mine", "https://notfake-bank.test/", "about:blank", "aero:settings", "file:///c:/fake-bank.test"];
    for url in fine {
        assert_eq!(guard.check(url), None, "{url}");
    }
    // Every entry can be found, wherever it lies in the file.
    assert!((0..5000).all(|i| guard.check(&format!("https://site{i}.test/")).is_some()));
    assert!((5000..9000).all(|i| guard.check(&format!("https://site{i}.test/")).is_none()));

    guard.allow("https://fake-bank.test/x");
    assert_eq!(guard.check("https://fake-bank.test/"), None);
    assert!(guard.check("https://site1.test/").is_some());
    guard.set_enabled(false);
    assert_eq!(guard.check("https://site1.test/"), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn googles_test_pages_work_without_any_list() {
    let guard = Guard::default();
    assert_eq!(guard.check("https://testsafebrowsing.appspot.com/s/phishing.html"), Some(Danger::Phishing));
    assert_eq!(guard.check("https://testsafebrowsing.appspot.com/s/malware.html"), Some(Danger::Malware));
    assert_eq!(guard.check("https://testsafebrowsing.appspot.com/"), None);
}

#[test]
fn a_bad_download_keeps_the_old_list() {
    let dir = temp("keep");
    refresh_guard(&dir, &|url, _| serve(url));
    let guard = Guard::new(dir.clone());
    // Nothing is due yet.
    refresh_guard(&dir, &|url, _| panic!("{url}"));
    for file in std::fs::read_dir(&dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "bin")) {
        let old = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
        std::fs::File::options().write(true).open(file.path()).unwrap().set_modified(old).unwrap();
    }
    let tags = RefCell::new(Vec::new());
    refresh_guard(&dir, &|url, tag| {
        tags.borrow_mut().push(tag.map(str::to_string));
        if url.contains("urlhaus") { Err("offline".into()) } else { new("<html>Please sign in</html>".into()) }
    });
    assert_eq!(tags.into_inner(), [Some("\"v1\"".to_string()), Some("\"v1\"".to_string()), None]);
    assert!(guard.check("https://fake-bank.test/").is_some());
    assert!(guard.check("https://files.virus.test/").is_some());
    assert!(guard.check("https://second-part.test/").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}
