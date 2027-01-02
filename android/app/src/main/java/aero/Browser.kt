package aero

import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.ContentBlocking
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoRuntimeSettings
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSessionSettings
import org.mozilla.geckoview.WebExtension
import org.mozilla.geckoview.WebRequestError
import org.mozilla.geckoview.WebResponse

class Group(val id: Long, name: String, color: Int) {
    var name by mutableStateOf(name)
    var color by mutableIntStateOf(color)
}

/** A tab without an address shows the home page. Without a session it sleeps. */
class Tab(val id: Long, url: String, title: String, val private: Boolean) {
    var url by mutableStateOf(url)
    var title by mutableStateOf(title)
    var icon by mutableStateOf<Bitmap?>(null)
    var progress by mutableIntStateOf(0)
    var loading by mutableStateOf(false)
    var canBack by mutableStateOf(false)
    var canForward by mutableStateOf(false)
    var secure by mutableStateOf(false)
    var desktop by mutableStateOf(false)
    var group by mutableStateOf<Long?>(null)
    var danger by mutableStateOf<Pair<String, Danger>?>(null)
    var error by mutableStateOf<Int?>(null)
    var playing by mutableStateOf(false)
    var used by mutableLongStateOf(0)
    var session by mutableStateOf<GeckoSession?>(null)
    /** What the toolbar buttons of the extensions show on this page. */
    val actions = mutableStateMapOf<String, WebExtension.Action>()
    var state: GeckoSession.SessionState? = null
    var opener: Tab? = null
    var media: org.mozilla.geckoview.MediaSession? = null
    /** Its page was touched since it was loaded: it may start a video with sound. */
    var touched = false

    val home get() = url.isEmpty()
    val name get() = when {
        home -> if (private) tr("Gizli sekme", "Private tab") else tr("Yeni sekme", "New tab")
        else -> title.ifEmpty { shortHost(url) }
    }
}

object Browser {
    /** More pages than this are not kept open; the one not seen for longest goes to sleep. */
    private const val AWAKE = 8

    lateinit var runtime: GeckoRuntime
        private set
    lateinit var store: Store
        private set
    lateinit var guard: Guard
        private set
    val started get() = ::runtime.isInitialized

    val tabs = mutableStateListOf<Tab>()
    val groups = mutableStateListOf<Group>()
    var current by mutableStateOf<Tab?>(null)
        private set
    private var next = System.currentTimeMillis()
    private var saving: Job? = null
    private var visible = false
    private var closed: Triple<Tab, Int, GeckoSession.SessionState?>? = null

    fun start() {
        if (started) return
        store = Store(app)
        guard = Guard(app.filesDir.resolve("guard"), app.assets.open("shared_hosts.txt").reader().readLines().toSet())
        runtime = GeckoRuntime.create(
            app,
            GeckoRuntimeSettings.Builder()
                .contentBlocking(blocking())
                .allowInsecureConnections(if (Settings.httpsOnly) GeckoRuntimeSettings.HTTPS_ONLY else GeckoRuntimeSettings.ALLOW_ALL)
                .preferredColorScheme(GeckoRuntimeSettings.COLOR_SCHEME_SYSTEM)
                .extensionsProcessEnabled(true)
                .extensionsWebAPIEnabled(true)
                .loginAutofillEnabled(true)
                .remoteDebuggingEnabled(BuildConfig.DEBUG)
                .aboutConfigEnabled(true)
                .build(),
        )
        groups += store.groups()
        for (saved in store.tabs()) {
            val tab = Tab(next++, saved.url, saved.title, false)
            tab.state = saved.state?.let(GeckoSession.SessionState::fromString)
            tab.group = saved.group
            tabs += tab
            Icons.show(tab)
            if (saved.active) current = tab
        }
        if (current == null) current = tabs.lastOrNull()
        Permissions.forgetSound(runtime)
        Extensions.start()
        Downloads.start()
        guard.keepFresh()
        Updates.start()
        if (current == null) open("") else select(current!!)
    }

    // Not the strict level: that one also stops players embedded in other sites, which then load for ever.
    private val level get() = if (Settings.trackers) ContentBlocking.EtpLevel.DEFAULT else ContentBlocking.EtpLevel.NONE
    private val lists get() = if (Settings.trackers) ContentBlocking.AntiTracking.DEFAULT else ContentBlocking.AntiTracking.NONE

    private fun blocking() = ContentBlocking.Settings.Builder()
        .enhancedTrackingProtectionLevel(level)
        .antiTracking(lists)
        .cookieBehavior(ContentBlocking.CookieBehavior.ACCEPT_FIRST_PARTY_AND_ISOLATE_OTHERS)
        .queryParameterStrippingEnabled(Settings.trackers)
        .build()

    fun applySettings() {
        val s = runtime.settings
        s.contentBlocking.setEnhancedTrackingProtectionLevel(level)
        s.contentBlocking.setAntiTracking(lists)
        s.setAllowInsecureConnections(if (Settings.httpsOnly) GeckoRuntimeSettings.HTTPS_ONLY else GeckoRuntimeSettings.ALLOW_ALL)
    }

    // Tabs

    fun open(url: String, private: Boolean = false, background: Boolean = false, opener: Tab? = null): Tab {
        val tab = Tab(next++, "", "", private)
        add(tab, opener)
        if (url.isNotEmpty()) load(tab, url)
        if (background) Ui.notice(tr("Arkada açıldı", "Opened in the background"), tr("Geç", "Go")) { select(tab) } else select(tab)
        return tab
    }

    /** A tab whose session the engine opens itself, after it was given to it. */
    fun openFor(url: String, front: Boolean): GeckoSession {
        val tab = Tab(next++, url, "", current?.private == true)
        val session = session(tab)
        tab.session = session
        add(tab, null)
        if (front) main.post { select(tab) }
        return session
    }

    private fun add(tab: Tab, opener: Tab?) {
        tab.opener = opener
        tab.group = opener?.group
        val at = opener?.let { tabs.indexOf(it) + 1 } ?: 0
        if (at > 0) tabs.add(at, tab) else tabs.add(tab)
    }

    fun select(tab: Tab) {
        val before = current
        if (before !== tab) before?.let { old ->
            old.session?.let {
                if (!old.playing) it.setActive(false)
                it.setPriorityHint(GeckoSession.PRIORITY_DEFAULT)
                runtime.webExtensionController.setTabActive(it, false)
            }
        }
        current = tab
        tab.used = System.currentTimeMillis()
        if (!tab.home) wake(tab)
        show(tab)
        tabs.filter { it.session != null && it !== tab && !it.playing }.sortedByDescending { it.used }.drop(AWAKE).forEach(::sleep)
        save()
    }

    private fun show(tab: Tab) {
        val session = tab.session ?: return
        if (!visible) return
        session.setActive(true)
        session.setPriorityHint(GeckoSession.PRIORITY_HIGH)
        runtime.webExtensionController.setTabActive(session, true)
    }

    fun visible(now: Boolean) {
        visible = now
        val tab = current ?: return
        if (now) { if (!tab.home) wake(tab); show(tab) } else {
            if (!tab.playing) tab.session?.setActive(false)
            save()
        }
    }

    fun close(tab: Tab) {
        val at = tabs.indexOf(tab)
        if (at < 0) return
        val state = tab.state
        sleep(tab)
        tab.state = state
        tabs.remove(tab)
        closed = Triple(tab, at, state)
        if (current === tab) {
            val rest = tabs.filter { it.private == tab.private }
            val to = tab.opener?.takeIf { it in tabs } ?: rest.maxByOrNull { it.used } ?: tabs.maxByOrNull { it.used }
            if (to != null) select(to) else open("")
        }
        groups.removeAll { g -> tabs.none { it.group == g.id } && tab.group != g.id }
        save()
    }

    fun undoClose() {
        val (tab, at, state) = closed ?: return
        closed = null
        tab.state = state
        tabs.add(at.coerceAtMost(tabs.size), tab)
        select(tab)
    }

    fun closeAll(private: Boolean) {
        val gone = tabs.filter { it.private == private }
        gone.forEach(::sleep)
        tabs.removeAll(gone)
        closed = null
        if (current !in tabs) tabs.maxByOrNull { it.used }?.let(::select) ?: open("")
        groups.removeAll { g -> tabs.none { it.group == g.id } }
        save()
    }

    fun sleep(tab: Tab) {
        val session = tab.session ?: return
        Ui.ended(tab)
        tab.media = null
        tab.playing = false
        tab.loading = false
        tab.actions.clear()
        tab.session = null
        session.close()
    }

    fun sleepAll() = tabs.filter { it !== current && !it.playing }.forEach(::sleep)

    private fun wake(tab: Tab): GeckoSession = tab.session ?: session(tab).also {
        tab.session = it
        it.open(runtime)
        val state = tab.state
        if (state != null) it.restoreState(state) else if (!tab.home) it.loadUri(tab.url)
    }

    /** Opens what was typed or tapped. */
    fun load(tab: Tab, url: String) {
        tab.danger = null
        tab.error = null
        if (tab.home) { tab.state = null; tab.title = "" }
        tab.url = url
        val had = tab.session != null
        val session = wake(tab)
        if (had) session.loadUri(url)
        if (tab === current) show(tab)
        Icons.show(tab)
    }

    fun goHome(tab: Tab) {
        sleep(tab)
        tab.state = null
        tab.url = ""
        tab.title = ""
        tab.icon = null
        tab.canBack = false
        tab.canForward = false
        tab.danger = null
        tab.error = null
        save()
    }

    /** False when there is nothing left to go back to. */
    fun back(): Boolean {
        val tab = current ?: return false
        if (tab.danger != null) {
            tab.danger = null
            if (!tab.canBack) goHome(tab)
            return true
        }
        if (tab.home) {
            if (tab.opener == null && !tab.private) return false
            close(tab)
            return true
        }
        val session = tab.session
        if (session == null || !session.isOpen) { goBack(tab); return true }
        session.processBackPressed().accept({ if (it != true) goBack(tab) }, { goBack(tab) })
        return true
    }

    private fun goBack(tab: Tab) = when {
        tab.canBack -> tab.session?.goBack() ?: Unit
        tab.opener in tabs -> close(tab)
        else -> goHome(tab)
    }

    fun desktop(tab: Tab, on: Boolean) {
        tab.desktop = on
        val session = tab.session ?: return
        mode(session.settings, on)
        session.reload(GeckoSession.LOAD_FLAGS_BYPASS_CACHE)
    }

    private fun mode(s: GeckoSessionSettings, desktop: Boolean) {
        s.userAgentMode = if (desktop) GeckoSessionSettings.USER_AGENT_MODE_DESKTOP else GeckoSessionSettings.USER_AGENT_MODE_MOBILE
        s.viewportMode = if (desktop) GeckoSessionSettings.VIEWPORT_MODE_DESKTOP else GeckoSessionSettings.VIEWPORT_MODE_MOBILE
    }

    fun group(tab: Tab, name: String) {
        val used = groups.map { it.color }
        val color = (0..8).firstOrNull { it !in used } ?: (groups.size % 9)
        val group = Group(next++, name, color)
        groups += group
        move(tab, group)
    }

    fun move(tab: Tab, group: Group?) {
        tab.group = group?.id
        if (group != null) {
            tabs.remove(tab)
            tabs.add(tabs.indexOfLast { it.group == group.id }.let { if (it < 0) tabs.size else it + 1 }, tab)
        }
        groups.removeAll { g -> tabs.none { it.group == g.id } }
        save()
    }

    fun save() {
        saving?.cancel()
        saving = scope.launch {
            delay(600)
            val list = tabs.filter { !it.private && !(it.home && it !== current) }
                .map { SavedTab(it.url, it.title, it.state?.toString(), it.group, it === current) }
            val all = groups.toList()
            withContext(Dispatchers.IO) { store.saveTabs(list, all) }
        }
    }

    // The engine's side of a tab

    private fun session(tab: Tab): GeckoSession {
        val session = GeckoSession(
            GeckoSessionSettings.Builder()
                .usePrivateMode(tab.private)
                .useTrackingProtection(true)
                .allowJavascript(true)
                .build(),
        )
        mode(session.settings, tab.desktop)
        session.navigationDelegate = Navigation(tab)
        session.progressDelegate = Progress(tab)
        session.contentDelegate = Content(tab)
        session.historyDelegate = History(tab)
        session.permissionDelegate = Permissions(tab)
        session.promptDelegate = Prompts(tab)
        session.mediaSessionDelegate = Media(tab)
        session.scrollDelegate = object : GeckoSession.ScrollDelegate {
            override fun onScrollChanged(session: GeckoSession, scrollX: Int, scrollY: Int) {
                if (tab === current) Ui.scrolled(scrollY)
            }
        }
        Extensions.attach(session, tab)
        return session
    }

    private class Navigation(val tab: Tab) : GeckoSession.NavigationDelegate {
        override fun onLocationChange(session: GeckoSession, url: String?, perms: MutableList<GeckoSession.PermissionDelegate.ContentPermission>, hasUserGesture: Boolean) {
            if (url == null || tab.session !== session) return
            if (url == "about:blank" && !tab.home) return
            if (hostOf(url) != hostOf(tab.url)) tab.icon = null
            tab.url = url
            tab.error = null
            Ui.showBar()
            Icons.show(tab)
            save()
        }
        override fun onCanGoBack(session: GeckoSession, canGoBack: Boolean) { tab.canBack = canGoBack }
        override fun onCanGoForward(session: GeckoSession, canGoForward: Boolean) { tab.canForward = canGoForward }

        override fun onLoadRequest(session: GeckoSession, request: GeckoSession.NavigationDelegate.LoadRequest): GeckoResult<AllowOrDeny>? {
            val url = request.uri
            if (!isWeb(url)) {
                if (KNOWN.any(url::startsWith)) return GeckoResult.allow()
                if (request.hasUserGesture || request.isDirectNavigation || request.isRedirect) elsewhere(tab, url)
                return GeckoResult.deny()
            }
            if (!Settings.guard) return GeckoResult.allow()
            val answer = GeckoResult<AllowOrDeny>()
            scope.launch {
                val danger = withContext(Dispatchers.IO) { runCatching { guard.check(url) }.getOrNull() }
                if (danger != null) { tab.danger = url to danger; Ui.showBar() }
                answer.complete(if (danger == null) AllowOrDeny.ALLOW else AllowOrDeny.DENY)
            }
            return answer
        }

        override fun onNewSession(session: GeckoSession, uri: String): GeckoResult<GeckoSession> {
            val new = Tab(next++, uri, "", tab.private)
            val its = session(new)
            new.session = its
            add(new, tab)
            // The engine opens the session itself, after this returns.
            main.post { select(new) }
            return GeckoResult.fromValue(its)
        }

        override fun onLoadError(session: GeckoSession, uri: String?, error: WebRequestError): GeckoResult<String>? {
            tab.loading = false
            if (uri != null) tab.url = uri
            tab.error = error.code
            Ui.showBar()
            return null
        }
    }

    private val KNOWN = listOf("about:", "data:", "blob:", "moz-extension:", "javascript:", "view-source:", "resource:")

    /** `tel:`, `mailto:`, `intent:` and the like belong to other apps. */
    private fun elsewhere(tab: Tab, url: String) {
        val intent = runCatching {
            if (url.startsWith("intent:")) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url))
        }.getOrNull() ?: return
        // A page must not reach into other apps' private screens.
        intent.addCategory(Intent.CATEGORY_BROWSABLE).setComponent(null).setSelector(null)
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        intent.flags = intent.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION).inv()
        val fallback = intent.getStringExtra("browser_fallback_url")?.takeIf(::isWeb)
        Ui.ask(
            tr("Başka bir uygulama açılsın mı?", "Open another app?"),
            tr("${shortHost(tab.url)} bu bağlantıyı başka bir uygulamada açmak istiyor.", "${shortHost(tab.url)} wants to open this link in another app."),
            tr("Aç", "Open"),
            no = { if (fallback != null && tab.session != null) load(tab, fallback) }, tab = tab,
        ) {
            runCatching { app.startActivity(intent) }.onFailure {
                if (fallback != null) load(tab, fallback) else Ui.notice(tr("Bunu açacak uygulama yok", "No app can open this"))
            }
        }
    }

    private class Progress(val tab: Tab) : GeckoSession.ProgressDelegate {
        override fun onPageStart(session: GeckoSession, url: String) { tab.loading = true; tab.progress = 5; tab.secure = false; tab.touched = false; Permissions.forgetSound(runtime) }
        override fun onPageStop(session: GeckoSession, success: Boolean) { tab.loading = false }
        override fun onProgressChange(session: GeckoSession, progress: Int) { tab.progress = progress }
        override fun onSecurityChange(session: GeckoSession, info: GeckoSession.ProgressDelegate.SecurityInformation) { tab.secure = info.isSecure }
        override fun onSessionStateChange(session: GeckoSession, state: GeckoSession.SessionState) {
            if (tab.session !== session) return
            tab.state = GeckoSession.SessionState(state)
            save()
        }
    }

    private class Content(val tab: Tab) : GeckoSession.ContentDelegate {
        override fun onTitleChange(session: GeckoSession, title: String?) {
            if (title.isNullOrEmpty() || tab.home) return
            tab.title = title
            val url = tab.url
            if (!tab.private) scope.launch(Dispatchers.IO) { store.titled(url, title) }
            save()
        }
        override fun onFullScreen(session: GeckoSession, fullScreen: Boolean) { if (tab === current) Ui.fullscreen = fullScreen }
        override fun onCloseRequest(session: GeckoSession) { if (tab.opener != null) close(tab) }
        override fun onContextMenu(session: GeckoSession, screenX: Int, screenY: Int, element: GeckoSession.ContentDelegate.ContextElement) {
            if (element.linkUri != null || element.srcUri != null) Ui.pressed = tab to element
        }
        override fun onExternalResponse(session: GeckoSession, response: WebResponse) {
            tab.loading = false
            Downloads.take(response, tab.private)
            // A tab opened only for the download stays empty.
            if (tab.opener != null && !tab.canBack && tab.title.isEmpty()) main.post { close(tab) }
        }
        override fun onCrash(session: GeckoSession) = lost(session)
        override fun onKill(session: GeckoSession) = lost(session)

        /** Android took the page's process away. It is opened again when it is looked at. */
        private fun lost(session: GeckoSession) {
            if (tab.session !== session) return
            sleep(tab)
            if (tab === current && visible) main.postDelayed({ if (tab === current && tab.session == null) select(tab) }, 300)
        }
    }

    private class History(val tab: Tab) : GeckoSession.HistoryDelegate {
        override fun onVisited(session: GeckoSession, url: String, lastVisitedURL: String?, flags: Int): GeckoResult<Boolean>? {
            val top = flags and GeckoSession.HistoryDelegate.VISIT_TOP_LEVEL != 0
            val failed = flags and GeckoSession.HistoryDelegate.VISIT_UNRECOVERABLE_ERROR != 0
            val passed = flags and (GeckoSession.HistoryDelegate.VISIT_REDIRECT_SOURCE or GeckoSession.HistoryDelegate.VISIT_REDIRECT_SOURCE_PERMANENT) != 0
            if (tab.private || !top || failed || passed || !isWeb(url)) return GeckoResult.fromValue(false)
            scope.launch(Dispatchers.IO) { store.visited(url, "") }
            return GeckoResult.fromValue(true)
        }
    }
}
