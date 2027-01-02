package aero

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** The icons of sites, one file per host. Those of private tabs are not written down. */
object Icons {
    private val dir by lazy { app.cacheDir.resolve("icons").apply { mkdirs() } }
    private val missing = HashSet<String>()

    private fun file(host: String): File {
        val name = MessageDigest.getInstance("SHA-256").digest(host.encodeToByteArray()).take(12).joinToString("") { "%02x".format(it) }
        return dir.resolve(name)
    }

    fun show(tab: Tab) {
        val host = hostOf(tab.url)
        if (host.isEmpty() || tab.icon != null) return
        scope.launch {
            val icon = withContext(Dispatchers.IO) { kept(host) } ?: return@launch
            if (hostOf(tab.url) == host) tab.icon = icon
        }
    }

    private fun kept(host: String): Bitmap? = file(host).takeIf(File::exists)?.let { BitmapFactory.decodeFile(it.path) }

    /** For the home page: from the phone, else from the site itself. */
    suspend fun of(url: String): Bitmap? = withContext(Dispatchers.IO) {
        val host = hostOf(url)
        kept(host) ?: if (synchronized(missing) { !missing.add(host) }) null else
            listOf("apple-touch-icon.png", "favicon.ico").firstNotNullOfOrNull { download("https://$host/$it") }?.also { keep(host, it) }
    }

    /** What `page.js` found. */
    fun found(tab: Tab, message: JSONObject) {
        val page = message.optString("page")
        val host = hostOf(page)
        if (host.isEmpty() || hostOf(tab.url) != host) return
        val list = message.optJSONArray("icons") ?: return
        val urls = (0 until list.length()).map(list::getJSONObject).filter { !it.optBoolean("svg") }
            // The smallest that is sharp, else the largest.
            .sortedBy { val s = it.optInt("size"); if (s >= 96) s else 10_000 - s }
            .map { it.getString("url") } + "https://$host/favicon.ico"
        scope.launch {
            val icon = withContext(Dispatchers.IO) { urls.take(4).firstNotNullOfOrNull(::download)?.also { if (!tab.private) keep(host, it) } } ?: return@launch
            if (hostOf(tab.url) == host) tab.icon = icon
        }
    }

    private fun keep(host: String, icon: Bitmap) = runCatching {
        file(host).outputStream().use { icon.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    fun download(url: String): Bitmap? = runCatching {
        val bytes = fetch(url).use { it.readNBytesUpTo(1_000_000) }
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        var less = 1
        while (size.outWidth / (less * 2) >= 128) less *= 2
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = less })
    }.getOrNull()

    private fun java.io.InputStream.readNBytesUpTo(limit: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val block = ByteArray(16_384)
        while (out.size() < limit) { val n = read(block); if (n < 0) break; out.write(block, 0, n) }
        return out.toByteArray()
    }

    fun forget() { dir.listFiles()?.forEach(File::delete) }
}
