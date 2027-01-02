package aero

import android.Manifest
import android.app.SearchManager
import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts

class MainActivity : ComponentActivity() {
    private var onResult: ((Intent?) -> Unit)? = null
    private var onPermissions: ((Boolean) -> Unit)? = null
    private val results = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        onResult?.invoke(if (it.resultCode == RESULT_OK) it.data else null)
        onResult = null
    }
    private val permissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { got ->
        // Of fine and coarse location one is enough.
        onPermissions?.invoke(got.isEmpty() || got.values.all { it } || got[Manifest.permission.ACCESS_COARSE_LOCATION] == true)
        onPermissions = null
    }

    fun forResult(intent: Intent, then: (Intent?) -> Unit) {
        onResult?.invoke(null)
        onResult = then
        runCatching { results.launch(intent) }.onFailure { onResult = null; then(null) }
    }

    fun forPermissions(names: List<String>, then: (Boolean) -> Unit) {
        onPermissions?.invoke(false)
        onPermissions = then
        permissions.launch(names.toTypedArray())
    }

    fun askForNotifications() {
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED && onPermissions == null)
            forPermissions(listOf(Manifest.permission.POST_NOTIFICATIONS)) {}
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dark = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(dark, dark)
        now = this
        Browser.start()
        if (savedInstanceState == null) take(intent)
        setContent { Aero() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    /** A link or a text from another app. */
    private fun take(intent: Intent) {
        val text = when (intent.action) {
            Intent.ACTION_VIEW -> intent.dataString?.takeIf(::isWeb)
            Intent.ACTION_WEB_SEARCH -> intent.getStringExtra(SearchManager.QUERY)
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)?.let { Regex("https?://\\S+").find(it)?.value ?: it }
            else -> null
        } ?: return
        Ui.screen = null
        val url = resolve(text) ?: return
        val empty = Browser.current?.takeIf { it.home && !it.private }
        if (empty != null) Browser.load(empty, url) else Browser.open(url)
    }

    override fun onStart() { super.onStart(); Browser.visible(true) }
    override fun onStop() { Browser.visible(false); super.onStop() }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        Browser.runtime.configurationChanged(new)
    }

    @Suppress("DEPRECATION")
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL || level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) Browser.sleepAll()
    }

    override fun onDestroy() {
        if (now === this) now = null
        super.onDestroy()
    }

    companion object {
        /** The window, while there is one. */
        var now: MainActivity? = null
            private set
    }
}
