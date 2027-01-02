package aero

import android.graphics.Color as Paint
import android.view.MotionEvent
import android.view.ViewGroup
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.*
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoView

private val BAR = 56.dp
/** The bar and the air around it. */
val BAR_SPACE = 72.dp

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Aero() = Theme {
    val tab = Browser.current ?: return@Theme
    val activity = LocalActivity.current
    val typing = WindowInsets.isImeVisible

    BackHandler {
        when {
            Ui.fullscreen -> tab.session?.exitFullScreen()
            Ui.find -> closeFind(tab)
            Ui.screen != null -> Ui.screen = null
            !Browser.back() -> activity?.moveTaskToBack(true)
        }
    }
    // Nobody reads a private page in the list of recent apps.
    LaunchedEffect(tab.private) {
        val secret = android.view.WindowManager.LayoutParams.FLAG_SECURE
        activity?.window?.run { if (tab.private) addFlags(secret) else clearFlags(secret) }
    }
    LaunchedEffect(Ui.fullscreen) {
        val window = activity?.window ?: return@LaunchedEffect
        WindowCompat.getInsetsController(window, window.decorView).run {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (Ui.fullscreen) hide(WindowInsetsCompat.Type.systemBars()) else show(WindowInsetsCompat.Type.systemBars())
        }
    }

    Box(Modifier.fillMaxSize().background(Look.ground)) {
        Page(tab, typing)
        if (tab.home) Home(tab)
        tab.danger?.let { (url, danger) -> Warning(tab, url, danger) }
        if (tab.error != null && tab.danger == null) Failed(tab)
        if (!Ui.fullscreen) Box(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().imePadding()) {
            if (Ui.find) FindBar(tab) else if (!typing || tab.home) Bar(tab)
        }
        AnimatedContent(
            Ui.screen, Modifier.fillMaxSize(), label = "screen",
            transitionSpec = {
                if (targetState != null) (fadeIn(tween(160)) + slideInVertically(tween(240)) { it / 14 }) togetherWith fadeOut(tween(120))
                else fadeIn(tween(1)) togetherWith (fadeOut(tween(140)) + slideOutVertically(tween(160)) { it / 14 })
            },
        ) {
            when (it) {
                null -> Box(Modifier)
                Screen.Address -> Address(tab)
                Screen.Tabs -> Tabs()
                Screen.Extensions -> ExtensionsScreen()
                Screen.Library -> Library()
                Screen.Settings -> SettingsScreen()
            }
        }
        Said(Modifier.align(Alignment.BottomCenter))
    }
    if (Ui.menu) Menu(tab)
    Ui.pressed?.let { (at, element) -> Pressed(at, element) }
    Extensions.popup?.let { PopupSheet(it) }
    Ui.asks.firstOrNull { it.tab == null || it.tab === tab }?.let { Question(it) }
}

@Composable
private fun Page(tab: Tab, typing: Boolean) {
    val density = LocalDensity.current
    val space = with(density) { BAR_SPACE.roundToPx() }
    val covered = Ui.fullscreen || typing
    val hidden = if (covered) 1f else Ui.hidden
    Box(Modifier.fillMaxSize().then(if (Ui.fullscreen) Modifier.background(Color.Black) else Modifier.statusBarsPadding().navigationBarsPadding()).imePadding()) {
        AndroidView(
            { context ->
                GeckoView(context).apply {
                    layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                    coverUntilFirstPaint(Paint.rgb(21, 21, 23))
                    setAutofillEnabled(true)
                    setOnTouchListener { _, event -> if (event.actionMasked == MotionEvent.ACTION_UP) Browser.current?.touched = true; false }
                }
            },
            Modifier.fillMaxSize(),
            onRelease = { it.releaseSession() },
        ) { view ->
            val session = tab.session
            if (view.session !== session) {
                if (session != null && session.isOpen) view.setSession(session) else if (view.session != null) view.releaseSession()
            }
            view.setDynamicToolbarMaxHeight(if (Ui.fullscreen) 0 else space)
            view.setVerticalClipping((-space * hidden).toInt())
        }
    }
}

// The bar

@Composable
private fun Bar(tab: Tab) {
    val gone by animateFloatAsState(if (tab.home || tab.danger != null) 0f else Ui.hidden, tween(90), label = "bar")
    var drag by remember { mutableFloatStateOf(0f) }
    val shown by animateFloatAsState(tab.progress / 100f, tween(200), label = "progress")
    val accent = Look.accent
    Row(
        Modifier.padding(horizontal = 12.dp, vertical = 8.dp).widthIn(max = 640.dp).fillMaxWidth().height(BAR)
            .graphicsLayer { translationY = gone * 110.dp.toPx(); translationX = drag / 3 }
            .clip(RoundedCornerShape(28.dp)).background(if (tab.home && !tab.private) Look.ground.copy(alpha = 0.94f) else Look.raised)
            .drawWithContent {
                drawContent()
                if (tab.loading) drawRect(accent, Offset(0f, size.height - 3.dp.toPx()), Size(size.width * shown, 3.dp.toPx()))
            }
            // To the side: the next tab. Every tab can be reached through the number as well.
            .pointerInput(tab) {
                detectHorizontalDragGestures(onDragEnd = {
                    val same = Browser.tabs.filter { it.private == tab.private }
                    val to = same.getOrNull(same.indexOf(tab) + if (drag < 0) 1 else -1)
                    if (kotlin.math.abs(drag) > 90.dp.toPx() && to != null) Browser.select(to)
                    drag = 0f
                }, onDragCancel = { drag = 0f }) { _, by -> drag += by }
            },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f).fillMaxHeight().clickable(role = Role.Button, onClickLabel = tr("Ara veya adres gir", "Search or enter an address")) { Ui.screen = Screen.Address }.padding(start = 18.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (tab.home) {
                Glyph(if (tab.private) Glyph.mask else Glyph.find, 22.dp)
                Spacer(Modifier.width(12.dp))
                Say(tr("Ara veya adres gir", "Search or enter an address"), style = Body.copy(fontSize = 17.sp, color = Look.text.copy(alpha = 0.86f)), lines = 1)
            } else {
                val safe = tab.secure || tab.url.startsWith("moz-extension:") || tab.url.startsWith("about:")
                Box(Modifier.semantics { contentDescription = if (safe) tr("Bağlantı şifreli", "Encrypted connection") else tr("Bağlantı şifreli değil", "Connection is not encrypted") }) {
                    Glyph(if (tab.private) Glyph.mask else if (safe || tab.loading) Glyph.lock else Glyph.open, 20.dp, if (safe || tab.loading) Look.quiet else Look.bad)
                }
                Spacer(Modifier.width(12.dp))
                val name = if (tab.url.startsWith("moz-extension:")) tab.name else shortHost(tab.url)
                Say(name, style = Body.copy(fontSize = 17.sp), lines = 1)
            }
        }
        if (!tab.home) {
            if (tab.loading) Touch(Glyph.close, tr("Durdur", "Stop")) { tab.session?.stop(); tab.loading = false }
            else Touch(Glyph.reload, tr("Yenile", "Reload")) { reload(tab) }
        }
        val count = Browser.tabs.count { it.private == tab.private }
        Box(
            Modifier.size(48.dp).clip(RoundedCornerShape(24.dp)).clickable(role = Role.Button) { Ui.screen = Screen.Tabs }.semantics { contentDescription = tr("$count sekme", "$count tabs") },
            Alignment.Center,
        ) {
            Box(Modifier.size(25.dp).clip(RoundedCornerShape(8.dp)).background(Look.text).padding(1.7.dp).clip(RoundedCornerShape(6.5.dp)).background(Look.raised), Alignment.Center) {
                Say(if (count > 99) "99" else "$count", style = Body.copy(fontSize = 13.sp, lineHeight = 15.sp, fontWeight = FontWeight.SemiBold))
            }
        }
        Touch(Glyph.menu, tr("Menü", "Menu")) { Ui.menu = true }
        Spacer(Modifier.width(4.dp))
    }
}

fun reload(tab: Tab) {
    tab.error = null
    val session = tab.session
    if (session != null && session.isOpen) session.reload() else Browser.select(tab)
}

private fun closeFind(tab: Tab) { tab.session?.finder?.clear(); Ui.find = false; Ui.showBar() }

@Composable
private fun FindBar(tab: Tab) {
    val text = remember { mutableStateOf("") }
    var count by remember { mutableStateOf("") }
    val focus = remember { androidx.compose.ui.focus.FocusRequester() }
    fun go(how: Int) {
        val finder = tab.session?.finder ?: return
        finder.displayFlags = GeckoSession.FINDER_DISPLAY_HIGHLIGHT_ALL
        if (text.value.isEmpty()) { finder.clear(); count = ""; return }
        finder.find(text.value, how).accept { r -> count = if (r?.found == true) "${r.current}/${r.total}" else "0" }
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
    LaunchedEffect(text.value) { go(GeckoSession.FINDER_FIND_FORWARD) }
    Row(Modifier.fillMaxWidth().background(Look.ground).padding(horizontal = 10.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f), Alignment.CenterEnd) {
            Field(text, tr("Sayfada bul", "Find in page"), Modifier.then(Modifier).focusRequesterSafe(focus)) { go(GeckoSession.FINDER_FIND_FORWARD) }
            Say(count, Modifier.padding(end = 18.dp), Small)
        }
        Touch(Glyph.up, tr("Önceki", "Previous")) { go(GeckoSession.FINDER_FIND_BACKWARDS) }
        Touch(Glyph.down, tr("Sonraki", "Next")) { go(GeckoSession.FINDER_FIND_FORWARD) }
        Touch(Glyph.close, tr("Kapat", "Close")) { closeFind(tab) }
    }
}

// Instead of a page

@Composable
private fun Cover(title: String, text: String, sign: @Composable () -> Unit, buttons: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxSize().background(Look.ground).clickable(remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null) {}
        .statusBarsPadding().navigationBarsPadding().padding(bottom = BAR_SPACE).verticalScroll(rememberScrollState()).padding(horizontal = 32.dp).padding(top = 84.dp),
    verticalArrangement = Arrangement.spacedBy(12.dp),
) {
    sign()
    Say(title, style = Head)
    Say(text, style = Small.copy(fontSize = 16.sp, lineHeight = 22.sp))
    Spacer(Modifier.height(8.dp))
    buttons()
}

@Composable
private fun Warning(tab: Tab, url: String, danger: Danger) = Cover(
    if (danger == Danger.Phishing) tr("Bu site sahte olabilir", "This site may be fake") else tr("Bu site zararlı olabilir", "This site may be harmful"),
    if (danger == Danger.Phishing) tr(
        "${shortHost(url)}, parola ya da kart bilgisi çalan sitelerin listesinde. Aero sayfayı açmadı.",
        "${shortHost(url)} is on a list of sites that steal passwords or card details. Aero did not open it.",
    ) else tr("${shortHost(url)}, zararlı yazılım yayan sitelerin listesinde. Aero sayfayı açmadı.", "${shortHost(url)} is on a list of sites that spread malware. Aero did not open it."),
    { Glyph(Glyph.shield, 44.dp, Look.bad) },
) {
    Action(tr("Geri dön", "Go back")) { Browser.back() }
    Action(tr("Yine de aç", "Open anyway"), strong = false) { Browser.guard.allow(url); Browser.load(tab, url) }
}

@Composable
private fun Failed(tab: Tab) {
    val code = tab.error
    val (title, text) = when (code) {
        org.mozilla.geckoview.WebRequestError.ERROR_OFFLINE -> tr("İnternet bağlantısı yok", "No internet connection") to tr("Bağlantı gelince yeniden dene.", "Try again when you are connected.")
        org.mozilla.geckoview.WebRequestError.ERROR_UNKNOWN_HOST -> tr("Site bulunamadı", "Site not found") to tr("${shortHost(tab.url)} adresinde bir site yok ya da internet bağlantın kopuk.", "There is no site at ${shortHost(tab.url)}, or you are offline.")
        org.mozilla.geckoview.WebRequestError.ERROR_NET_TIMEOUT -> tr("Site yanıt vermiyor", "The site does not answer") to tr("${shortHost(tab.url)} çok uzun süre yanıt vermedi.", "${shortHost(tab.url)} took too long to answer.")
        org.mozilla.geckoview.WebRequestError.ERROR_SECURITY_BAD_CERT, org.mozilla.geckoview.WebRequestError.ERROR_SECURITY_SSL ->
            tr("Bağlantı güvenli değil", "The connection is not safe") to tr("${shortHost(tab.url)} kimliğini kanıtlayamadı. Araya biri girmiş olabilir, bu yüzden sayfa açılmadı.", "${shortHost(tab.url)} could not prove who it is. Someone may be in between, so the page was not opened.")
        org.mozilla.geckoview.WebRequestError.ERROR_HTTPS_ONLY -> tr("Site şifreli bağlantı sunmuyor", "No encrypted connection") to tr("Ayarlarda yalnızca şifreli bağlantı seçili.", "The settings allow encrypted connections only.")
        else -> tr("Sayfa açılamadı", "The page could not be opened") to tr("${shortHost(tab.url)} açılırken bir sorun çıktı.", "Something went wrong while opening ${shortHost(tab.url)}.")
    }
    Cover(title, text, { Glyph(Glyph.reload, 44.dp, Look.accent) }) {
        Action(tr("Yeniden dene", "Try again")) { Browser.load(tab, tab.url) }
    }
}

// Sheets and questions

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Bottom(close: () -> Unit, content: @Composable ColumnScope.() -> Unit) = ModalBottomSheet(
    close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = Look.sheet, contentColor = Look.text, content = content,
)

@Composable
private fun Menu(tab: Tab) {
    val close = { Ui.menu = false }
    fun go(act: () -> Unit) { close(); act() }
    var marked by remember(tab.url) { mutableStateOf(!tab.home && Browser.store.isBookmark(tab.url)) }
    Bottom(close) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 12.dp)) {
            if (!tab.home) Row(Modifier.fillMaxWidth().padding(horizontal = 14.dp).padding(bottom = 6.dp), Arrangement.SpaceBetween) {
                Touch(Glyph.back, tr("Geri", "Back")) { go { Browser.back() } }
                Touch(Glyph.forward, tr("İleri", "Forward"), enabled = tab.canForward) { go { tab.session?.goForward() } }
                Touch(Glyph.home, tr("Ana sayfa", "Home page")) { go { Browser.goHome(tab) } }
                Touch(Glyph.star, if (marked) tr("Yer iminden çıkar", "Remove bookmark") else tr("Yer imine ekle", "Bookmark"), tint = if (marked) Look.accent else Look.text) {
                    if (marked) Browser.store.removeBookmark(tab.url) else Browser.store.bookmark(tab.url, tab.name)
                    marked = !marked
                }
                Touch(Glyph.share, tr("Paylaş", "Share")) { go { share(tab.url) } }
            }
            Line(tr("Yeni sekme", "New tab"), start = { Glyph(Glyph.plus) }) { go { Browser.open("") } }
            Line(tr("Yeni gizli sekme", "New private tab"), start = { Glyph(Glyph.mask) }) { go { Browser.open("", private = true) } }
            Divide()
            Line(tr("Eklentiler", "Extensions"), start = { Glyph(Glyph.puzzle) }, end = { Glyph(Glyph.right, 20.dp, Look.quiet) }) { go { Ui.screen = Screen.Extensions } }
            Extensions.all.filter { it.metaData.enabled && (!tab.private || it.metaData.allowedInPrivateBrowsing) }.forEach { ext ->
                val action = Extensions.action(ext, tab) ?: return@forEach
                val badge = action.badgeText.orEmpty()
                Line(ext.metaData.name.orEmpty(), start = { SiteIcon(Extensions.icons[ext.id], ext.metaData.name.orEmpty(), 24.dp) }, end = {
                    if (badge.isNotEmpty()) Say(badge, Modifier.clip(RoundedCornerShape(8.dp)).background(Look.raised).padding(horizontal = 9.dp, vertical = 3.dp), Small.copy(color = Look.text))
                }) { if (action.enabled != false) go { action.click() } }
            }
            Divide()
            if (!tab.home) {
                Line(tr("Sayfada bul", "Find in page"), start = { Glyph(Glyph.find) }) { go { Ui.showBar(); Ui.find = true } }
                Toggle(tr("Masaüstü görünümü", "Desktop site"), tab.desktop, start = { Glyph(Glyph.screen) }) { go { Browser.desktop(tab, it) } }
                Line(tr("Ana sayfaya ekle", "Add to the home page"), start = { Glyph(Glyph.home) }) {
                    go { Ui.notice(if (Sites.add(tab.url, tab.name)) tr("Ana sayfaya eklendi", "Added to the home page") else tr("Ana sayfada yer yok: birine basılı tutup kaldır", "No room: hold one down to remove it")) }
                }
                Divide()
            }
            Line(tr("Yer imleri", "Bookmarks"), start = { Glyph(Glyph.star) }) { go { Library.at = Library.Part.Bookmarks; Ui.screen = Screen.Library } }
            Line(tr("Geçmiş", "History"), start = { Glyph(Glyph.history) }) { go { Library.at = Library.Part.History; Ui.screen = Screen.Library } }
            Line(tr("İndirilenler", "Downloads"), start = { Glyph(Glyph.download) }) { go { Library.at = Library.Part.Downloads; Ui.screen = Screen.Library } }
            Line(tr("Ayarlar", "Settings"), start = { Glyph(Glyph.gear) }) { go { Ui.screen = Screen.Settings } }
        }
    }
}

@Composable
fun Divide() = Box(Modifier.fillMaxWidth().padding(horizontal = 22.dp, vertical = 6.dp).height(1.dp).background(Look.line))

/** A link or picture held down. */
@Composable
private fun Pressed(tab: Tab, element: GeckoSession.ContentDelegate.ContextElement) {
    val close = { Ui.pressed = null }
    fun go(act: () -> Unit) { close(); act() }
    val link = element.linkUri
    val source = element.srcUri?.takeIf(::isWeb)
    Bottom(close) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 12.dp)) {
            Say(readable(link ?: source.orEmpty()), Modifier.padding(horizontal = 22.dp).padding(bottom = 10.dp), Small, 3)
            if (link != null && isWeb(link)) {
                Line(tr("Yeni sekmede aç", "Open in new tab"), start = { Glyph(Glyph.plus) }) { go { Browser.open(link, tab.private, background = true, opener = tab) } }
                if (!tab.private) Line(tr("Gizli sekmede aç", "Open in private tab"), start = { Glyph(Glyph.mask) }) { go { Browser.open(link, private = true) } }
                Line(tr("Bağlantıyı indir", "Download link"), start = { Glyph(Glyph.download) }) { go { Downloads.from(link, tab.private) } }
            }
            if (link != null) {
                Line(tr("Bağlantıyı kopyala", "Copy link"), start = { Glyph(Glyph.copy) }) { go { copy(link) } }
                Line(tr("Bağlantıyı paylaş", "Share link"), start = { Glyph(Glyph.share) }) { go { share(link) } }
            }
            if (source != null) {
                if (link != null) Divide()
                if (element.type == GeckoSession.ContentDelegate.ContextElement.TYPE_IMAGE) {
                    Line(tr("Resmi yeni sekmede aç", "Open image in new tab"), start = { Glyph(Glyph.plus) }) { go { Browser.open(source, tab.private, background = true, opener = tab) } }
                    Line(tr("Resmi indir", "Download image"), start = { Glyph(Glyph.download) }) { go { Downloads.from(source, tab.private) } }
                } else Line(tr("Videoyu ya da sesi indir", "Download media"), start = { Glyph(Glyph.download) }) { go { Downloads.from(source, tab.private) } }
            }
        }
    }
}

fun copy(text: String) {
    app.getSystemService(android.content.ClipboardManager::class.java).setPrimaryClip(android.content.ClipData.newPlainText("", text))
}

/** What the button of an extension opens. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PopupSheet(popup: Popup) = ModalBottomSheet(
    { Extensions.closePopup() }, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), sheetGesturesEnabled = false,
    containerColor = Look.sheet, contentColor = Look.text, dragHandle = null,
) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        SiteIcon(Extensions.icons[popup.extension.id], popup.extension.metaData.name.orEmpty(), 24.dp)
        Say(popup.extension.metaData.name.orEmpty(), Modifier.weight(1f).padding(horizontal = 12.dp), lines = 1)
        if (popup.extension.metaData.optionsPageUrl != null) Touch(Glyph.gear, tr("Eklenti ayarları", "Extension settings")) { Extensions.closePopup(); Extensions.options(popup.extension) }
        Touch(Glyph.close, tr("Kapat", "Close")) { Extensions.closePopup() }
    }
    AndroidView(
        { GeckoView(it).apply { setViewBackend(GeckoView.BACKEND_TEXTURE_VIEW) } },
        Modifier.fillMaxWidth().fillMaxHeight(0.78f), onRelease = { it.releaseSession() },
    ) { if (it.session !== popup.session && popup.session.isOpen) it.setSession(popup.session) }
}

@Composable
private fun Question(ask: Ask) {
    fun end(act: () -> Unit) { Ui.asks.remove(ask); act() }
    Dialog({ end(ask.onNo) }, DialogProperties(dismissOnClickOutside = false)) {
        Column(Modifier.widthIn(max = 420.dp).clip(RoundedCornerShape(28.dp)).background(Look.sheet).padding(start = 24.dp, end = 24.dp, top = 24.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Say(ask.title, style = Body.copy(fontSize = 20.sp, lineHeight = 25.sp, fontWeight = FontWeight.Medium))
            if (!ask.text.isNullOrEmpty()) Say(ask.text, Modifier.heightIn(max = 320.dp).verticalScroll(rememberScrollState()), Small.copy(fontSize = 16.sp, lineHeight = 22.sp))
            ask.body?.let { Column { it() } }
            Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(4.dp, Alignment.End)) {
                if (ask.no != null) Action(ask.no, strong = false) { end(ask.onNo) }
                if (ask.yes != null) Action(ask.yes) { end(ask.onYes) }
            }
        }
    }
}

/** A line that goes by itself. */
@Composable
private fun Said(modifier: Modifier) {
    val notice = Ui.notice
    LaunchedEffect(notice) { if (notice != null) { delay(if (notice.button != null) 6000 else 3200); if (Ui.notice === notice) Ui.notice = null } }
    val up by animateDpAsState(if (Ui.screen == null && !Ui.fullscreen) BAR_SPACE else 12.dp, label = "notice")
    AnimatedContent(notice, modifier.navigationBarsPadding().imePadding().padding(bottom = up), label = "notice", transitionSpec = { (fadeIn(tween(160)) + slideInVertically(tween(200)) { it / 2 }) togetherWith fadeOut(tween(120)) }) {
        if (it != null) Row(
            Modifier.padding(horizontal = 12.dp).widthIn(max = 560.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(Look.text).heightIn(min = 52.dp).padding(start = 20.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Say(it.text, Modifier.weight(1f).padding(vertical = 10.dp), Body.copy(color = Color(0xff1c1b1d)), 2)
            if (it.button != null) Box(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).clickable(role = Role.Button) { Ui.notice = null; it.act() }.padding(horizontal = 14.dp), Alignment.Center) {
                Say(it.button, style = Body.copy(fontWeight = FontWeight.SemiBold, color = Color(0xff8a3f12)))
            }
        }
    }
}
