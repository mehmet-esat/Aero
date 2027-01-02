package aero

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.provider.MediaStore
import android.webkit.URLUtil
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.mozilla.geckoview.GeckoWebExecutor
import org.mozilla.geckoview.WebRequest
import org.mozilla.geckoview.WebResponse

class Download(val id: Long, val name: String, val mime: String, val total: Long, val at: Long) {
    enum class Status { Running, Done, Failed }
    var uri = ""
    var done by mutableLongStateOf(0)
    var status by mutableStateOf(Status.Running)
    var job: Job? = null
}

/** Files go to the phone's own Downloads folder. */
object Downloads {
    val all = mutableStateListOf<Download>()
    val running get() = all.count { it.status == Download.Status.Running }

    fun start() { all += Browser.store.downloads() }

    /** An address as it is: a picture, a linked file. */
    fun from(url: String, private: Boolean) {
        val flags = if (private) GeckoWebExecutor.FETCH_FLAGS_PRIVATE else GeckoWebExecutor.FETCH_FLAGS_NONE
        GeckoWebExecutor(Browser.runtime).fetch(WebRequest(url), flags).accept(
            { if (it != null) take(it, private) },
            { Ui.notice(tr("İndirilemedi", "Could not be downloaded")) },
        )
    }

    fun take(response: WebResponse, private: Boolean) {
        val body = response.body ?: return Ui.notice(tr("İndirilemedi", "Could not be downloaded"))
        fun header(name: String) = response.headers.entries.firstOrNull { it.key.equals(name, true) }?.value
        val type = header("content-type")?.substringBefore(';')?.trim().orEmpty().ifEmpty { "application/octet-stream" }
        val name = fileName(response.uri, header("content-disposition"), type)
        val download = Download(System.currentTimeMillis(), name, type, header("content-length")?.toLongOrNull() ?: -1, System.currentTimeMillis())
        all.add(0, download)
        response.setReadTimeoutMillis(60_000)
        MainActivity.now?.askForNotifications()
        runCatching { app.startForegroundService(Intent(app, DownloadService::class.java)) }
        Ui.notice(tr("İndiriliyor: $name", "Downloading: $name"), tr("Göster", "Show")) { Library.at = Library.Part.Downloads; Ui.screen = Screen.Library }
        download.job = scope.launch {
            val files = app.contentResolver
            var uri: Uri? = null
            try {
                withContext(Dispatchers.IO) {
                    uri = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
                        put(MediaStore.Downloads.DISPLAY_NAME, name)
                        put(MediaStore.Downloads.MIME_TYPE, type)
                        put(MediaStore.Downloads.IS_PENDING, 1)
                    }) ?: throw java.io.IOException("no place for $name")
                    body.use { from ->
                        files.openOutputStream(uri!!)!!.use { to ->
                            val block = ByteArray(64 * 1024)
                            var sum = 0L
                            var shown = 0L
                            while (true) {
                                ensureActive()
                                val n = from.read(block)
                                if (n < 0) break
                                to.write(block, 0, n)
                                sum += n
                                val now = System.nanoTime() / 200_000_000
                                if (now != shown) { shown = now; download.done = sum }
                            }
                            download.done = sum
                            if (download.total in 1..Long.MAX_VALUE && header("content-encoding") == null && sum < download.total) throw java.io.IOException("$sum of ${download.total}")
                        }
                    }
                    files.update(uri!!, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
                    download.uri = uri.toString()
                    if (!private) Browser.store.downloaded(download)
                }
                download.status = Download.Status.Done
                Ui.notice(tr("İndi: $name", "Downloaded: $name"), tr("Aç", "Open")) { open(download) }
            } catch (why: Exception) {
                uri?.let { files.delete(it, null, null) }
                if (why is CancellationException) { all.remove(download); return@launch }
                android.util.Log.w("Aero", "download", why)
                download.status = Download.Status.Failed
                Ui.notice(tr("Yarım kaldı: $name", "Broken off: $name"))
            }
        }
    }

    internal fun fileName(url: String, disposition: String?, type: String): String {
        // `guessFileName` does not know the form that can carry Turkish letters.
        val exact = disposition?.let { Regex("filename\\*\\s*=\\s*UTF-8''([^;]+)", RegexOption.IGNORE_CASE).find(it) }?.groupValues?.get(1)
            ?.let { runCatching { Uri.decode(it.trim('"', ' ')) }.getOrNull() }
        val name = exact ?: URLUtil.guessFileName(url, disposition, type)
        return name.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").trim('.', ' ').takeLast(120).ifEmpty { "download" }
    }

    fun open(d: Download) {
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(d.uri), d.mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { app.startActivity(view) }.onFailure { Ui.notice(tr("Bu dosyayı açacak uygulama yok", "No app can open this file")) }
    }

    /** Off the list. The file stays. */
    fun forget(d: Download) {
        if (d.status == Download.Status.Running) { d.job?.cancel(); return }
        all.remove(d)
        Browser.store.forgetDownload(d.id)
    }
}

fun size(bytes: Long) = android.text.format.Formatter.formatShortFileSize(app, bytes)

fun openAero(): PendingIntent = PendingIntent.getActivity(app, 0, Intent(app, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)

fun channel(id: String, name: String): String {
    app.getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel(id, name, NotificationManager.IMPORTANCE_LOW))
    return id
}

/** Keeps Android from ending Aero while files arrive. */
class DownloadService : Service() {
    private var job: Job? = null
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(1, note())
        if (job == null) job = scope.launch {
            val notes = getSystemService(NotificationManager::class.java)
            do {
                kotlinx.coroutines.delay(700)
                notes.notify(1, note())
            } while (Downloads.running > 0)
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() { job?.cancel() }

    private fun note(): Notification {
        val now = Downloads.all.filter { it.status == Download.Status.Running }
        val total = now.sumOf { it.total }
        val known = now.isNotEmpty() && now.all { it.total > 0 }
        val percent = if (known) (now.sumOf { it.done } * 100 / total).toInt() else 0
        return Notification.Builder(this, channel("downloads", tr("İndirmeler", "Downloads")))
            .setSmallIcon(R.drawable.note)
            .setContentTitle(if (now.size == 1) now[0].name else tr("${now.size} dosya indiriliyor", "Downloading ${now.size} files"))
            .setContentText(size(now.sumOf { it.done }))
            .setProgress(100, percent, !known)
            .setOngoing(true)
            .setContentIntent(openAero())
            .build()
    }
}
