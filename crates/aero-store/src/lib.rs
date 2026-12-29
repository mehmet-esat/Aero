//! The profile database: history, bookmarks, the open tabs and settings.

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub type Result<T> = rusqlite::Result<T>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visits: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub active: bool,
    /// The `SessionGroup` it is in.
    pub group: Option<i64>,
    /// The next tab is shown beside this one, which has so many percent of the width.
    pub share: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionGroup {
    pub id: i64,
    pub name: String,
    pub color: u8,
    pub collapsed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Bookmark,
    Setting,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Bookmark => "bookmark",
            Kind::Setting => "setting",
        }
    }
}

/// The last thing that happened to a bookmark or a setting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Change {
    pub kind: Kind,
    /// A bookmark's address, or a setting's name.
    pub key: String,
    /// The title, or the value; `None` once it was removed.
    pub value: Option<String>,
    /// Milliseconds since 1970. What was there before Aero kept count has 0.
    pub at: i64,
}

/// A visited page as another browser knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: i64,
    pub last_unix: i64,
}

/// The most recent pages in the history file of a browser built on Chromium.
pub fn chromium_history(file: &Path) -> Result<Vec<Visit>> {
    // From 1601, where Chromium's clock starts, to 1970.
    const EPOCH: i64 = 11_644_473_600;
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.prepare(
        "SELECT url, title, visit_count, last_visit_time FROM urls
         WHERE hidden = 0 AND visit_count > 0 AND (url LIKE 'http://%' OR url LIKE 'https://%')
         ORDER BY last_visit_time DESC LIMIT 20000",
    )?
    .query_map([], |r| {
        Ok(Visit { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)?, last_unix: r.get::<_, i64>(3)? / 1_000_000 - EPOCH })
    })?
    .collect()
}

/// The icons in the favicon file of a browser built on Chromium, as that browser
/// kept them, one for each of `sites`. `site_of` tells an address's site.
pub fn chromium_icons(
    file: &Path,
    sites: &HashSet<String>,
    site_of: impl Fn(&str) -> Option<String>,
) -> Result<Vec<(String, Vec<u8>)>> {
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // Some pages of a site have an icon of their own; most show the site's.
    let mut pages: HashMap<String, HashMap<i64, u32>> = HashMap::new();
    let mut all = db.prepare("SELECT page_url, icon_id FROM icon_mapping")?;
    let mut rows = all.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(site) = site_of(r.get_ref(0)?.as_str().unwrap_or_default()).filter(|s| sites.contains(s)) {
            *pages.entry(site).or_default().entry(r.get(1)?).or_default() += 1;
        }
    }
    // The largest that is no larger than it needs to be.
    let mut largest = db.prepare(
        "SELECT image_data FROM favicon_bitmaps WHERE icon_id = ?1 AND length(image_data) > 0
         ORDER BY min(width, 64) DESC, width LIMIT 1",
    )?;
    let mut found = Vec::new();
    for (site, icons) in pages {
        let Some((icon, _)) = icons.into_iter().max_by_key(|(id, n)| (*n, *id)) else { continue };
        if let Some(data) = largest.query_row([icon], |r| r.get(0)).optional()? {
            found.push((site, data));
        }
    }
    Ok(found)
}

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let db = Connection::open(path)?;
        // WAL + NORMAL: writes never wait for the disk; a power cut can lose the
        // last moments but cannot corrupt the file.
        db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        db.execute_batch("PRAGMA synchronous = NORMAL;")?;
        Self::with(db)
    }

    /// As `open`, but a file that is damaged is put aside for a new one; says where it is
    /// then. Without that, nothing would ever be kept again.
    pub fn open_or_renew(path: &Path) -> Result<(Store, Option<PathBuf>)> {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        let e = match Self::open(path) {
            Ok(store) => return Ok((store, None)),
            Err(e) => e,
        };
        if !matches!(e.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase)) {
            return Err(e);
        }
        let named = |end: &str| PathBuf::from(format!("{}{end}", path.display()));
        let Some(aside) = (1..100).map(|n| named(&format!(".damaged-{n}"))).find(|p| !p.exists()) else { return Err(e) };
        if std::fs::rename(path, &aside).is_err() {
            return Err(e);
        }
        // What belongs to the old file would damage the new one.
        for end in ["-wal", "-shm"] {
            let _ = std::fs::rename(named(end), format!("{}{end}", aside.display()));
        }
        Ok((Self::open(path)?, Some(aside)))
    }

    /// A store in memory that starts with this one's settings, except those that
    /// `leave_out` starts.
    pub fn private_copy(&self, leave_out: &str) -> Result<Store> {
        let copy = Self::open_in_memory()?;
        for (key, value) in self.settings_with_prefix("")? {
            if !key.starts_with(leave_out) {
                copy.set_setting(&key, &value)?;
            }
        }
        Ok(copy)
    }

    pub fn open_in_memory() -> Result<Store> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(mut db: Connection) -> Result<Store> {
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (made, sql) in [(1, include_str!("schema.sql")), (2, include_str!("schema-2.sql")), (3, include_str!("schema-3.sql"))] {
            if version < made {
                let tx = db.transaction()?;
                tx.execute_batch(sql)?;
                tx.commit()?;
            }
        }
        Ok(Store { db })
    }

    /// Records a visit. An empty title keeps the one already known.
    pub fn add_visit(&self, url: &str, title: &str, at_unix: i64) -> Result<()> {
        self.db
            .prepare_cached(
                "INSERT INTO history (url, title, url_key, title_key, visits, last_visit)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)
                 ON CONFLICT (url) DO UPDATE SET
                    visits = visits + 1,
                    last_visit = excluded.last_visit,
                    title = iif(excluded.title = '', title, excluded.title),
                    title_key = iif(excluded.title = '', title_key, excluded.title_key)",
            )?
            .execute(params![url, title, url_key(url), fold(title), at_unix])?;
        Ok(())
    }

    /// Takes in what another browser has. Doing it again changes nothing.
    /// Returns how many bookmarks and pages are new.
    pub fn import(&self, bookmarks: &[(String, String)], history: &[Visit]) -> Result<(usize, usize)> {
        let count = |table: &str| -> Result<usize> {
            self.db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).map(|n| n as usize)
        };
        let before = (count("bookmarks")?, count("history")?);
        let tx = self.db.unchecked_transaction()?;
        {
            let mut add = tx.prepare("INSERT OR IGNORE INTO bookmarks (url, title) VALUES (?1, ?2)")?;
            for (url, title) in bookmarks {
                add.execute(params![url, title])?;
            }
            let mut add = tx.prepare(
                "INSERT INTO history (url, title, url_key, title_key, visits, last_visit)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (url) DO UPDATE SET
                    visits = max(visits, excluded.visits),
                    last_visit = max(last_visit, excluded.last_visit)",
            )?;
            for v in history {
                add.execute(params![v.url, v.title, url_key(&v.url), fold(&v.title), v.visits, v.last_unix])?;
            }
        }
        tx.commit()?;
        Ok((count("bookmarks")? - before.0, count("history")? - before.1))
    }

    /// Updates the title of an address that has been visited; ignores others.
    pub fn set_title(&self, url: &str, title: &str) -> Result<()> {
        self.db
            .prepare_cached("UPDATE history SET title = ?2, title_key = ?3 WHERE url = ?1")?
            .execute(params![url, title, fold(title)])?;
        Ok(())
    }

    /// Visited pages where the address, a host label or a title word starts with
    /// `prefix`, most visited first.
    pub fn suggest(&self, prefix: &str, limit: usize) -> Result<Vec<HistoryEntry>> {
        let title = fold(prefix.trim());
        if title.is_empty() {
            return Ok(Vec::new());
        }
        let url = like_escape(&url_key(prefix.trim()));
        let title = like_escape(&title);
        self.db
            .prepare_cached(
                r"SELECT url, title, visits FROM history
                  WHERE url_key LIKE ?1 ESCAPE '\' OR url_key LIKE ?2 ESCAPE '\'
                     OR title_key LIKE ?3 ESCAPE '\' OR title_key LIKE ?4 ESCAPE '\'
                  ORDER BY visits DESC, last_visit DESC LIMIT ?5",
            )?
            .query_map(
                params![
                    format!("{url}%"),
                    format!("%.{url}%"),
                    format!("{title}%"),
                    format!("% {title}%"),
                    limit as i64
                ],
                |r| Ok(HistoryEntry { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)? }),
            )?
            .collect()
    }

    /// The pages visited last, newest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        self.db
            .prepare_cached("SELECT url, title, visits FROM history ORDER BY last_visit DESC, id DESC LIMIT ?1")?
            .query_map([limit as i64], |r| Ok(HistoryEntry { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)? }))?
            .collect()
    }

    pub fn most_visited(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        self.db
            .prepare_cached("SELECT url, title, visits FROM history ORDER BY visits DESC, last_visit DESC LIMIT ?1")?
            .query_map([limit as i64], |r| Ok(HistoryEntry { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)? }))?
            .collect()
    }

    pub fn remove_visit(&self, url: &str) -> Result<()> {
        self.db.execute("DELETE FROM history WHERE url = ?1", [url])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.db.execute("DELETE FROM history", [])?;
        Ok(())
    }

    /// Adding an address twice updates its title and returns the same id.
    pub fn add_bookmark(&self, url: &str, title: &str) -> Result<i64> {
        self.db.query_row(
            "INSERT INTO bookmarks (url, title) VALUES (?1, ?2)
             ON CONFLICT (url) DO UPDATE SET title = excluded.title RETURNING id",
            params![url, title],
            |r| r.get(0),
        )
    }

    pub fn remove_bookmark(&self, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        self.db
            .prepare_cached("SELECT id, url, title FROM bookmarks ORDER BY id")?
            .query_map([], |r| Ok(Bookmark { id: r.get(0)?, url: r.get(1)?, title: r.get(2)? }))?
            .collect()
    }

    /// Replaces the saved tab list.
    pub fn save_session(&self, tabs: &[SessionTab], groups: &[SessionGroup]) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute_batch("DELETE FROM session; DELETE FROM session_groups;")?;
        {
            let mut add = tx.prepare_cached(
                "INSERT INTO session (pos, url, title, pinned, active, tab_group, share) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for (i, t) in tabs.iter().enumerate() {
                add.execute(params![i as i64, t.url, t.title, t.pinned, t.active, t.group, t.share])?;
            }
            let mut add = tx.prepare_cached("INSERT INTO session_groups (id, name, color, collapsed) VALUES (?1, ?2, ?3, ?4)")?;
            for g in groups {
                add.execute(params![g.id, g.name, g.color, g.collapsed])?;
            }
        }
        tx.commit()
    }

    pub fn load_groups(&self) -> Result<Vec<SessionGroup>> {
        self.db
            .prepare("SELECT id, name, color, collapsed FROM session_groups ORDER BY id")?
            .query_map([], |r| Ok(SessionGroup { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, collapsed: r.get(3)? }))?
            .collect()
    }

    pub fn load_session(&self) -> Result<Vec<SessionTab>> {
        self.db
            .prepare("SELECT url, title, pinned, active, tab_group, share FROM session ORDER BY pos")?
            .query_map([], |r| {
                Ok(SessionTab {
                    url: r.get(0)?,
                    title: r.get(1)?,
                    pinned: r.get(2)?,
                    active: r.get(3)?,
                    group: r.get(4)?,
                    share: r.get(5)?,
                })
            })?
            .collect()
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        self.db.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn remove_setting(&self, key: &str) -> Result<()> {
        self.db.execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Every bookmark and setting there is or was, with its last change.
    pub fn changes(&self) -> Result<Vec<Change>> {
        self.db
            .prepare_cached(
                "SELECT kind = 'bookmark', key, at, CASE kind
                    WHEN 'bookmark' THEN (SELECT title FROM bookmarks WHERE url = key)
                    ELSE (SELECT value FROM settings WHERE settings.key = changes.key) END
                 FROM changes ORDER BY kind, key",
            )?
            .query_map([], |r| {
                let kind = if r.get(0)? { Kind::Bookmark } else { Kind::Setting };
                Ok(Change { kind, key: r.get(1)?, at: r.get(2)?, value: r.get(3)? })
            })?
            .collect()
    }

    /// Takes over what changed later elsewhere. Of two changes at the same moment all
    /// computers take the same one. Returns whether anything is different now.
    pub fn merge(&self, theirs: &[Change]) -> Result<bool> {
        let ours: HashMap<(Kind, String), Change> =
            self.changes()?.into_iter().map(|c| ((c.kind, c.key.clone()), c)).collect();
        let tx = self.db.unchecked_transaction()?;
        let mut different = false;
        for t in theirs {
            let own = ours.get(&(t.kind, t.key.clone()));
            if own.is_some_and(|o| (o.at, &o.value) >= (t.at, &t.value)) {
                continue;
            }
            if own.and_then(|o| o.value.as_ref()) != t.value.as_ref() {
                different = true;
                match (t.kind, &t.value) {
                    (Kind::Bookmark, Some(title)) => _ = self.add_bookmark(&t.key, title)?,
                    (Kind::Bookmark, None) => _ = tx.execute("DELETE FROM bookmarks WHERE url = ?1", [&t.key])?,
                    (Kind::Setting, Some(value)) => self.set_setting(&t.key, value)?,
                    (Kind::Setting, None) => self.remove_setting(&t.key)?,
                }
            }
            // The triggers have just written down now.
            tx.execute("REPLACE INTO changes VALUES (?1, ?2, ?3)", params![t.kind.name(), t.key, t.at])?;
        }
        tx.commit()?;
        Ok(different)
    }

    /// From here on any setting of another computer wins over this one's.
    pub fn yield_settings(&self) -> Result<()> {
        self.db.execute("UPDATE changes SET at = -1 WHERE kind = 'setting'", [])?;
        Ok(())
    }

    /// Forgets what was removed, where no other computer has to hear of it.
    pub fn forget_removed(&self) -> Result<()> {
        self.db.execute_batch(
            "DELETE FROM changes WHERE kind = 'bookmark' AND key NOT IN (SELECT url FROM bookmarks);
             DELETE FROM changes WHERE kind = 'setting' AND key NOT IN (SELECT settings.key FROM settings);",
        )
    }

    /// Settings whose key starts with `prefix`, as (rest of the key, value).
    pub fn settings_with_prefix(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        self.db
            .prepare("SELECT substr(key, length(?1) + 1), value FROM settings WHERE substr(key, 1, length(?1)) = ?1")?
            .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }
}

/// Folds text for searching: lower case, with Turkish letters mapped to their
/// plain look-alikes, so "ist" finds "İstanbul" and "isik" finds "ışık".
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'İ' | 'I' | 'ı' => out.push('i'),
            'Ş' | 'ş' => out.push('s'),
            'Ğ' | 'ğ' => out.push('g'),
            'Ç' | 'ç' => out.push('c'),
            'Ö' | 'ö' => out.push('o'),
            'Ü' | 'ü' => out.push('u'),
            _ => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// The part of an address people type: no scheme, no `www.`.
fn url_key(url: &str) -> String {
    let u = fold(url);
    let u = u.split_once("://").map_or(u.as_str(), |(_, rest)| rest);
    u.strip_prefix("www.").unwrap_or(u).to_string()
}

fn like_escape(text: &str) -> String {
    text.replace('\\', r"\\").replace('%', r"\%").replace('_', r"\_")
}
