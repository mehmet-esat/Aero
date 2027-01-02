package aero

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper

class Entry(val url: String, val title: String, val at: Long)
class SavedTab(val url: String, val title: String, val state: String?, val group: Long?, val active: Boolean)

/** History, bookmarks, open tabs and downloads. */
class Store(context: Context, name: String? = "aero.db") : SQLiteOpenHelper(context, name, null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("CREATE TABLE history(url TEXT PRIMARY KEY, title TEXT NOT NULL, visits INTEGER NOT NULL, at INTEGER NOT NULL)")
        db.execSQL("CREATE INDEX history_at ON history(at)")
        db.execSQL("CREATE TABLE bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL, at INTEGER NOT NULL)")
        db.execSQL("CREATE TABLE tabs(place INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, state TEXT, grp INTEGER, active INTEGER NOT NULL)")
        db.execSQL("CREATE TABLE groups(id INTEGER PRIMARY KEY, name TEXT NOT NULL, color INTEGER NOT NULL)")
        db.execSQL("CREATE TABLE downloads(id INTEGER PRIMARY KEY, name TEXT NOT NULL, uri TEXT NOT NULL, mime TEXT NOT NULL, size INTEGER NOT NULL, at INTEGER NOT NULL)")
    }

    override fun onUpgrade(db: SQLiteDatabase, old: Int, new: Int) = Unit

    private fun <T> read(sql: String, vararg args: String, row: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args).use { c -> buildList { while (c.moveToNext()) add(row(c)) } }

    private fun entries(sql: String, vararg args: String) = read(sql, *args) { Entry(it.getString(0), it.getString(1), it.getLong(2)) }

    fun visited(url: String, title: String) = writableDatabase.execSQL(
        "INSERT INTO history VALUES(?1, ?2, 1, ?3) ON CONFLICT(url) DO UPDATE SET visits = visits + 1, at = ?3, title = CASE ?2 WHEN '' THEN title ELSE ?2 END",
        arrayOf<Any>(url, title, System.currentTimeMillis()),
    )

    fun titled(url: String, title: String) = writableDatabase.execSQL("UPDATE history SET title = ? WHERE url = ?", arrayOf(title, url))

    fun history(find: String, limit: Int = 300) =
        entries("SELECT url, title, at FROM history WHERE url LIKE ?1 OR title LIKE ?1 ORDER BY at DESC LIMIT $limit", like(find))

    /** What is visited most comes first; bookmarks are found as well. */
    fun suggest(find: String, limit: Int) = entries(
        "SELECT url, title, max(at), max(weight) w FROM (" +
            "SELECT url, title, at, visits weight FROM history UNION ALL SELECT url, title, at, 5 FROM bookmarks) " +
            "WHERE url LIKE ?1 OR title LIKE ?1 GROUP BY url ORDER BY w DESC, 3 DESC LIMIT $limit",
        like(find),
    )

    private fun like(text: String) = "%${text.trim()}%"

    fun forget(url: String) { writableDatabase.delete("history", "url = ?", arrayOf(url)) }
    fun forgetHistory() { writableDatabase.delete("history", null, null) }

    fun bookmarks(find: String = "") = entries("SELECT url, title, at FROM bookmarks WHERE url LIKE ?1 OR title LIKE ?1 ORDER BY at DESC", like(find))
    fun isBookmark(url: String) = read("SELECT 1 FROM bookmarks WHERE url = ?", url) { true }.isNotEmpty()
    fun bookmark(url: String, title: String) = writableDatabase.execSQL(
        "INSERT OR REPLACE INTO bookmarks VALUES(?, ?, ?)", arrayOf<Any>(url, title, System.currentTimeMillis()),
    )
    fun removeBookmark(url: String) { writableDatabase.delete("bookmarks", "url = ?", arrayOf(url)) }

    fun saveTabs(tabs: List<SavedTab>, groups: List<Group>) {
        val db = writableDatabase
        db.beginTransaction()
        try {
            db.delete("tabs", null, null)
            db.delete("groups", null, null)
            tabs.forEachIndexed { place, t ->
                db.insert("tabs", null, ContentValues().apply {
                    put("place", place); put("url", t.url); put("title", t.title); put("state", t.state)
                    put("grp", t.group); put("active", if (t.active) 1 else 0)
                })
            }
            groups.forEach { g ->
                db.insert("groups", null, ContentValues().apply { put("id", g.id); put("name", g.name); put("color", g.color) })
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    fun tabs() = read("SELECT url, title, state, grp, active FROM tabs ORDER BY place") {
        SavedTab(it.getString(0), it.getString(1), it.getString(2), if (it.isNull(3)) null else it.getLong(3), it.getInt(4) == 1)
    }
    fun groups() = read("SELECT id, name, color FROM groups ORDER BY id") { Group(it.getLong(0), it.getString(1), it.getInt(2)) }

    fun downloaded(d: Download) {
        writableDatabase.insertWithOnConflict("downloads", null, ContentValues().apply {
            put("id", d.id); put("name", d.name); put("uri", d.uri); put("mime", d.mime); put("size", d.done); put("at", d.at)
        }, SQLiteDatabase.CONFLICT_REPLACE)
    }
    fun downloads() = read("SELECT id, name, uri, mime, size, at FROM downloads ORDER BY at DESC LIMIT 300") {
        Download(it.getLong(0), it.getString(1), it.getString(3), it.getLong(4), it.getLong(5)).apply {
            uri = it.getString(2); done = total; status = Download.Status.Done
        }
    }
    fun forgetDownload(id: Long) { writableDatabase.delete("downloads", "id = ?", arrayOf(id.toString())) }
}
