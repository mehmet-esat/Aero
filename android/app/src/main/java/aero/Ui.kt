package aero

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.mozilla.geckoview.GeckoSession

enum class Screen { Address, Tabs, Extensions, Library, Settings }

class Notice(val text: String, val button: String?, val act: () -> Unit)

/** A question with two answers. Something between title and buttons is drawn by `body`. */
class Ask(
    val title: String, val text: String?, val yes: String?, val no: String?,
    val onNo: () -> Unit, val body: (@Composable () -> Unit)?,
    /** Whose question it is. It is only seen with its page, and answered with no when that is closed. */
    val tab: Tab?, val onYes: () -> Unit,
)

/** What is on the screen besides the page. */
object Ui {
    var screen by mutableStateOf<Screen?>(null)
    var menu by mutableStateOf(false)
    var find by mutableStateOf(false)
    var fullscreen by mutableStateOf(false)
    /** The link or picture that is held down. */
    var pressed by mutableStateOf<Pair<Tab, GeckoSession.ContentDelegate.ContextElement>?>(null)
    val asks = mutableStateListOf<Ask>()
    var notice by mutableStateOf<Notice?>(null)
    /** 0: the bar is there. 1: it is gone. */
    var hidden by mutableFloatStateOf(0f)
    private var scrollY = 0

    fun ask(title: String, text: String?, yes: String?, no: () -> Unit = {}, noLabel: String? = tr("Vazgeç", "Cancel"), body: (@Composable () -> Unit)? = null, tab: Tab? = null, onYes: () -> Unit) {
        asks += Ask(title, text, yes, noLabel, no, body, tab, onYes)
    }

    fun ended(tab: Tab) = asks.filter { it.tab === tab }.forEach { asks.remove(it); it.onNo() }

    fun notice(text: String, button: String? = null, act: () -> Unit = {}) { notice = Notice(text, button, act) }

    fun scrolled(y: Int) {
        val by = y - scrollY
        scrollY = y
        if (find || kotlin.math.abs(by) > 1200) return
        hidden = if (y <= 0) 0f else (hidden + by / BAR_TRAVEL).coerceIn(0f, 1f)
    }
    fun showBar() { hidden = 0f }

    private const val BAR_TRAVEL = 160f
}
