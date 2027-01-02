package aero

import android.content.pm.PackageManager
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoRuntime
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PermissionDelegate
import org.mozilla.geckoview.GeckoSession.PermissionDelegate.ContentPermission

/** Camera, location, notifications: asked per site, and then of Android. The engine remembers the answer. */
class Permissions(private val tab: Tab) : PermissionDelegate {
    override fun onAndroidPermissionsRequest(session: GeckoSession, permissions: Array<out String>?, callback: PermissionDelegate.Callback) {
        val missing = permissions.orEmpty().filter { app.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (missing.isEmpty()) return callback.grant()
        val activity = MainActivity.now ?: return callback.reject()
        activity.forPermissions(missing) { if (it) callback.grant() else callback.reject() }
    }

    override fun onContentPermissionRequest(session: GeckoSession, perm: ContentPermission): GeckoResult<Int>? {
        val what = when (perm.permission) {
            PermissionDelegate.PERMISSION_GEOLOCATION -> tr("konumunu öğrenmek istiyor", "wants to know your location")
            PermissionDelegate.PERMISSION_PERSISTENT_STORAGE -> tr("bu telefonda kalıcı veri saklamak istiyor", "wants to keep data on this phone")
            PermissionDelegate.PERMISSION_MEDIA_KEY_SYSTEM_ACCESS -> tr("korumalı içerik oynatmak istiyor", "wants to play protected content")
            PermissionDelegate.PERMISSION_STORAGE_ACCESS -> tr("başka bir sitenin içinde çerezlerini kullanmak istiyor", "wants to use its cookies inside another site")
            PermissionDelegate.PERMISSION_LOCAL_DEVICE_ACCESS, PermissionDelegate.PERMISSION_LOCAL_NETWORK_ACCESS ->
                tr("yerel ağındaki cihazlara erişmek istiyor", "wants to reach devices in your network")
            PermissionDelegate.PERMISSION_AUTOPLAY_INAUDIBLE -> return GeckoResult.fromValue(ContentPermission.VALUE_ALLOW)
            // Sound may start once the page was touched, as the play button is often in another
            // site than the player. "Prompt" is a no that the engine does not keep.
            PermissionDelegate.PERMISSION_AUTOPLAY_AUDIBLE -> {
                return GeckoResult.fromValue(if (tab.touched) ContentPermission.VALUE_ALLOW else ContentPermission.VALUE_PROMPT)
            }
            // Notifications, virtual reality
            else -> return GeckoResult.fromValue(ContentPermission.VALUE_DENY)
        }
        val answer = GeckoResult<Int>()
        val site = shortHost(perm.thirdPartyOrigin?.ifEmpty { null } ?: perm.uri)
        Ui.ask("$site $what", null, tr("İzin ver", "Allow"), no = { answer.complete(ContentPermission.VALUE_DENY) }, noLabel = tr("Verme", "Deny"), tab = tab) {
            answer.complete(ContentPermission.VALUE_ALLOW)
        }
        return answer
    }

    override fun onMediaPermissionRequest(
        session: GeckoSession, uri: String, video: Array<out PermissionDelegate.MediaSource>?, audio: Array<out PermissionDelegate.MediaSource>?, callback: PermissionDelegate.MediaCallback,
    ) {
        val camera = video.orEmpty().filter { it.source == PermissionDelegate.MediaSource.SOURCE_CAMERA }
        // The front one: calls are what it is mostly asked for.
        val eye = camera.firstOrNull { it.name?.contains("front", true) == true } ?: camera.firstOrNull()
        val ear = audio.orEmpty().firstOrNull { it.source == PermissionDelegate.MediaSource.SOURCE_MICROPHONE }
        val what = when {
            eye != null && ear != null -> tr("kameranı ve mikrofonunu kullanmak istiyor", "wants to use your camera and microphone")
            eye != null -> tr("kameranı kullanmak istiyor", "wants to use your camera")
            ear != null -> tr("mikrofonunu kullanmak istiyor", "wants to use your microphone")
            else -> return callback.reject()
        }
        Ui.ask("${shortHost(uri)} $what", null, tr("İzin ver", "Allow"), no = { callback.reject() }, noLabel = tr("Verme", "Deny"), tab = tab) { callback.grant(eye, ear) }
    }

    companion object {
        /** The engine keeps the answer about sound per site and for ever; it belongs to one page. */
        fun forgetSound(runtime: GeckoRuntime) {
            runtime.storageController.allPermissions.accept({ all ->
                all.orEmpty().filter { it.permission == PermissionDelegate.PERMISSION_AUTOPLAY_AUDIBLE && it.value != ContentPermission.VALUE_PROMPT }
                    .forEach { runtime.storageController.setPermission(it, ContentPermission.VALUE_PROMPT) }
            }, {})
        }
    }
}
