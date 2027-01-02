package aero

import android.content.Intent
import android.os.Build
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * New versions of Aero. The engine gets its security fixes only this way, so it is looked for
 * twice a day. Android itself refuses an update that is not signed with Aero's key.
 */
object Updates {
    private const val WHERE = "https://raw.githubusercontent.com/mehmet-esat/Aero-Releases/main/android.json"

    class New(val version: String, val url: String, val sha256: String)
    enum class State { Idle, Looking, Loading }

    var new by mutableStateOf<New?>(null)
        private set
    var state by mutableStateOf(State.Idle)
        private set

    fun start() = scope.launch {
        // The package that was installed last and the files pages got are of no more use.
        withContext(Dispatchers.IO) { app.cacheDir.resolve("updates").deleteRecursively(); uploads.deleteRecursively() }
        delay(20_000)
        while (true) {
            if (System.currentTimeMillis() - Settings.updateChecked > 12 * 3_600_000L) look(false)
            delay(3_600_000)
        }
    }

    fun look(asked: Boolean) = scope.launch {
        if (state != State.Idle) return@launch
        state = State.Looking
        val found = withContext(Dispatchers.IO) { runCatching { read(JSONObject(fetch(WHERE).use { it.reader().readText() }), Build.SUPPORTED_ABIS.toList()) } }
        state = State.Idle
        if (found.isSuccess) Settings.updateChecked = System.currentTimeMillis()
        new = found.getOrNull()?.takeIf { newer(it.version, BuildConfig.VERSION_NAME) } ?: new
        val it = new
        when {
            it != null -> Ui.notice(tr("Aero ${it.version} hazır", "Aero ${it.version} is ready"), tr("Güncelle", "Update")) { install() }
            asked && found.isSuccess -> Ui.notice(tr("Aero güncel", "Aero is up to date"))
            asked -> Ui.notice(tr("Güncelleme denetlenemedi", "Could not look for updates"))
        }
    }

    internal fun read(json: JSONObject, abis: List<String>): New? {
        val files = json.getJSONObject("files")
        val file = abis.firstNotNullOfOrNull(files::optJSONObject) ?: return null
        return New(json.getString("version"), file.getString("url"), file.getString("sha256"))
    }

    internal fun newer(a: String, b: String): Boolean {
        fun parts(v: String) = v.split('.').map { it.toIntOrNull() ?: 0 }
        val (x, y) = parts(a) to parts(b)
        for (i in 0 until maxOf(x.size, y.size)) { val c = x.getOrElse(i) { 0 } - y.getOrElse(i) { 0 }; if (c != 0) return c > 0 }
        return false
    }

    fun install() = scope.launch {
        val it = new ?: return@launch
        if (state != State.Idle) return@launch
        state = State.Loading
        Ui.notice(tr("Güncelleme indiriliyor", "Downloading the update"))
        val file = withContext(Dispatchers.IO) {
            runCatching {
                val file = app.cacheDir.resolve("updates").apply { mkdirs() }.resolve("aero-${it.version}.apk")
                val sum = MessageDigest.getInstance("SHA-256")
                fetch(it.url).use { from -> file.outputStream().use { to ->
                    val block = ByteArray(64 * 1024)
                    while (true) { val n = from.read(block); if (n < 0) break; sum.update(block, 0, n); to.write(block, 0, n) }
                } }
                check(sum.digest().joinToString("") { b -> "%02x".format(b) }.equals(it.sha256, true)) { file.delete(); "wrong checksum" }
                file
            }.getOrNull()
        }
        state = State.Idle
        if (file == null) return@launch Ui.notice(tr("Güncelleme indirilemedi", "The update could not be downloaded"))
        val uri = FileProvider.getUriForFile(app, app.packageName + ".files", file)
        app.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
