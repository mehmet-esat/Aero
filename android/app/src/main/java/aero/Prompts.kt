package aero

import android.app.DatePickerDialog
import android.app.TimePickerDialog
import android.content.Intent
import android.net.Uri
import kotlinx.coroutines.withContext
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import android.provider.OpenableColumns
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime
import java.time.temporal.IsoFields
import java.time.temporal.TemporalAdjusters
import org.mozilla.geckoview.AllowOrDeny
import org.mozilla.geckoview.Autocomplete
import org.mozilla.geckoview.GeckoResult
import org.mozilla.geckoview.GeckoSession
import org.mozilla.geckoview.GeckoSession.PromptDelegate
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ChoicePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.DateTimePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.FilePrompt
import org.mozilla.geckoview.GeckoSession.PromptDelegate.PromptResponse

private typealias Reply = GeckoResult<PromptResponse>

/** What a page asks with `alert`, `<select>`, `<input type=file>` and the like. `tab` is null for an extension's popup. */
class Prompts(private val tab: Tab?) : PromptDelegate {
    private val site get() = tab?.let { shortHost(it.url) } ?: tr("Eklenti", "Extension")

    override fun onAlertPrompt(session: GeckoSession, prompt: PromptDelegate.AlertPrompt): Reply {
        val reply = Reply()
        val done = { reply.complete(prompt.dismiss()) }
        Ui.ask(site, prompt.message, tr("Tamam", "OK"), no = done, noLabel = null, tab = tab, onYes = done)
        return reply
    }

    override fun onButtonPrompt(session: GeckoSession, prompt: PromptDelegate.ButtonPrompt): Reply {
        val reply = Reply()
        Ui.ask(site, prompt.message, tr("Tamam", "OK"), no = { reply.complete(prompt.confirm(PromptDelegate.ButtonPrompt.Type.NEGATIVE)) }, tab = tab) {
            reply.complete(prompt.confirm(PromptDelegate.ButtonPrompt.Type.POSITIVE))
        }
        return reply
    }

    override fun onTextPrompt(session: GeckoSession, prompt: PromptDelegate.TextPrompt): Reply {
        val reply = Reply()
        val text = mutableStateOf(prompt.defaultValue.orEmpty())
        Ui.ask(site, prompt.message, tr("Tamam", "OK"), no = { reply.complete(prompt.dismiss()) }, body = { Field(text, "") }, tab = tab) {
            reply.complete(prompt.confirm(text.value))
        }
        return reply
    }

    override fun onAuthPrompt(session: GeckoSession, prompt: PromptDelegate.AuthPrompt): Reply {
        val reply = Reply()
        val name = mutableStateOf(prompt.authOptions.username.orEmpty())
        val password = mutableStateOf(prompt.authOptions.password.orEmpty())
        val only = prompt.authOptions.flags and PromptDelegate.AuthPrompt.AuthOptions.Flags.ONLY_PASSWORD != 0
        val body = @androidx.compose.runtime.Composable {
            if (!only) Field(name, tr("Kullanıcı adı", "User name"))
            Field(password, tr("Parola", "Password"), secret = true)
        }
        Ui.ask(tr("$site giriş istiyor", "$site asks you to sign in"), prompt.message, tr("Giriş yap", "Sign in"), no = { reply.complete(prompt.dismiss()) }, body = body, tab = tab) {
            reply.complete(if (only) prompt.confirm(password.value) else prompt.confirm(name.value, password.value))
        }
        return reply
    }

    override fun onChoicePrompt(session: GeckoSession, prompt: ChoicePrompt): Reply {
        val reply = Reply()
        val many = prompt.type == ChoicePrompt.Type.MULTIPLE
        val rows = ArrayList<Pair<ChoicePrompt.Choice, Boolean>>()
        fun add(list: Array<ChoicePrompt.Choice>) {
            for (c in list) {
                val inner = c.items
                rows += c to (inner != null)
                if (inner != null) add(inner)
            }
        }
        add(prompt.choices)
        val chosen = mutableStateListOf<String>().apply { addAll(rows.filter { it.first.selected && !it.second }.map { it.first.id }) }
        lateinit var ask: Ask
        ask = Ask(prompt.title?.ifEmpty { null } ?: site, prompt.message, if (many) tr("Tamam", "OK") else null, tr("Vazgeç", "Cancel"), { reply.complete(prompt.dismiss()) }, {
            Choices(rows, chosen, many) { id ->
                if (many) { if (!chosen.remove(id)) chosen += id } else {
                    Ui.asks.remove(ask)
                    reply.complete(prompt.confirm(id))
                }
            }
        }, tab) { reply.complete(prompt.confirm(chosen.toTypedArray())) }
        Ui.asks += ask
        return reply
    }

    override fun onColorPrompt(session: GeckoSession, prompt: PromptDelegate.ColorPrompt): Reply {
        val reply = Reply()
        val color = mutableStateOf(prompt.defaultValue ?: "#000000")
        Ui.ask(tr("Renk seç", "Choose a colour"), null, tr("Seç", "Choose"), no = { reply.complete(prompt.dismiss()) }, body = { Colours(color, prompt.predefinedValues.orEmpty().filterNotNull()) }, tab = tab) {
            reply.complete(prompt.confirm(color.value))
        }
        return reply
    }

    override fun onDateTimePrompt(session: GeckoSession, prompt: DateTimePrompt): Reply {
        val reply = Reply()
        val activity = MainActivity.now ?: return GeckoResult.fromValue(prompt.dismiss())
        val old = prompt.defaultValue.orEmpty()
        fun answer(text: String) { if (!prompt.isComplete) reply.complete(prompt.confirm(text)) }
        fun dismiss() { if (!prompt.isComplete) reply.complete(prompt.dismiss()) }
        fun time(then: (LocalTime) -> Unit) {
            val at = runCatching { LocalTime.parse(old.substringAfter('T')) }.getOrDefault(LocalTime.now())
            TimePickerDialog(activity, { _, h, m -> then(LocalTime.of(h, m)) }, at.hour, at.minute, android.text.format.DateFormat.is24HourFormat(activity))
                .apply { setOnCancelListener { dismiss() } }.show()
        }
        fun date(then: (LocalDate) -> Unit) {
            val at = runCatching { LocalDate.parse(old.substringBefore('T').let { if (it.length == 7) "$it-01" else it }) }.getOrDefault(LocalDate.now())
            DatePickerDialog(activity, { _, y, m, d -> then(LocalDate.of(y, m + 1, d)) }, at.year, at.monthValue - 1, at.dayOfMonth)
                .apply { setOnCancelListener { dismiss() } }.show()
        }
        when (prompt.type) {
            DateTimePrompt.Type.TIME -> time { answer("%02d:%02d".format(java.util.Locale.ROOT, it.hour, it.minute)) }
            DateTimePrompt.Type.DATETIME_LOCAL -> date { d -> time { answer("%sT%02d:%02d".format(java.util.Locale.ROOT, d, it.hour, it.minute)) } }
            DateTimePrompt.Type.MONTH -> date { answer(it.toString().take(7)) }
            DateTimePrompt.Type.WEEK -> date {
                val day = it.with(TemporalAdjusters.previousOrSame(DayOfWeek.MONDAY))
                answer("%04d-W%02d".format(java.util.Locale.ROOT, day.get(IsoFields.WEEK_BASED_YEAR), day.get(IsoFields.WEEK_OF_WEEK_BASED_YEAR)))
            }
            else -> date { answer(it.toString()) }
        }
        return reply
    }

    override fun onFilePrompt(session: GeckoSession, prompt: FilePrompt): Reply {
        val reply = Reply()
        val activity = MainActivity.now ?: return GeckoResult.fromValue(prompt.dismiss())
        val types = prompt.mimeTypes.orEmpty().filterNotNull().filter { '/' in it }
        val folder = prompt.type == FilePrompt.Type.FOLDER
        val intent = if (folder) Intent(Intent.ACTION_OPEN_DOCUMENT_TREE) else Intent(Intent.ACTION_GET_CONTENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = types.singleOrNull() ?: "*/*"
            if (types.size > 1) putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, prompt.type == FilePrompt.Type.MULTIPLE)
        }
        activity.forResult(intent) { data ->
            val clip = data?.clipData
            val uris: List<Uri> = if (clip != null) (0 until clip.itemCount).map { clip.getItemAt(it).uri } else listOfNotNull(data?.data)
            scope.launch {
                val files = if (folder) uris else withContext(Dispatchers.IO) { uris.mapNotNull(::copied) }
                if (files.size < uris.size) Ui.notice(tr("Dosya okunamadı", "The file could not be read"))
                reply.complete(
                    when {
                        files.isEmpty() -> prompt.dismiss()
                        prompt.type == FilePrompt.Type.MULTIPLE -> prompt.confirm(app, files.toTypedArray())
                        else -> prompt.confirm(app, files.first())
                    },
                )
            }
        }
        return reply
    }

    override fun onPopupPrompt(session: GeckoSession, prompt: PromptDelegate.PopupPrompt): Reply {
        val url = prompt.targetUri
        Ui.notice(tr("Açılır pencere engellendi", "Pop-up blocked"), if (url != null) tr("Aç", "Open") else null) {
            if (url != null) Browser.open(url, private = tab?.private == true, opener = tab)
        }
        return GeckoResult.fromValue(prompt.confirm(AllowOrDeny.DENY))
    }

    override fun onRedirectPrompt(session: GeckoSession, prompt: PromptDelegate.RedirectPrompt): Reply {
        val url = prompt.targetUri
        Ui.notice(tr("Yönlendirme engellendi", "Redirect blocked"), if (url != null) tr("Git", "Go") else null) { if (url != null && tab != null) Browser.load(tab, url) }
        return GeckoResult.fromValue(prompt.confirm(AllowOrDeny.DENY))
    }

    override fun onBeforeUnloadPrompt(session: GeckoSession, prompt: PromptDelegate.BeforeUnloadPrompt): Reply {
        val reply = Reply()
        Ui.ask(tr("Sayfadan çıkılsın mı?", "Leave this page?"), tr("Yazdıkların kaybolabilir.", "What you typed may be lost."), tr("Çık", "Leave"), no = { reply.complete(prompt.confirm(AllowOrDeny.DENY)) }, tab = tab) {
            reply.complete(prompt.confirm(AllowOrDeny.ALLOW))
        }
        return reply
    }

    override fun onRepostConfirmPrompt(session: GeckoSession, prompt: PromptDelegate.RepostConfirmPrompt): Reply {
        val reply = Reply()
        Ui.ask(tr("Form yeniden gönderilsin mi?", "Send the form again?"), tr("Sayfa, doldurduğun formu bir kez daha gönderecek.", "The page will send the form you filled in once more."), tr("Gönder", "Send"), no = { reply.complete(prompt.confirm(AllowOrDeny.DENY)) }, tab = tab) {
            reply.complete(prompt.confirm(AllowOrDeny.ALLOW))
        }
        return reply
    }

    override fun onSharePrompt(session: GeckoSession, prompt: PromptDelegate.SharePrompt): Reply {
        share(listOfNotNull(prompt.text, prompt.uri).joinToString("\n"))
        return GeckoResult.fromValue(prompt.confirm(PromptDelegate.SharePrompt.Result.SUCCESS))
    }

    override fun onLoginSave(session: GeckoSession, request: PromptDelegate.AutocompleteRequest<Autocomplete.LoginSaveOption>): Reply =
        GeckoResult.fromValue(request.dismiss())
}

fun share(text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    app.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
}

/** Files handed to pages. Emptied at every start. */
val uploads get() = app.cacheDir.resolve("uploads")

/** The engine opens files by their path, which Android gives no app: the page gets a copy. */
private fun copied(uri: Uri): Uri? = runCatching {
    val name = app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
    // The name comes from another app: it must not lead out of the folder.
    val safe = name.orEmpty().replace(Regex("[/\\\\\\x00]"), "_").takeIf { it.isNotBlank() && it != "." && it != ".." } ?: "file"
    val file = uploads.resolve(java.util.UUID.randomUUID().toString()).apply { mkdirs() }.resolve(safe)
    app.contentResolver.openInputStream(uri)!!.use { from -> file.outputStream().use(from::copyTo) }
    Uri.fromFile(file)
}.getOrNull()
