package aero

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.PlaybackState
import android.os.IBinder
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.MediaSession

/** Sound and video of a page: shown in the notifications, and kept running when Aero is not in front. */
class Media(private val tab: Tab) : MediaSession.Delegate {
    override fun onActivated(session: GeckoSession, media: MediaSession) { tab.media = media }
    override fun onDeactivated(session: GeckoSession, media: MediaSession) { tab.media = null; playing(false); if (now === tab) end() }
    override fun onPlay(session: GeckoSession, media: MediaSession) { tab.media = media; playing(true); now = tab; update() }
    override fun onPause(session: GeckoSession, media: MediaSession) { playing(false); if (now === tab) update() }
    override fun onStop(session: GeckoSession, media: MediaSession) { playing(false); if (now === tab) end() }
    override fun onMetadata(session: GeckoSession, media: MediaSession, meta: MediaSession.Metadata) {
        title = meta.title.orEmpty()
        artist = meta.artist.orEmpty()
        picture = null
        meta.artwork?.getBitmap(256)?.accept({ picture = it; if (now === tab) update() }, {})
        if (now === tab) update()
    }

    private fun playing(on: Boolean) { tab.playing = on }

    companion object {
        var now: Tab? = null
        var title = ""
        var artist = ""
        var picture: Bitmap? = null

        fun update() { runCatching { app.startForegroundService(Intent(app, MediaService::class.java)) } }
        fun end() { now = null; title = ""; artist = ""; picture = null; app.stopService(Intent(app, MediaService::class.java)) }
    }
}

class MediaService : Service() {
    private lateinit var session: android.media.session.MediaSession

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        session = android.media.session.MediaSession(this, "Aero")
        session.setCallback(object : android.media.session.MediaSession.Callback() {
            override fun onPlay() { Media.now?.media?.play() }
            override fun onPause() { Media.now?.media?.pause() }
            override fun onStop() { Media.now?.media?.pause() }
            override fun onSkipToNext() { Media.now?.media?.nextTrack() }
            override fun onSkipToPrevious() { Media.now?.media?.previousTrack() }
        })
        session.isActive = true
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) { "play" -> Media.now?.media?.play(); "pause" -> Media.now?.media?.pause() }
        val tab = Media.now
        val plays = tab?.playing == true
        startForeground(2, note(tab, plays))
        if (tab == null) stopSelf() else if (!plays) stopForeground(STOP_FOREGROUND_DETACH)
        return START_NOT_STICKY
    }

    private fun note(tab: Tab?, plays: Boolean): Notification {
        // A private page does not put its name on the lock screen.
        val title = if (tab?.private != false) "Aero" else Media.title.ifEmpty { tab.name }
        val text = if (tab?.private != false) tr("Gizli sekmede oynuyor", "Playing in a private tab") else Media.artist.ifEmpty { shortHost(tab.url) }
        session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title).putString(MediaMetadata.METADATA_KEY_ARTIST, text).build())
        session.setPlaybackState(
            PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE)
                .setState(if (plays) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED, PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f).build(),
        )
        val act = Intent(this, MediaService::class.java).setAction(if (plays) "pause" else "play")
        val button = Notification.Action.Builder(
            Icon.createWithResource(this, if (plays) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play),
            if (plays) tr("Duraklat", "Pause") else tr("Oynat", "Play"),
            PendingIntent.getForegroundService(this, 1, act, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT),
        ).build()
        return Notification.Builder(this, channel("media", tr("Oynatılan medya", "Media playing")))
            .setSmallIcon(R.drawable.note)
            .setContentTitle(title)
            .setContentText(text)
            .setLargeIcon(if (tab?.private == false) Media.picture else null)
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0))
            .addAction(button)
            .setOngoing(plays)
            .setContentIntent(openAero())
            .build()
    }

    override fun onDestroy() { session.release() }
}
