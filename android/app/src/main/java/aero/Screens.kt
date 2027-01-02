package aero

import android.app.role.RoleManager
import android.content.Intent
import android.text.format.DateUtils
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.mozilla.geckoview.StorageController
import org.mozilla.geckoview.WebExtension

fun Modifier.focusRequesterSafe(focus: FocusRequester) = focusRequester(focus)
private fun close() { Ui.screen = null }

// Address

/** The field is where the bar was; what fits stands above it, the best next to the thumb. */
@Composable
fun Address(tab: Tab) {
    val first = tab.url.takeIf { isWeb(it) }.orEmpty()
    var text by remember { mutableStateOf(TextFieldValue(first, TextRange(0, first.length))) }
    val focus = remember { FocusRequester() }
    val typed = text.text.trim()
    val fresh = typed.isEmpty() || typed == first
    val found by produceState(emptyList<Entry>(), typed) {
        value = withContext(Dispatchers.IO) { Browser.store.suggest(if (fresh) "" else typed, 12) }
    }
    val open = if (fresh) emptyList() else Browser.tabs.filter { it !== tab && !it.home && it.private == tab.private && (typed.lowercase() in it.url.lowercase() || typed.lowercase() in it.title.lowercase()) }.take(3)
    fun go(url: String?) { if (url != null) { close(); Browser.load(tab, url) } }
    LaunchedEffect(Unit) { focus.requestFocus() }

    Column(Modifier.fillMaxSize().background(Look.ground).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) { close() }.statusBarsPadding().navigationBarsPadding().imePadding()) {
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), reverseLayout = true, contentPadding = PaddingValues(vertical = 8.dp)) {
            if (!fresh) item(key = "search") { Line(typed, under = tr("${Settings.search.label} ile ara", "Search with ${Settings.search.label}"), start = { Glyph(Glyph.find, tint = Look.accent) }) { go(searchFor(typed)) } }
            items(open, key = { "tab${it.id}" }) { t -> Line(t.name, under = tr("Açık sekmeye geç", "Switch to the open tab"), start = { SiteIcon(t.icon, t.name) }) { close(); Browser.select(t) } }
            items(found, key = { it.url }) { e ->
                Line(e.title.ifEmpty { shortHost(e.url) }, under = readable(e.url), start = { SiteIconKept(e) }, end = {
                    Touch(Glyph.fill, tr("Alana yaz", "Put into the field"), tint = Look.quiet) { text = TextFieldValue(e.url, TextRange(e.url.length)) }
                }) { go(e.url) }
            }
        }
        Row(
            Modifier.padding(horizontal = 12.dp, vertical = 8.dp).fillMaxWidth().height(56.dp).clip(RoundedCornerShape(28.dp)).background(Look.raised).border(1.5.dp, Look.accent, RoundedCornerShape(28.dp)).padding(start = 20.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            BasicTextField(
                text, { text = it }, Modifier.weight(1f).focusRequester(focus), textStyle = Body.copy(fontSize = 17.sp), singleLine = true, cursorBrush = SolidColor(Look.accent),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go, autoCorrectEnabled = !tab.private),
                keyboardActions = KeyboardActions(onGo = { go(resolve(text.text)) }),
                decorationBox = { inner -> Box(contentAlignment = Alignment.CenterStart) { if (text.text.isEmpty()) Say(tr("Ara veya adres gir", "Search or enter an address"), style = Body.copy(fontSize = 17.sp, color = Look.quiet), lines = 1); inner() } },
            )
            if (text.text.isNotEmpty()) Touch(Glyph.close, tr("Sil", "Clear"), tint = Look.quiet) { text = TextFieldValue("") }
            else Touch(Glyph.down, tr("Kapat", "Close"), tint = Look.quiet) { close() }
        }
    }
}

@Composable
private fun SiteIconKept(e: Entry) = SiteIconOf(e.url, e.title.ifEmpty { shortHost(e.url) })

// Tabs

@Composable
fun Tabs() {
    var private by remember { mutableStateOf(Browser.current?.private == true) }
    var held by remember { mutableStateOf<Tab?>(null) }
    val shown = Browser.tabs.filter { it.private == private }
    val rows: List<Any> = buildList {
        // The newest is at the bottom, next to the thumb; a group stands where its newest tab is.
        val seen = HashSet<Long>()
        for (t in shown.asReversed()) {
            val g = Browser.groups.firstOrNull { it.id == t.group }
            if (g == null) add(t) else if (seen.add(g.id)) { addAll(shown.filter { it.group == g.id }.asReversed()); add(g) }
        }
    }
    val list = rememberLazyListState(rows.indexOf(Browser.current as Any?).coerceAtLeast(0).let { if (it > 4) it - 2 else 0 })
    Column(Modifier.fillMaxSize().background(Look.ground).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) {}.statusBarsPadding().navigationBarsPadding()) {
        Row(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 6.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Words(listOf(tr("Sekmeler", "Tabs"), tr("Gizli", "Private")), if (private) 1 else 0, Modifier.weight(1f)) { private = it == 1 }
            if (shown.isNotEmpty()) Touch(Glyph.more, tr("Hepsini kapat", "Close all")) {
                Ui.ask(tr("${shown.size} sekme kapatılsın mı?", "Close ${shown.size} tabs?"), tr("Bu geri alınamaz.", "This cannot be undone."), tr("${shown.size} sekmeyi kapat", "Close ${shown.size} tabs")) { Browser.closeAll(private); close() }
            }
        }
        Box(Modifier.weight(1f).fillMaxWidth(), Alignment.BottomCenter) {
            if (shown.isEmpty()) Nothing(tr("Gizli sekme yok", "No private tabs"), tr("Gizli sekmelerde gezdiklerin geçmişe yazılmaz.", "What you visit in private tabs is not kept in the history."), Modifier.align(Alignment.Center))
            LazyColumn(Modifier.fillMaxWidth(), list, reverseLayout = true, contentPadding = PaddingValues(vertical = 8.dp)) {
                items(rows, key = { if (it is Tab) it.id else "g${(it as Group).id}" }) { row ->
                    if (row is Group) GroupHead(row) else TabRow(row as Tab) { held = row }
                }
            }
        }
        Row(Modifier.padding(horizontal = 12.dp, vertical = 8.dp).fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Action(if (private) tr("Yeni gizli sekme", "New private tab") else tr("Yeni sekme", "New tab"), Modifier.weight(1f).height(56.dp)) { close(); Browser.open("", private) }
            Touch(Glyph.close, tr("Kapat", "Close")) { close() }
        }
    }
    held?.let { tab -> GroupSheet(tab) { held = null } }
}

private fun colorOf(g: Group) = ACCENTS[(g.color + 1) % ACCENTS.size].second

@Composable
private fun GroupHead(g: Group) = Row(Modifier.fillMaxWidth().padding(start = 22.dp, end = 12.dp, top = 14.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
    Box(Modifier.clip(RoundedCornerShape(10.dp)).background(colorOf(g)).clickable(role = Role.Button, onClickLabel = tr("Adını değiştir", "Rename")) {
        val name = mutableStateOf(g.name)
        Ui.ask(tr("Grubun adı", "Name of the group"), null, tr("Kaydet", "Save"), body = { Field(name, tr("Ad", "Name")) }) { if (name.value.isNotBlank()) { g.name = name.value.trim(); Browser.save() } }
    }.padding(horizontal = 12.dp, vertical = 5.dp)) { Say(g.name, style = Body.copy(fontWeight = FontWeight.SemiBold, color = Color(0xff201a18)), lines = 1) }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun TabRow(tab: Tab, hold: () -> Unit) {
    val here = tab === Browser.current
    val group = Browser.groups.firstOrNull { it.id == tab.group }
    Row(
        Modifier.padding(horizontal = 10.dp, vertical = 1.dp).fillMaxWidth().heightIn(min = 62.dp).clip(RoundedCornerShape(18.dp)).background(if (here) Look.raised else Color.Transparent)
            .combinedClickable(onLongClick = hold, onLongClickLabel = tr("Gruba taşı", "Move to a group")) { Browser.select(tab); close() }.padding(start = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(3.dp, 30.dp).clip(CircleShape).background(group?.let(::colorOf) ?: Color.Transparent))
        Spacer(Modifier.width(11.dp))
        if (tab.home) Glyph(if (tab.private) Glyph.mask else Glyph.home, 28.dp, Look.quiet) else SiteIcon(tab.icon, tab.name)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Say(tab.name, style = Body.copy(fontWeight = if (here) FontWeight.Medium else FontWeight.Normal), lines = 1)
            if (!tab.home) Say(if (tab.playing) tr("Oynuyor, ${shortHost(tab.url)}", "Playing, ${shortHost(tab.url)}") else shortHost(tab.url), style = Small, lines = 1)
        }
        Touch(Glyph.close, tr("${tab.name} sekmesini kapat", "Close ${tab.name}"), tint = Look.quiet) {
            Browser.close(tab)
            Ui.notice(tr("Kapatıldı: ${tab.name}", "Closed: ${tab.name}"), tr("Geri al", "Undo")) { Browser.undoClose() }
        }
    }
}

@Composable
private fun GroupSheet(tab: Tab, done: () -> Unit) = Bottom(done) {
    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 12.dp)) {
        Say(tab.name, Modifier.padding(horizontal = 22.dp).padding(bottom = 8.dp), Small, 1)
        Line(tr("Yeni grup", "New group"), start = { Glyph(Glyph.plus) }) {
            done()
            val name = mutableStateOf("")
            Ui.ask(tr("Grubun adı", "Name of the group"), null, tr("Oluştur", "Create"), body = { Field(name, tr("Ad", "Name")) }) { Browser.group(tab, name.value.trim().ifEmpty { tr("Grup", "Group") }) }
        }
        Browser.groups.forEach { g ->
            Line(g.name, start = { Box(Modifier.size(20.dp).clip(CircleShape).background(colorOf(g))) }, end = { if (tab.group == g.id) Glyph(Glyph.check, tint = Look.accent) }) { done(); Browser.move(tab, g) }
        }
        if (tab.group != null) Line(tr("Gruptan çıkar", "Take out of the group"), start = { Glyph(Glyph.close) }) { done(); Browser.move(tab, null) }
    }
}

// Extensions

@Composable
fun ExtensionsScreen() {
    val text = remember { mutableStateOf("") }
    var offers by remember { mutableStateOf<List<Offer>?>(null) }
    var failed by remember { mutableStateOf(false) }
    var page by remember { mutableIntStateOf(1) }
    var more by remember { mutableStateOf(false) }
    var again by remember { mutableIntStateOf(0) }
    var open by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(text.value, again) {
        failed = false
        offers = null
        page = 1
        if (text.value.isNotEmpty()) delay(350)
        runCatching { Extensions.search(text.value, 1) }.onSuccess { offers = it; more = it.size == 25 }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it; failed = true }
    }
    Sheet(tr("Eklentiler", "Extensions"), ::close) {
        LazyColumn(Modifier.weight(1f)) {
            if (text.value.isEmpty() && Extensions.all.isNotEmpty()) {
                item { Part(tr("Kurulu", "Installed")) }
                items(Extensions.all.toList(), key = { it.id }) { ext ->
                    Line(ext.metaData.name.orEmpty(), under = if (ext.metaData.enabled) tr("Sürüm ${ext.metaData.version}", "Version ${ext.metaData.version}") else tr("Kapalı", "Off"),
                        start = { SiteIcon(Extensions.icons[ext.id], ext.metaData.name.orEmpty()) }, end = { Flip(ext.metaData.enabled) { Extensions.enable(ext, it) } }) { open = ext.id }
                }
            }
            item { Part(if (text.value.isEmpty()) tr("Mozilla'nın önerdikleri", "Recommended by Mozilla") else tr("Mağazada bulunanlar", "Found in the store")) }
            val list = offers
            when {
                failed -> item { Nothing(tr("Mağazaya ulaşılamadı", "The store cannot be reached"), tr("Kurulu eklentiler çalışmaya devam eder.", "Installed extensions keep working."), button = tr("Yeniden dene", "Try again")) { again++ } }
                list == null -> item { Box(Modifier.fillMaxWidth().padding(40.dp), Alignment.Center) { CircularProgressIndicator(color = Look.accent, strokeWidth = 2.dp) } }
                list.isEmpty() -> item { Nothing(tr("Sonuç yok", "Nothing found"), tr("\"${text.value}\" için Android'de çalışan bir eklenti bulunamadı.", "No extension for Android matches \"${text.value}\"."), button = tr("Aramayı temizle", "Clear the search")) { text.value = "" } }
                else -> {
                    items(list, key = { "offer" + it.id }) { OfferRow(it) }
                    if (more) item {
                        LaunchedEffect(page) {
                            runCatching { Extensions.search(text.value, page + 1) }.onSuccess { new ->
                                val known = list.map { it.id }.toSet()
                                offers = list + new.filter { it.id !in known }
                                more = new.size == 25
                                page++
                            }.onFailure { more = false }
                        }
                    }
                }
            }
        }
        Field(text, tr("Eklenti ara", "Search extensions"), Modifier.padding(horizontal = 12.dp, vertical = 2.dp), action = ImeAction.Search)
    }
    Extensions.all.firstOrNull { it.id == open }?.let { Details(it) { open = null } }
}

@Composable
private fun OfferRow(o: Offer) {
    val icon by produceState<android.graphics.Bitmap?>(null, o.icon) { value = withContext(Dispatchers.IO) { Icons.download(o.icon) } }
    val has = Extensions.all.any { it.id == o.id }
    Row(Modifier.fillMaxWidth().padding(start = 22.dp, end = 12.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(44.dp)) { SiteIcon(icon, o.name) }
        Column(Modifier.weight(1f)) {
            Say(o.name, lines = 1)
            Say(o.summary, style = Small, lines = 2)
            val users = java.text.NumberFormat.getIntegerInstance().format(o.users)
            Say(tr("$users kullanıcı", "$users users") + if (o.recommended) tr(", Mozilla öneriyor", ", recommended by Mozilla") else "", style = Small.copy(color = Look.quiet.copy(alpha = 0.8f)), lines = 1)
        }
        Spacer(Modifier.width(6.dp))
        when {
            has -> Box(Modifier.size(48.dp).semantics { contentDescription = tr("Kurulu", "Installed") }, Alignment.Center) { Glyph(Glyph.check, tint = Look.accent) }
            o.id in Extensions.busy -> Box(Modifier.size(48.dp), Alignment.Center) { CircularProgressIndicator(Modifier.size(22.dp), Look.accent, 2.dp) }
            else -> Action(tr("Kur", "Install"), strong = false) { Extensions.install(o.id, o.file) }
        }
    }
}

@Composable
private fun Details(ext: WebExtension, done: () -> Unit) = Bottom(done) {
    val m = ext.metaData
    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 12.dp)) {
        Row(Modifier.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            SiteIcon(Extensions.icons[ext.id], m.name.orEmpty(), 40.dp)
            Column(Modifier.padding(start = 14.dp)) { Say(m.name.orEmpty(), style = Body.copy(fontSize = 20.sp, lineHeight = 25.sp, fontWeight = FontWeight.Medium), lines = 2); Say(tr("Sürüm ${m.version}", "Version ${m.version}"), style = Small) }
        }
        if (!m.description.isNullOrEmpty()) Say(m.description!!, Modifier.padding(horizontal = 22.dp, vertical = 12.dp), Small)
        Toggle(tr("Açık", "On"), m.enabled) { Extensions.enable(ext, it) }
        Toggle(tr("Gizli sekmelerde çalışsın", "Run in private tabs"), m.allowedInPrivateBrowsing) { Extensions.private(ext, it) }
        if (m.optionsPageUrl != null && m.enabled) Line(tr("Eklentinin ayarları", "Settings of the extension"), end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) { done(); Extensions.options(ext) }
        if (!m.amoListingUrl.isNullOrEmpty()) Line(tr("Mağazadaki sayfası", "Its page in the store"), end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) { done(); close(); Browser.open(m.amoListingUrl!!) }
        Part(tr("İzinler", "Permissions"))
        Say(Extensions.wanted(m.requiredPermissions + m.grantedOptionalPermissions, m.requiredOrigins + m.grantedOptionalOrigins, m.requiredDataCollectionPermissions), Modifier.padding(horizontal = 22.dp, vertical = 4.dp), Small)
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(role = Role.Button) {
            Ui.ask(tr("${m.name} kaldırılsın mı?", "Remove ${m.name}?"), tr("Eklentinin ayarları ve verileri de silinir.", "Its settings and data are deleted as well."), tr("Kaldır", "Remove")) { done(); Extensions.remove(ext) }
        }.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) { Say(tr("Eklentiyi kaldır", "Remove extension"), style = Body.copy(color = Look.bad)) }
    }
}

// Bookmarks, history, downloads

object Library {
    enum class Part { Bookmarks, History, Downloads }
    var at by mutableStateOf(Part.Bookmarks)
}

@Composable
fun Library() {
    val text = remember { mutableStateOf("") }
    var changed by remember { mutableIntStateOf(0) }
    val part = Library.at
    Sheet(tr("Kitaplık", "Library"), ::close, end = {
        if (part == Library.Part.History) Touch(Glyph.more, tr("Geçmişi temizle", "Clear history")) { Ui.screen = Screen.Settings; clearAll() }
    }) {
        Words(listOf(tr("Yer imleri", "Bookmarks"), tr("Geçmiş", "History"), tr("İndirilenler", "Downloads")), part.ordinal) { Library.at = Library.Part.entries[it]; text.value = "" }
        if (part == Library.Part.Downloads) return@Sheet DownloadList(Modifier.weight(1f))
        val rows by produceState<List<Entry>?>(null, part, text.value, changed) {
            value = withContext(Dispatchers.IO) { if (part == Library.Part.History) Browser.store.history(text.value) else Browser.store.bookmarks(text.value) }
        }
        val list = rows
        LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            if (list != null && list.isEmpty()) item {
                if (text.value.isNotEmpty()) Nothing(tr("Sonuç yok", "Nothing found"), tr("\"${text.value}\" bulunamadı.", "\"${text.value}\" was not found."), button = tr("Aramayı temizle", "Clear the search")) { text.value = "" }
                else if (part == Library.Part.History) Nothing(tr("Geçmiş boş", "No history"), tr("Gezdiğin sayfalar burada durur.", "Pages you visit are kept here."))
                else Nothing(tr("Yer imi yok", "No bookmarks"), tr("Bir sayfadayken menüdeki yıldıza dokun, burada dursun.", "Tap the star in the menu of a page to keep it here."))
            }
            var day = ""
            list.orEmpty().forEach { e ->
                val its = if (part == Library.Part.History) DateUtils.getRelativeTimeSpanString(e.at, System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS, DateUtils.FORMAT_SHOW_DATE).toString() else ""
                if (its != day) { day = its; item(key = "day$its") { Part(its) } }
                item(key = e.url) {
                    Line(e.title.ifEmpty { shortHost(e.url) }, under = readable(e.url), start = { SiteIconKept(e) }, end = {
                        Touch(Glyph.close, tr("Kaldır", "Remove"), tint = Look.quiet) {
                            if (part == Library.Part.History) Browser.store.forget(e.url) else {
                                Browser.store.removeBookmark(e.url)
                                Ui.notice(tr("Yer imi kaldırıldı", "Bookmark removed"), tr("Geri al", "Undo")) { Browser.store.bookmark(e.url, e.title); changed++ }
                            }
                            changed++
                        }
                    }) { close(); Browser.current?.let { Browser.load(it, e.url) } }
                }
            }
        }
        Field(text, tr("Ara", "Search"), Modifier.padding(horizontal = 12.dp, vertical = 2.dp), action = ImeAction.Search)
    }
}

@Composable
private fun DownloadList(modifier: Modifier) = LazyColumn(modifier.fillMaxWidth()) {
    if (Downloads.all.isEmpty()) item { Nothing(tr("İndirilen dosya yok", "No downloads"), tr("İndirdiklerin telefonun İndirilenler klasörüne de kaydedilir.", "Files are also in the Downloads folder of the phone.")) }
    items(Downloads.all.toList(), key = { it.id }) { d ->
        val under = when (d.status) {
            Download.Status.Running -> if (d.total > 0) "${size(d.done)} / ${size(d.total)}" else size(d.done)
            Download.Status.Done -> size(d.done) + ", " + DateUtils.getRelativeTimeSpanString(d.at)
            Download.Status.Failed -> tr("Yarım kaldı", "Broken off")
        }
        Line(d.name, under = under, start = {
            if (d.status == Download.Status.Running) CircularProgressIndicator({ if (d.total > 0) d.done / d.total.toFloat() else 0.3f }, Modifier.size(24.dp), Look.accent, 2.5.dp, Look.raised) else Glyph(Glyph.download, tint = if (d.status == Download.Status.Failed) Look.bad else Look.text)
        }, end = {
            Touch(Glyph.close, if (d.status == Download.Status.Running) tr("İndirmeyi durdur", "Stop the download") else tr("Listeden çıkar", "Take off the list"), tint = Look.quiet) { Downloads.forget(d) }
        }) { if (d.status == Download.Status.Done) Downloads.open(d) }
    }
}

// Settings

private fun clearAll() {
    val history = mutableStateOf(true)
    val cookies = mutableStateOf(false)
    val cache = mutableStateOf(true)
    Ui.ask(tr("Tarama verilerini sil", "Delete browsing data"), null, tr("Seçilenleri sil", "Delete selected"), body = {
        @Composable fun Row(text: String, state: MutableState<Boolean>) = Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable { state.value = !state.value }, verticalAlignment = Alignment.CenterVertically) { Say(text, Modifier.weight(1f)); Flip(state.value) { state.value = it } }
        Row(tr("Geçmiş", "History"), history)
        Row(tr("Önbellek", "Cache"), cache)
        Row(tr("Çerezler (sitelerden çıkış yapılır)", "Cookies (signs you out of sites)"), cookies)
    }) {
        if (history.value) { Browser.store.forgetHistory(); Icons.forget() }
        var what = 0L
        if (cache.value) what = what or StorageController.ClearFlags.ALL_CACHES
        if (cookies.value) what = what or StorageController.ClearFlags.COOKIES or StorageController.ClearFlags.DOM_STORAGES or StorageController.ClearFlags.AUTH_SESSIONS
        if (what != 0L) Browser.runtime.storageController.clearData(what).accept({ Ui.notice(tr("Silindi", "Deleted")) }, { Ui.notice(tr("Silinemedi", "Could not be deleted")) })
        else if (history.value) Ui.notice(tr("Silindi", "Deleted"))
    }
}

@Composable
fun SettingsScreen() = Sheet(tr("Ayarlar", "Settings"), ::close) {
    val roles = app.getSystemService(RoleManager::class.java)
    var own by remember { mutableStateOf(roles.isRoleHeld(RoleManager.ROLE_BROWSER)) }
    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(bottom = 20.dp)) {
        if (!own && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) Line(tr("Varsayılan tarayıcı yap", "Make Aero the default browser"), under = tr("Bağlantılar Aero'da açılır", "Links open in Aero"), end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) {
            MainActivity.now?.forResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER)) { own = roles.isRoleHeld(RoleManager.ROLE_BROWSER) }
        }
        Part(tr("Görünüm", "Appearance"))
        LazyRow(contentPadding = PaddingValues(horizontal = 22.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(PHOTOS) { name ->
                val on = Settings.photo == name
                Box(Modifier.size(84.dp, 128.dp).clip(RoundedCornerShape(16.dp)).background(Look.raised).border(if (on) 2.5.dp else 0.dp, if (on) Look.accent else Color.Transparent, RoundedCornerShape(16.dp)).clickable(role = Role.RadioButton) { Settings.photo = name }.semantics { contentDescription = name }) {
                    photo(name, 4)?.let { Image(it, null, Modifier.fillMaxSize().padding(if (on) 5.dp else 0.dp).clip(RoundedCornerShape(if (on) 11.dp else 16.dp)), contentScale = ContentScale.Crop) }
                }
            }
        }
        LazyRow(contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
            items(ACCENTS.size) { i ->
                val (name, color) = ACCENTS[i]
                Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.RadioButton) { Settings.accent = i }.semantics { contentDescription = name }, Alignment.Center) {
                    Box(Modifier.size(34.dp).clip(CircleShape).background(color), Alignment.Center) { if (Settings.accent == i) Glyph(Glyph.check, 20.dp, Color(0xff201a18)) }
                }
            }
        }
        Toggle(tr("Ana sayfada saat", "Clock on the home page"), Settings.clock) { Settings.clock = it }
        Part(tr("Arama", "Search"))
        Search.entries.forEach { s -> Line(s.label, end = { if (Settings.search == s) Glyph(Glyph.check, tint = Look.accent) else Spacer(Modifier.size(24.dp)) }) { Settings.search = s } }
        Part(tr("Gizlilik ve güvenlik", "Privacy and security"))
        Toggle(tr("İzleyicileri engelle", "Block trackers"), Settings.trackers, tr("Bir site bozuk görünürse kapatıp dene", "If a site looks broken, try without")) { Settings.trackers = it; Browser.applySettings() }
        Toggle(tr("Sahte ve zararlı sitelerde uyar", "Warn of fake and harmful sites"), Settings.guard, tr("Adresler telefonundan çıkmaz, liste burada tutulur", "Addresses never leave the phone; the list is kept here")) { Settings.guard = it }
        Toggle(tr("Yalnızca şifreli bağlantı", "Encrypted connections only"), Settings.httpsOnly, tr("Şifresiz siteler açılmaz", "Sites without encryption do not open")) { Settings.httpsOnly = it; Browser.applySettings() }
        Line(tr("Tarama verilerini sil", "Delete browsing data"), end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) { clearAll() }
        Part(tr("Eklentiler", "Extensions"))
        Line(tr("Eklentileri yönet", "Manage extensions"), under = if (Extensions.all.isEmpty()) tr("Kurulu eklenti yok", "None installed") else tr("${Extensions.all.size} eklenti kurulu", "${Extensions.all.size} installed"), end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) { Ui.screen = Screen.Extensions }
        Part("Aero ${BuildConfig.VERSION_NAME}")
        Line(tr("Güncellemeleri denetle", "Look for updates"), under = if (Updates.state == Updates.State.Looking) tr("Denetleniyor", "Looking") else Updates.new?.let { tr("${it.version} hazır, kurmak için dokun", "${it.version} is ready, tap to install") }) { if (Updates.new != null) Updates.install() else Updates.look(true) }
        Line(tr("Kaynak kodu", "Source code"), under = "github.com/mehmet-esat/Aero") { close(); Browser.open("https://github.com/mehmet-esat/Aero") }
        Say(tr("Motor: GeckoView ${org.mozilla.geckoview.BuildConfig.MOZILLA_VERSION} (Mozilla, MPL 2.0). Fotoğraflar Unsplash ve NASA'dan, yazı tipi Barlow (OFL).", "Engine: GeckoView ${org.mozilla.geckoview.BuildConfig.MOZILLA_VERSION} (Mozilla, MPL 2.0). Photos from Unsplash and NASA, typeface Barlow (OFL)."), Modifier.padding(horizontal = 22.dp, vertical = 8.dp), Small)
    }
}
