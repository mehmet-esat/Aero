package aero

import android.content.Intent
import android.graphics.BitmapFactory
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

class Site(val url: String, val name: String)

/** What the home page opens with one tap. At most five: more do not fit beside each other. */
object Sites {
    const val MOST = 5
    private val first = listOf(
        Site("https://www.google.com/", "Google"), Site("https://www.youtube.com/", "YouTube"),
        Site("https://${tr("tr", "en")}.wikipedia.org/", tr("Vikipedi", "Wikipedia")), Site("https://github.com/", "GitHub"),
    )
    val all get() = if (Settings.sites.isEmpty()) first else Settings.sites.lines().filter { '\t' in it }.map { Site(it.substringBefore('\t'), it.substringAfter('\t')) }
    private fun save(list: List<Site>) { Settings.sites = list.joinToString("\n") { "${it.url}\t${it.name}" }.ifEmpty { "-" } }
    fun add(url: String, name: String): Boolean {
        val now = all.filter { it.url != url }
        if (now.size >= MOST) return false
        save(now + Site(url, name.replace(Regex("\\s+"), " ").take(40)))
        return true
    }
    fun remove(site: Site) = save(all.filter { it.url != site.url })
}

val PHOTOS = listOf("glacier", "lake", "valley", "bay", "forest", "bamboo", "waterfall", "desert", "sunset", "bridge", "village", "tree", "earth", "nebula", "orbit")

@Composable
fun photo(name: String, less: Int = 1): ImageBitmap? = produceState<ImageBitmap?>(null, name) {
    value = withContext(Dispatchers.IO) {
        runCatching { app.assets.open("photos/$name.webp").use { BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = less }) }?.asImageBitmap() }.getOrNull()
    }
}.value

@Composable
fun Home(tab: Tab) {
    val wide = LocalConfiguration.current.let { it.screenWidthDp > it.screenHeightDp }
    Box(Modifier.fillMaxSize().background(Look.ground)) {
        if (!tab.private) {
            photo(Settings.photo)?.let { Image(it, null, Modifier.fillMaxSize(), BiasAlignment(-0.1f, 0f), ContentScale.Crop) }
            Box(Modifier.fillMaxSize().background(Shade))
        }
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding().padding(bottom = BAR_SPACE), horizontalAlignment = Alignment.CenterHorizontally) {
            if (tab.private) Private() else if (Settings.clock) Clock(wide)
            Spacer(Modifier.weight(1f))
            if (!tab.private) { Offer(); Dock() }
        }
    }
}

@Composable
private fun Clock(wide: Boolean) {
    val now by produceState(LocalDateTime.now()) { while (true) { delay(1000L * (60 - value.second).coerceAtLeast(1)); value = LocalDateTime.now() } }
    val twelve = !android.text.format.DateFormat.is24HourFormat(app)
    val shadow = Shadow(Color(0x66000000), blurRadius = 18f)
    Spacer(Modifier.height(if (wide) 4.dp else 62.dp))
    Say(now.format(DateTimeFormatter.ofPattern(if (twelve) "h:mm" else "HH:mm")), style = Body.copy(fontFamily = ClockFont, fontWeight = FontWeight.Medium, fontSize = if (wide) 76.sp else 138.sp, lineHeight = if (wide) 78.sp else 140.sp, letterSpacing = (-0.02).sp, color = Color.White, shadow = shadow), lines = 1)
    Say(now.format(DateTimeFormatter.ofPattern(tr("d MMMM EEEE", "EEEE, MMMM d"), Locale.getDefault())), style = Body.copy(fontSize = 19.sp, fontWeight = FontWeight.Medium, color = Color.White, shadow = shadow))
}

@Composable
private fun Private() = Column(Modifier.padding(start = 32.dp, end = 32.dp, top = 72.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
    Glyph(Glyph.mask, 44.dp, Look.accent)
    Say(tr("Gizli sekme", "Private tab"), style = Head)
    Say(tr(
        "Geçmiş, çerezler ve simgeler bu telefonda kalmaz. İndirdiğin dosyalar ve yer imlerin kalır. Girdiğin siteler ve internet sağlayıcın seni yine görebilir.",
        "History, cookies and icons do not stay on this phone. Downloaded files and bookmarks do. Websites and your internet provider can still see you.",
    ), style = Small.copy(fontSize = 16.sp, lineHeight = 22.sp))
    Say(tr("Eklentiler burada yalnızca sen izin verirsen çalışır.", "Extensions work here only if you allow them to."), style = Small.copy(fontSize = 16.sp, lineHeight = 22.sp))
}

/** Until it is installed or sent away: the one extension almost everybody wants. */
@Composable
private fun Offer() {
    if (!Settings.offerBlocker || !Extensions.ready || Extensions.all.any { it.id == Extensions.BLOCKER }) return
    val busy = Extensions.busy.isNotEmpty()
    Row(
        Modifier.padding(horizontal = 14.dp).fillMaxWidth().widthIn(max = 560.dp).clip(RoundedCornerShape(24.dp)).background(Look.ground.copy(alpha = 0.92f)).padding(start = 18.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Say(tr("Reklamları engelle", "Block ads"), style = Body.copy(fontWeight = FontWeight.Medium))
            Say(tr("uBlock Origin, ücretsiz eklenti", "uBlock Origin, a free extension"), style = Small, lines = 1)
        }
        Action(if (busy) tr("Kuruluyor", "Installing") else tr("Kur", "Install"), strong = !busy) { if (!busy) Extensions.installBlocker() }
        Touch(Glyph.close, tr("Bir daha gösterme", "Do not show again"), tint = Look.quiet) { Settings.offerBlocker = false }
    }
    Spacer(Modifier.height(18.dp))
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Dock() {
    var ask by remember { mutableStateOf<Site?>(null) }
    val sites = Sites.all
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 18.dp), Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally)) {
        sites.forEach { site ->
            Box(
                Modifier.size(58.dp).clip(CircleShape).background(Color.White)
                    .combinedClickable(onLongClick = { ask = site }, onLongClickLabel = tr("Kaldır", "Remove")) { Browser.current?.let { Browser.load(it, site.url) } }
                    .semantics { contentDescription = site.name },
                Alignment.Center,
            ) { Box(Modifier.size(30.dp)) { SiteIconOnWhite(site) } }
        }
        if (sites.size < Sites.MOST) Box(
            Modifier.size(58.dp).clip(CircleShape).background(Look.ground.copy(alpha = 0.72f)).combinedClickable { add() }.semantics { contentDescription = tr("Site ekle", "Add a site") },
            Alignment.Center,
        ) { Glyph(Glyph.plus) }
    }
    ask?.let { site ->
        LaunchedEffect(site) {
            ask = null
            Ui.ask(tr("${site.name} ana sayfadan kaldırılsın mı?", "Remove ${site.name} from the home page?"), null, tr("Kaldır", "Remove")) { Sites.remove(site) }
        }
    }
}

@Composable
private fun SiteIconOnWhite(site: Site) {
    val icon by produceState<android.graphics.Bitmap?>(null, site.url) { value = Icons.of(site.url) }
    val it = icon
    if (it != null) Image(it.asImageBitmap(), null, Modifier.fillMaxSize().clip(RoundedCornerShape(6.dp)))
    else Box(Modifier.fillMaxSize(), Alignment.Center) { Say(site.name.take(1).uppercase(), style = Body.copy(fontSize = 22.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold, color = Color(0xff2b2a2d))) }
}

private fun add() {
    val address = mutableStateOf("")
    Ui.ask(tr("Ana sayfaya site ekle", "Add a site to the home page"), null, tr("Ekle", "Add"), body = { Field(address, tr("ornek.com", "example.com")) }) {
        val url = resolve(address.value)
        if (url != null && address.value.trim().contains('.')) Sites.add(url, shortHost(url).substringBeforeLast('.').replaceFirstChar(Char::uppercase))
        else Ui.notice(tr("Bu bir site adresine benzemiyor", "This does not look like an address"))
    }
}
