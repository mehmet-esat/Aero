package aero

import android.app.Application
import android.os.Handler
import android.os.Looper
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

lateinit var app: App
    private set

/** Work that outlives a screen. Starts on the main thread, as GeckoView demands. */
val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
val main = Handler(Looper.getMainLooper())

/** The engine's own processes create this class as well, so nothing else may happen here. */
class App : Application() {
    override fun onCreate() {
        super.onCreate()
        app = this
    }
}

fun tr(turkish: String, english: String) = if (Locale.getDefault().language == "tr") turkish else english
