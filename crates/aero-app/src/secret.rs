//! Keeps keys and passwords unreadable outside this Windows account (DPAPI).

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

fn run(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let (null, none) = (std::ptr::null(), std::ptr::null_mut());
    // SAFETY: `from` outlives the call; Windows fills `to`, which is freed below.
    unsafe {
        let ok = if lock {
            CryptProtectData(&from, null, std::ptr::null(), null as _, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, none, std::ptr::null(), null as _, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        };
        if ok == 0 {
            return None;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData as _);
        Some(out)
    }
}

/// As text that fits into the settings table.
pub fn lock(text: &str) -> Option<String> {
    Some(run(text.as_bytes(), true)?.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn unlock(hex: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> =
        (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    String::from_utf8(run(&bytes?, false)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_text_opens_again() {
        let hidden = lock("gizli ş").unwrap();
        assert!(!hidden.contains("gizli"));
        assert_eq!(unlock(&hidden).as_deref(), Some("gizli ş"));
        assert_eq!(unlock("00ff"), None);
    }
}
