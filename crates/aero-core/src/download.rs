//! Names for downloaded files.

const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The name a site suggests, reduced to something that can only ever be a plain
/// file inside the download folder.
pub fn safe_file_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control() && !r#"<>:"|?*"#.contains(*c)).collect();
    // Windows drops trailing dots and spaces, which would change the extension.
    let clean = clean.trim_start().trim_end_matches(['.', ' ']);
    if clean.is_empty() {
        return "indirme".into();
    }
    let (stem, ext) = split_name(clean);
    let device = clean.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
    let is_port = |p: &str| device.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    let prefix = if RESERVED.contains(&device.as_str()) || is_port("com") || is_port("lpt") { "_" } else { "" };
    let stem: String = stem.chars().take(150).collect();
    let ext: String = ext.chars().take(30).collect();
    format!("{prefix}{stem}{ext}")
}

/// `name`, or `name (1)`, `name (2)` … before the extension: the first that is
/// not taken.
pub fn unique_download_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = split_name(name);
    (1u32..).map(|n| format!("{stem} ({n}){ext}")).find(|n| !taken(n)).unwrap_or_default()
}

/// Splits off the extension, keeping `.tar.gz` and the like together.
fn split_name(name: &str) -> (&str, &str) {
    let Some(dot) = name.rfind('.').filter(|i| *i > 0) else { return (name, "") };
    let stem = &name[..dot];
    let dot = if stem.len() > 4 && stem.to_ascii_lowercase().ends_with(".tar") { dot - 4 } else { dot };
    name.split_at(dot)
}
