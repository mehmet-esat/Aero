package aero

import android.net.ConnectivityManager
import java.io.File
import java.io.RandomAccessFile
import java.net.HttpURLConnection
import java.net.IDN
import java.net.URL
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

enum class Danger { Phishing, Malware }

/**
 * Warns of pages made to steal passwords or to spread malware. The same lists and the same
 * file format as `aero-adblock/src/guard.rs`: no address ever leaves the phone.
 */
class Guard(private val dir: File, private val shared: Set<String>) {
    private class Source(val file: String, val url: String, val parts: String?, val danger: Danger, val hours: Int)

    private val allowed = HashSet<String>()

    fun allow(url: String) { synchronized(allowed) { allowed.add(hostOf(url)) } }

    fun check(url: String): Danger? {
        val host = hostOf(url)
        if (host.isEmpty() || synchronized(allowed) { host in allowed }) return null
        val path = "/" + url.substringAfter("://").substringAfter('/', "").substringBefore('#')
        if (host == TESTS) return when (path) {
            "/s/phishing.html" -> Danger.Phishing
            "/s/malware.html", "/s/content.exe" -> Danger.Malware
            else -> null
        }
        val keys = names(host, path).map(::fingerprint)
        return SOURCES.firstOrNull { s -> keys.any { has(File(dir, s.file), it) } }?.danger
    }

    internal fun names(host: String, path: String): List<String> {
        val all = ArrayList<String>()
        var h = host
        while ('.' in h) {
            if (h !in shared) all += h
            h = h.substringAfter('.')
        }
        val short = host.removePrefix("www.")
        val lower = path.lowercase()
        if ('?' in lower) all += short + lower
        var rest = lower.substringBefore('?').trimEnd('/')
        while (rest.isNotEmpty() && all.size < 40) {
            all += short + rest
            rest = rest.substringBeforeLast('/', "")
        }
        return all
    }

    private fun has(file: File, key: Long): Boolean {
        if (!file.exists()) return false
        RandomAccessFile(file, "r").use { f ->
            var from = 0L
            var to = f.length() / 8
            while (from < to) {
                val mid = (from + to) / 2
                f.seek(mid * 8)
                val one = java.lang.Long.reverseBytes(f.readLong())
                if (one == key) return true
                if (java.lang.Long.compareUnsigned(one, key) < 0) from = mid + 1 else to = mid
            }
        }
        return false
    }

    fun keepFresh() = scope.launch(Dispatchers.IO) {
        delay(8_000)
        while (true) {
            if (Settings.guard) SOURCES.forEach { runCatching { refresh(it) } }
            delay(30 * 60_000)
        }
    }

    private fun refresh(source: Source) {
        val file = File(dir, source.file)
        if (System.currentTimeMillis() - file.lastModified() < source.hours * 3_600_000L) return
        // The long list, and renewing one that is there, can wait for Wi-Fi.
        val metered = app.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered
        if (metered && (file.exists() || source.parts != null)) return
        val from = if (source.parts == null) listOf(source.url) else
            fetch(source.url).use { it.reader().readLines() }.map(String::trim).filter { it.endsWith(".txt") }.map { source.parts + it.substringAfterLast('/') }
        var keys = LongArray(1 shl 16)
        var count = 0
        for (url in from) fetch(url).use { stream ->
            stream.bufferedReader().forEachLine { line ->
                val name = entry(line) ?: return@forEachLine
                if (count == keys.size) keys = keys.copyOf(count * 2)
                keys[count++] = fingerprint(name)
            }
        }
        // A shorter one is not a list but a hotel's sign-in page.
        if (count < 1000) return
        dir.mkdirs()
        write(file, keys.copyOf(count))
    }

    companion object {
        private const val TESTS = "testsafebrowsing.appspot.com"
        private const val MORE = "https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE/"
        private val SOURCES = listOf(
            Source("phishing.bin", "https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt", null, Danger.Phishing, 12),
            Source("malware.bin", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-domains.txt", null, Danger.Malware, 12),
            Source("phishing-more.bin", MORE + "phishing-domains-ACTIVE.manifest.txt", MORE, Danger.Phishing, 24),
        )

        fun write(file: File, keys: LongArray) {
            // Sorted as unsigned numbers: flipping the sign bit makes the signed order right.
            for (i in keys.indices) keys[i] = keys[i] xor Long.MIN_VALUE
            keys.sort()
            val bytes = ByteBuffer.allocate(keys.size * 8).order(ByteOrder.LITTLE_ENDIAN)
            for (k in keys) bytes.putLong(k xor Long.MIN_VALUE)
            val new = File(file.path + ".new")
            new.writeBytes(bytes.array())
            new.renameTo(file)
        }

        /** FNV-1a, stirred once more: must stay the same as on the computer. */
        fun fingerprint(name: String): Long {
            var h = -0x340d631b7bdddcdbL
            for (b in name.encodeToByteArray()) h = (h xor (b.toLong() and 0xff)) * 0x100000001b3L
            h = (h xor (h ushr 33)) * -0xae502812aa7333L
            return h xor (h ushr 33)
        }

        /** One line of a list: a host, or `||host/path^$all` as ad blockers write it. */
        fun entry(line: String): String? {
            val text = line.trim()
            if (text.isEmpty() || text[0] in "!#[@") return null
            val name = text.removePrefix("||").substringBefore("^$").trimEnd('^').replace("&amp;", "&")
                .removePrefix("http://").removePrefix("https://")
            if (name.any { it in "*| @" }) return null
            val end = name.indexOfAny(charArrayOf('/', '?'))
            var host = (if (end < 0) name else name.substring(0, end)).substringBefore(':').lowercase()
            if ('.' !in host) return null
            if (host.any { it.code > 127 }) host = runCatching { IDN.toASCII(host) }.getOrNull() ?: return null
            val rest = if (end < 0) "" else name.substring(end).lowercase()
            if (rest.isEmpty() || rest == "/") return host
            val path = if (rest.startsWith("?")) "/$rest" else rest
            return host.removePrefix("www.") + if ('?' in path) path else path.trimEnd('/')
        }
    }
}

/** An answer of 200 or an exception. */
fun fetch(url: String) = (URL(url).openConnection() as HttpURLConnection).run {
    connectTimeout = 15_000
    readTimeout = 30_000
    if (responseCode != 200) { disconnect(); throw java.io.IOException("$responseCode $url") }
    inputStream!!
}
