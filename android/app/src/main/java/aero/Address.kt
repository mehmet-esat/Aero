package aero

import android.util.Patterns
import java.net.URLEncoder

/** Turns what was typed into an address or a search. The same rules as `aero-core/src/omnibox.rs`. */
fun resolve(typed: String): String? {
    val text = typed.lines().map(String::trim).filter(String::isNotEmpty).joinToString(" ")
    if (text.isEmpty()) return null
    if (' ' !in text) {
        val lower = text.lowercase()
        if (KEPT.any(lower::startsWith)) return text
        val host = lower.substringBefore('/').substringBefore('?').substringBefore('#')
        val name = host.substringBeforeLast(':')
        if (name == "localhost" || Patterns.IP_ADDRESS.matcher(name).matches()) return "http://$text"
        if ('.' in name && '@' !in host && Patterns.DOMAIN_NAME.matcher(name).matches()) return "https://$text"
    }
    return searchFor(text)
}

private val KEPT = listOf("http://", "https://", "about:", "data:", "moz-extension:", "view-source:")

fun searchFor(text: String) = Settings.search.address.replace("{q}", URLEncoder.encode(text, "UTF-8"))

fun isWeb(url: String) = url.startsWith("https://") || url.startsWith("http://")

fun hostOf(url: String): String = if (!isWeb(url)) "" else
    url.substringAfter("://").substringBefore('/').substringBefore('?').substringBefore('#').substringAfterLast('@').substringBefore(':').lowercase()

/** An address to read: letters instead of `%C3%BC`. */
fun readable(url: String): String {
    val short = url.substringAfter("://").removePrefix("www.").trimEnd('/')
    return if ('%' in short) android.net.Uri.decode(short).takeIf { '\uFFFD' !in it } ?: short else short
}

/** The host as it is shown: without the part that says nothing. */
fun shortHost(url: String) = hostOf(url).removePrefix("www.").ifEmpty { url.take(60) }
