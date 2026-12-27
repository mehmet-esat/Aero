//! What both engines write into the menu of a page.

use crate::lang::tr_with;

/// `None` if nothing is selected. `&` marks a menu's shortcut letter.
pub fn search_label(selected: &str) -> Option<String> {
    const MAX: usize = 30;
    let text = selected.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    let short: String = text.chars().take(MAX).collect();
    let more = if text.chars().count() > MAX { "…" } else { "" };
    Some(tr_with("Search for “{0}”", &[&(short.replace('&', "&&") + more)]))
}

#[cfg(test)]
mod tests {
    use super::search_label;

    #[test]
    fn search_label_is_one_short_line() {
        assert_eq!(search_label(" \n "), None);
        assert_eq!(search_label("R&D\n ekibi").as_deref(), Some("Search for “R&&D ekibi”"));
        assert_eq!(search_label(&"ş".repeat(40)).unwrap(), format!("Search for “{}…”", "ş".repeat(30)));
    }
}
