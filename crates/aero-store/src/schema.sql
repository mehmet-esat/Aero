CREATE TABLE history (
    id         INTEGER PRIMARY KEY,
    url        TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL,
    -- Folded copies that suggestions search in.
    url_key    TEXT NOT NULL,
    title_key  TEXT NOT NULL,
    visits     INTEGER NOT NULL,
    last_visit INTEGER NOT NULL
);
CREATE INDEX history_rank ON history (visits DESC, last_visit DESC);
CREATE TABLE bookmarks (
    id    INTEGER PRIMARY KEY,
    url   TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL
);
CREATE TABLE session (
    pos    INTEGER PRIMARY KEY,
    url    TEXT NOT NULL,
    title  TEXT NOT NULL,
    pinned INTEGER NOT NULL,
    active INTEGER NOT NULL
);
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
PRAGMA user_version = 1;
