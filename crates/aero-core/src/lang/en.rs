use super::Language;

pub const EN: Language = Language {
    code: "en",
    name: "English",
    english: "English",
    chromium: "en-US",
    locale: "en-US",
    date: "dddd, MMMM d",
    decimal: '.',
    units: ["KB", "MB", "GB", "TB"],
    keys: &[],
    // The code has them.
    texts: &[],
};
