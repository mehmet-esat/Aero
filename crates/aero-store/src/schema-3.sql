-- When each bookmark and setting last changed, for keeping several computers in
-- step. A row stays after its bookmark or setting is gone: the others have to hear
-- of that too. Times are in milliseconds since 1970; 0 is older than all.
CREATE TABLE changes (
    kind TEXT NOT NULL,
    key  TEXT NOT NULL,
    at   INTEGER NOT NULL,
    PRIMARY KEY (kind, key)
) WITHOUT ROWID;
INSERT INTO changes SELECT 'bookmark', url, 0 FROM bookmarks;
INSERT INTO changes SELECT 'setting', key, 0 FROM settings;

-- Deleted first instead of an upsert: "INSERT OR IGNORE INTO bookmarks" would make
-- the statements in here ignore what is there already.
CREATE TRIGGER bookmark_added AFTER INSERT ON bookmarks BEGIN
    DELETE FROM changes WHERE kind = 'bookmark' AND key = new.url;
    INSERT INTO changes VALUES ('bookmark', new.url, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
CREATE TRIGGER bookmark_changed AFTER UPDATE ON bookmarks WHEN new.title IS NOT old.title OR new.url IS NOT old.url BEGIN
    DELETE FROM changes WHERE kind = 'bookmark' AND key = new.url;
    INSERT INTO changes VALUES ('bookmark', new.url, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
CREATE TRIGGER bookmark_removed AFTER DELETE ON bookmarks BEGIN
    DELETE FROM changes WHERE kind = 'bookmark' AND key = old.url;
    INSERT INTO changes VALUES ('bookmark', old.url, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
CREATE TRIGGER setting_added AFTER INSERT ON settings BEGIN
    DELETE FROM changes WHERE kind = 'setting' AND key = new.key;
    INSERT INTO changes VALUES ('setting', new.key, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
CREATE TRIGGER setting_changed AFTER UPDATE ON settings WHEN new.value IS NOT old.value BEGIN
    DELETE FROM changes WHERE kind = 'setting' AND key = new.key;
    INSERT INTO changes VALUES ('setting', new.key, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
CREATE TRIGGER setting_removed AFTER DELETE ON settings BEGIN
    DELETE FROM changes WHERE kind = 'setting' AND key = old.key;
    INSERT INTO changes VALUES ('setting', old.key, CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER));
END;
PRAGMA user_version = 3;
