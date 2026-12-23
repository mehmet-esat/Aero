//! Forgets one site: its cookies and what its page keeps in the profile.

use crate::client::{Shared, uf};
use aero_core::filter::site_of;
use aero_core::permission::origin_of;
use cef::*;

/// Time for Chromium to delete before the page comes back.
const PAUSE_MS: i64 = 500;

wrap_cookie_visitor! {
    struct Forget {
        site: String,
    }

    impl CookieVisitor {
        fn visit(&self, cookie: Option<&Cookie>, _count: i32, _total: i32, delete_cookie: Option<&mut i32>) -> i32 {
            if let (Some(c), Some(delete)) = (cookie, delete_cookie) {
                *delete = belongs(&c.domain.to_string(), &self.site) as i32;
            }
            1
        }
    }
}

/// Cookies are for one host or, with a dot in front, for all below it.
fn belongs(domain: &str, site: &str) -> bool {
    site_of(&format!("https://{}/", domain.trim_start_matches('.'))).as_deref() == Some(site)
}

pub fn clear(shared: &Shared, browser: &Browser, site: String) {
    if let Some(all) = shared.context().and_then(|c| c.cookie_manager(None)) {
        all.visit_all_cookies(Some(&mut Forget::new(site)));
    }
    let origin = browser.main_frame().and_then(|f| origin_of(&uf(&f.url())));
    if let (Some(origin), Some(host), Some(mut params)) = (origin, browser.host(), dictionary_value_create()) {
        for (key, value) in [("origin", origin.as_str()), ("storageTypes", "all")] {
            params.set_string(Some(&CefString::from(key)), Some(&CefString::from(value)));
        }
        host.execute_dev_tools_method(0, Some(&CefString::from("Storage.clearDataForOrigin")), Some(&mut params));
    }
    let browser = browser.clone();
    crate::ui_task::post_ui_after(PAUSE_MS, move || browser.reload_ignore_cache());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_all_its_hosts_and_no_other() {
        assert!(belongs(".example.com", "example.com") && belongs("www.example.com", "example.com"));
        assert!(!belongs("example.org", "example.com") && !belongs("notexample.com", "example.com"));
        assert!(!belongs("a.co.uk", "b.co.uk") && !belongs("", "example.com"));
    }
}
