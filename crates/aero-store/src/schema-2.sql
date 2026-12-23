-- Tab groups, and tabs shown side by side.
ALTER TABLE session ADD COLUMN tab_group INTEGER;
-- The tab after this one lies beside it; how much of the width this one has, in percent.
ALTER TABLE session ADD COLUMN share INTEGER;
CREATE TABLE session_groups (
    id        INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    color     INTEGER NOT NULL,
    collapsed INTEGER NOT NULL
);
PRAGMA user_version = 2;
