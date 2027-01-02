package aero

import android.graphics.Bitmap
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.net.URLEncoder
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.WebExtension
import org.mozilla.geckoview.WebExtensionController

/** One of Mozilla's store that says it runs on Android. */
class Offer(val id: String, val name: String, val summary: String, val users: Long, val recommended: Boolean, val file: String, val icon: String)

class Popup(val extension: WebExtension, val session: GeckoSession)

object Extensions {
    const val BLOCKER = "uBlock0@raymondhill.net"
    private const val PAGE = "page@aero.app"

    val all = mutableStateListOf<WebExtension>()
    /** What the buttons show where a page does not say otherwise. */
    val actions = mutableStateMapOf<String, WebExtension.Action>()
    val icons = mutableStateMapOf<String, Bitmap>()
    /** The ids being installed. */
    val busy = mutableStateListOf<String>()
    var ready by mutableStateOf(false)
        private set
    var popup by mutableStateOf<Popup?>(null)
    private var page: WebExtension? = null
    private val controller get() = Browser.runtime.webExtensionController

    fun start() {
        controller.promptDelegate = object : WebExtensionController.PromptDelegate {
            override fun onInstallPromptRequest(extension: WebExtension, permissions: Array<out String>, origins: Array<out String>, data: Array<out String>): GeckoResult<WebExtension.PermissionPromptResponse> {
                val answer = GeckoResult<WebExtension.PermissionPromptResponse>()
                fun reply(yes: Boolean) = answer.complete(WebExtension.PermissionPromptResponse(yes, false, false))
                Ui.ask(
                    tr("${extension.metaData.name} kurulsun mu?", "Install ${extension.metaData.name}?"),
                    wanted(permissions, origins, data), tr("Kur", "Install"), no = { reply(false) },
                ) { reply(true) }
                return answer
            }
            override fun onUpdatePrompt(extension: WebExtension, permissions: Array<out String>, origins: Array<out String>, data: Array<out String>) =
                allow(tr("${extension.metaData.name} yeni izinler istiyor", "${extension.metaData.name} wants new permissions"), permissions, origins, data)
            override fun onOptionalPrompt(extension: WebExtension, permissions: Array<out String>, origins: Array<out String>, data: Array<out String>) =
                allow(tr("${extension.metaData.name} izin istiyor", "${extension.metaData.name} asks for permission"), permissions, origins, data)
        }
        controller.setAddonManagerDelegate(object : WebExtensionController.AddonManagerDelegate {
            override fun onInstalled(extension: WebExtension) = refresh()
            override fun onReady(extension: WebExtension) { attach(extension); refresh() }
            override fun onEnabled(extension: WebExtension) = refresh()
            override fun onDisabled(extension: WebExtension) { actions.remove(extension.id); Browser.tabs.forEach { it.actions.remove(extension.id) }; refresh() }
            override fun onUninstalled(extension: WebExtension) { actions.remove(extension.id); Browser.tabs.forEach { it.actions.remove(extension.id) }; refresh() }
        })
        controller.ensureBuiltIn("resource://android/assets/aero-page/", PAGE).accept({ ext ->
            page = ext
            if (ext != null) Browser.tabs.forEach { tab -> tab.session?.let { listen(ext, it, tab) } }
        }, { android.util.Log.e("Aero", "aero-page", it) })
        refresh { renew() }
    }

    private fun allow(title: String, permissions: Array<out String>, origins: Array<out String>, data: Array<out String>): GeckoResult<AllowOrDeny> {
        val answer = GeckoResult<AllowOrDeny>()
        Ui.ask(title, wanted(permissions, origins, data), tr("İzin ver", "Allow"), no = { answer.complete(AllowOrDeny.DENY) }) { answer.complete(AllowOrDeny.ALLOW) }
        return answer
    }

    fun refresh(then: () -> Unit = {}) {
        controller.list().accept { list ->
            val now = list.orEmpty().filter { !it.isBuiltIn }.sortedBy { it.metaData.name?.lowercase() }
            all.clear()
            all.addAll(now)
            now.forEach { ext ->
                attach(ext)
                if (ext.id !in icons) ext.metaData.icon.getBitmap(96).accept({ if (it != null) icons[ext.id] = it }, {})
            }
            ready = true
            then()
        }
    }

    /** Once a day, as Firefox does. */
    private fun renew() {
        if (System.currentTimeMillis() - Settings.extensionsChecked < 24 * 3_600_000L) return
        Settings.extensionsChecked = System.currentTimeMillis()
        all.forEach { controller.update(it).accept({ new -> if (new != null) refresh() }, {}) }
    }

    private fun attach(ext: WebExtension) {
        if (ext.isBuiltIn) return
        ext.setActionDelegate(object : WebExtension.ActionDelegate {
            override fun onBrowserAction(extension: WebExtension, session: GeckoSession?, action: WebExtension.Action) { actions[extension.id] = action }
            override fun onTogglePopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)
            override fun onOpenPopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)
        })
        ext.tabDelegate = object : WebExtension.TabDelegate {
            override fun onNewTab(source: WebExtension, details: WebExtension.CreateTabDetails): GeckoResult<GeckoSession> {
                popup = null
                // The engine loads the address itself, into a session it opens.
                return GeckoResult.fromValue(Browser.openFor(details.url.orEmpty(), details.active != false))
            }
            override fun onOpenOptionsPage(source: WebExtension) = options(source)
        }
        Browser.tabs.forEach { tab -> tab.session?.let { attach(ext, it, tab) } }
    }

    fun attach(session: GeckoSession, tab: Tab) {
        page?.let { listen(it, session, tab) }
        all.forEach { attach(it, session, tab) }
    }

    private fun attach(ext: WebExtension, session: GeckoSession, tab: Tab) {
        session.webExtensionController.setActionDelegate(ext, object : WebExtension.ActionDelegate {
            override fun onBrowserAction(extension: WebExtension, from: GeckoSession?, action: WebExtension.Action) { tab.actions[extension.id] = action }
            override fun onTogglePopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)
            override fun onOpenPopup(extension: WebExtension, action: WebExtension.Action) = popup(extension)
        })
        session.webExtensionController.setTabDelegate(ext, object : WebExtension.SessionTabDelegate {
            override fun onCloseTab(source: WebExtension?, from: GeckoSession): GeckoResult<AllowOrDeny> {
                main.post { Browser.close(tab) }
                return GeckoResult.allow()
            }
            override fun onUpdateTab(extension: WebExtension, from: GeckoSession, details: WebExtension.UpdateTabDetails): GeckoResult<AllowOrDeny> {
                if (details.active == true) main.post { Browser.select(tab) }
                return GeckoResult.allow()
            }
        })
    }

    private fun listen(ext: WebExtension, session: GeckoSession, tab: Tab) =
        session.webExtensionController.setMessageDelegate(ext, object : WebExtension.MessageDelegate {
            override fun onMessage(app: String, message: Any, sender: WebExtension.MessageSender): GeckoResult<Any>? {
                if (sender.isTopLevel && message is JSONObject) Icons.found(tab, message)
                return null
            }
        }, "aero")

    private fun popup(ext: WebExtension): GeckoResult<GeckoSession> {
        val session = GeckoSession()
        session.promptDelegate = Prompts(null)
        session.contentDelegate = object : GeckoSession.ContentDelegate {
            override fun onCloseRequest(session: GeckoSession) { closePopup() }
        }
        session.navigationDelegate = object : GeckoSession.NavigationDelegate {
            override fun onNewSession(from: GeckoSession, uri: String): GeckoResult<GeckoSession> {
                main.post { closePopup() }
                return GeckoResult.fromValue(Browser.openFor(uri, true))
            }
        }
        session.open(Browser.runtime)
        closePopup()
        Ui.menu = false
        popup = Popup(ext, session)
        return GeckoResult.fromValue(session)
    }

    fun closePopup() {
        popup?.session?.close()
        popup = null
    }

    /** The button of an extension on this page: what the page says, over what the extension says. */
    fun action(ext: WebExtension, tab: Tab?): WebExtension.Action? {
        val general = actions[ext.id]
        val here = tab?.actions?.get(ext.id) ?: return general
        return if (general == null) here else here.withDefault(general)
    }

    fun options(ext: WebExtension) {
        val page = ext.metaData.optionsPageUrl ?: return
        Ui.screen = null
        Browser.open(page)
    }

    fun enable(ext: WebExtension, on: Boolean) {
        val done = if (on) controller.enable(ext, WebExtensionController.EnableSource.USER) else controller.disable(ext, WebExtensionController.EnableSource.USER)
        done.accept({ refresh() }, { failed(it) })
    }

    fun private(ext: WebExtension, on: Boolean) = controller.setAllowedInPrivateBrowsing(ext, on).accept({ refresh() }, { failed(it) })
    fun remove(ext: WebExtension) = controller.uninstall(ext).accept({ icons.remove(ext.id); refresh() }, { failed(it) })

    fun install(id: String, url: String) {
        if (id in busy) return
        busy += id
        controller.install(url, WebExtensionController.INSTALLATION_METHOD_MANAGER).accept({ ext ->
            busy -= id
            refresh()
            if (ext != null) Ui.notice(tr("${ext.metaData.name} kuruldu", "${ext.metaData.name} is installed"))
        }, { busy -= id; failed(it) })
    }

    fun installBlocker() = scope.launch {
        busy += "$BLOCKER?"
        val offer = withContext(Dispatchers.IO) { runCatching { get(BLOCKER) }.getOrNull() }
        busy -= "$BLOCKER?"
        if (offer != null) install(offer.id, offer.file) else offline()
    }

    private fun offline() = Ui.notice(tr("Eklenti mağazasına ulaşılamadı", "The extension store cannot be reached"))

    private fun failed(why: Throwable?) {
        val code = (why as? WebExtension.InstallException)?.code
        val codes = WebExtension.InstallException.ErrorCodes::class.java
        val says = when (code) {
            WebExtension.InstallException.ErrorCodes.ERROR_USER_CANCELED -> return
            WebExtension.InstallException.ErrorCodes.ERROR_NETWORK_FAILURE -> tr("İndirilemedi, bağlantını kontrol et", "Could not be downloaded; check the connection")
            WebExtension.InstallException.ErrorCodes.ERROR_INCOMPATIBLE -> tr("Bu sürümle uyumlu değil", "Does not work with this version")
            WebExtension.InstallException.ErrorCodes.ERROR_SIGNEDSTATE_REQUIRED -> tr("Mozilla tarafından imzalanmamış", "Not signed by Mozilla")
            WebExtension.InstallException.ErrorCodes.ERROR_BLOCKLISTED, WebExtension.InstallException.ErrorCodes.ERROR_SOFT_BLOCKED -> tr("Mozilla bu eklentiyi engelledi", "Mozilla has blocked this extension")
            else -> tr("Eklenti işlemi başarısız oldu", "The extension could not be changed")
        }
        android.util.Log.w("Aero", "extension: $code ${codes.simpleName}", why)
        Ui.notice(says)
    }

    // The store

    private const val STORE = "https://addons.mozilla.org/api/v5/addons/"

    private fun get(id: String) = offer(JSONObject(fetch("${STORE}addon/${URLEncoder.encode(id, "UTF-8")}/?app=android").use { it.reader().readText() }))

    suspend fun search(text: String, page: Int): List<Offer> = withContext(Dispatchers.IO) {
        val what = if (text.isBlank()) "promoted=recommended&sort=users" else "q=" + URLEncoder.encode(text.trim(), "UTF-8")
        val answer = fetch("${STORE}search/?app=android&type=extension&page_size=25&page=$page&$what").use { it.reader().readText() }
        val list = JSONObject(answer).getJSONArray("results")
        (0 until list.length()).mapNotNull { runCatching { offer(list.getJSONObject(it)) }.getOrNull() }
    }

    internal fun offer(a: JSONObject): Offer {
        fun text(name: String): String {
            val all = a.optJSONObject(name) ?: return a.optString(name)
            fun of(key: String) = if (all.isNull(key)) null else all.optString(key).ifEmpty { null }
            return of(Locale.getDefault().language) ?: of("en-US") ?: of(all.optString("_default")) ?: all.keys().asSequence().firstNotNullOfOrNull(::of).orEmpty()
        }
        val promoted = a.opt("promoted")?.toString().orEmpty()
        return Offer(
            a.getString("guid"), text("name"), text("summary").replace(Regex("<[^>]*>"), "").trim(),
            a.optLong("average_daily_users"), "recommended" in promoted,
            a.getJSONObject("current_version").getJSONObject("file").getString("url"), a.optString("icon_url"),
        )
    }

    // What an extension asks for, in words

    fun wanted(permissions: Array<out String>, origins: Array<out String>, data: Array<out String>): String {
        val lines = ArrayList<String>()
        val everywhere = origins.any { it == "<all_urls>" || it.startsWith("*://*/") || it.startsWith("http://*/") || it.startsWith("https://*/") }
        if (everywhere) lines += tr("Bütün sitelerdeki verilerine erişebilir", "Can access your data on all websites")
        else if (origins.isNotEmpty()) {
            val sites = origins.map { it.substringAfter("://").substringBefore('/').removePrefix("*.") }.distinct()
            lines += tr("Şu sitelerdeki verilerine erişebilir: ", "Can access your data on: ") + sites.take(4).joinToString() + if (sites.size > 4) " +${sites.size - 4}" else ""
        }
        lines += permissions.mapNotNull { WORDS[it] }.distinct()
        if (data.any { it != "none" }) lines += tr("Geliştiricisine veri gönderir", "Sends data to its developer") + ": " + data.filter { it != "none" }.joinToString()
        if (lines.isEmpty()) return tr("Özel bir izin istemiyor.", "Asks for no special permission.")
        return lines.joinToString("\n") { "•  $it" }
    }

    private val WORDS = mapOf(
        "tabs" to tr("Açık sekmelerini görebilir", "Can see your open tabs"),
        "webNavigation" to tr("Hangi sayfalara gittiğini görebilir", "Can see which pages you visit"),
        "history" to tr("Geçmişini okuyabilir", "Can read your history"),
        "bookmarks" to tr("Yer imlerini okuyup değiştirebilir", "Can read and change bookmarks"),
        "downloads" to tr("Dosya indirebilir", "Can download files"),
        "privacy" to tr("Gizlilik ayarlarını değiştirebilir", "Can change privacy settings"),
        "proxy" to tr("İnternet trafiğini yönlendirebilir", "Can route your internet traffic"),
        "clipboardRead" to tr("Panodakini okuyabilir", "Can read the clipboard"),
        "clipboardWrite" to tr("Panoya yazabilir", "Can write to the clipboard"),
        "geolocation" to tr("Konumunu görebilir", "Can see your location"),
        "notifications" to tr("Bildirim gösterebilir", "Can show notifications"),
        "browsingData" to tr("Tarama verilerini silebilir", "Can delete browsing data"),
        "nativeMessaging" to tr("Başka programlarla konuşabilir", "Can talk to other programs"),
        "management" to tr("Öteki eklentileri yönetebilir", "Can manage other extensions"),
    )
}
