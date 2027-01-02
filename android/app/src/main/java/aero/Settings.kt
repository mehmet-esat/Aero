package aero

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import kotlin.reflect.KProperty

enum class Search(val label: String, val address: String) {
    Google("Google", "https://www.google.com/search?q={q}"),
    DuckDuckGo("DuckDuckGo", "https://duckduckgo.com/?q={q}"),
    Bing("Bing", "https://www.bing.com/search?q={q}"),
    Yandex("Yandex", tr("https://yandex.com.tr/search/?text={q}", "https://yandex.com/search/?text={q}")),
}

object Settings {
    private val file: SharedPreferences by lazy { app.getSharedPreferences("settings", Context.MODE_PRIVATE) }

    private class Saved<T>(val key: String, val first: T) {
        private val state by lazy {
            @Suppress("UNCHECKED_CAST")
            mutableStateOf((file.all[key] ?: first) as T)
        }
        operator fun getValue(from: Any?, property: KProperty<*>): T = state.value
        operator fun setValue(from: Any?, property: KProperty<*>, value: T) {
            state.value = value
            file.edit {
                when (value) {
                    is Boolean -> putBoolean(key, value)
                    is Int -> putInt(key, value)
                    is Long -> putLong(key, value)
                    else -> putString(key, value.toString())
                }
            }
        }
    }

    var photo by Saved("photo", "glacier")
    var accent by Saved("accent", 0)
    var clock by Saved("clock", true)
    private var searchName by Saved("search", Search.Google.name)
    var search: Search
        get() = Search.entries.firstOrNull { it.name == searchName } ?: Search.Google
        set(value) { searchName = value.name }
    /** Firefox's own list of trackers, in its strict form. */
    var trackers by Saved("trackers", true)
    var guard by Saved("guard", true)
    var httpsOnly by Saved("https-only", false)
    /** The line on the home page that offers uBlock Origin. */
    var offerBlocker by Saved("offer-blocker", true)
    var extensionsChecked by Saved("extensions-checked", 0L)
    var updateChecked by Saved("update-checked", 0L)
    /** What is on the home page, one `address<tab>name` per line. Empty: the first five. */
    var sites by Saved("sites", "")
}
