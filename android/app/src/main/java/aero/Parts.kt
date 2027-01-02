package aero

import android.graphics.Bitmap
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.ripple
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.mozilla.geckoview.GeckoSession.PromptDelegate.ChoicePrompt

// The colours of Aero on the computer: crates/aero-app/src/theme.rs

val ACCENTS = listOf(
    tr("Şeftali", "Peach") to Color(0xffffc299), tr("Mercan", "Coral") to Color(0xffff9e8a), tr("Altın", "Gold") to Color(0xfff2cf63),
    tr("Çimen", "Grass") to Color(0xffa9dc8c), tr("Nane", "Mint") to Color(0xff7fe0c3), tr("Gök", "Sky") to Color(0xff8fc8ff),
    tr("Lavanta", "Lavender") to Color(0xffc3b1ff), tr("Gül", "Rose") to Color(0xffffa8cf), tr("Gümüş", "Silver") to Color(0xffd7dbe2),
)

object Look {
    val accent get() = ACCENTS.getOrElse(Settings.accent) { ACCENTS[0] }.second
    private fun surface(c: Long): Color = if (Settings.accent == 0) Color(c) else lerp(Color(c), accent, 0.055f)
    val ground get() = surface(0xff151517)
    val raised get() = surface(0xff242426)
    val sheet get() = surface(0xff1e1e20)
    val onAccent get() = lerp(Color.Black, accent, 0.14f)
    val text = Color(0xfff1efee)
    val quiet = Color(0xffa9a6a8)
    val line = Color(0x14ffffff)
    val bad = Color(0xffff8f80)
}

val Barlow = FontFamily(Font(R.font.barlow_regular), Font(R.font.barlow_medium, FontWeight.Medium), Font(R.font.barlow_semibold, FontWeight.SemiBold))
val ClockFont = FontFamily(Font(R.font.barlow_clock, FontWeight.Medium))

val Body = TextStyle(fontFamily = Barlow, fontSize = 16.sp, lineHeight = 21.sp, color = Look.text)
val Small = Body.copy(fontSize = 14.sp, lineHeight = 18.sp, color = Look.quiet)
val Head = Body.copy(fontSize = 26.sp, lineHeight = 31.sp, fontWeight = FontWeight.Medium)

@Composable
fun Theme(content: @Composable () -> Unit) = MaterialTheme(
    darkColorScheme(
        primary = Look.accent, onPrimary = Look.onAccent, surface = Look.sheet, onSurface = Look.text, background = Look.ground,
        surfaceContainerLow = Look.sheet, surfaceContainerHigh = Look.sheet, onSurfaceVariant = Look.quiet, outline = Look.quiet,
    ),
    content = content,
)

// Icons: one set, drawn with the same line

private fun line(path: String) = ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
    .addPath(PathParser().parsePathString(path).toNodes(), stroke = SolidColor(Color.White), strokeLineWidth = 1.7f, strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round).build()

object Glyph {
    val back = line("M19 12H5M11 6l-6 6 6 6")
    val forward = line("M5 12h14M13 6l6 6-6 6")
    val reload = line("M19 12a7 7 0 1 1-2.2-5.1M19 4v4h-4")
    val close = line("M6 6l12 12M18 6L6 18")
    val plus = line("M12 5v14M5 12h14")
    val find = line("M17.5 11a6.5 6.5 0 1 1-13 0 6.5 6.5 0 1 1 13 0M16 16l4.5 4.5")
    val menu = line("M5 8h14M5 16h14")
    val star = line("M12 4l2.5 5.1 5.6.8-4 4 .9 5.6-5-2.7-5 2.7.9-5.6-4-4 5.6-.8z")
    val share = line("M12 15V4M8 7.5L12 4l4 3.5M6 12v6a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-6")
    val lock = line("M7 11V8a5 5 0 0 1 10 0v3M6 11h12v8H6z")
    val open = line("M7 11V8a5 5 0 0 1 9.6-2M6 11h12v8H6z")
    val puzzle = line("M9 5.5a2 2 0 1 1 4 0V7h4v4h1.500a2 2 0 1 1 0 4H17v4h-4v-1.500a2 2 0 1 0-4 0V19H5V7h4z")
    val mask = line("M4 9c5-2 11-2 16 0 0 5-2 8-5 8-2 0-2-2-3-2s-1 2-3 2c-3 0-5-3-5-8M8 11.500h1.500M14.500 11.500H16")
    val history = line("M12 7.500V12l3 2M20 12a8 8 0 1 1-2.500-5.800M19.500 3.500v4h-4")
    val download = line("M12 4v11M8 11.500l4 3.500 4-3.500M5 20h14")
    val gear = line("M5 7h8M17 7h2M5 17h2M11 17h8M17 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M11 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0")
    val screen = line("M4 5h16v11H4zM9 20h6")
    val fill = line("M17 7L7 17M7 9.500V17h7.500")
    val up = line("M6 15l6-6 6 6")
    val down = line("M6 9l6 6 6-6")
    val right = line("M9 6l6 6-6 6")
    val home = line("M5 11l7-6 7 6v8H5z")
    val shield = line("M12 3.500l7 2.800v5c0 4.800-2.900 7.700-7 9.200-4.100-1.500-7-4.400-7-9.200v-5z")
    val check = line("M5 12.500l4.500 4.500L19 7.500")
    val copy = line("M9 9h10v11H9zM15 9V4H5v11h4")
    val more = line("M12 6v.01M12 12v.01M12 18v.01")
}

@Composable
fun Glyph(image: ImageVector, size: Dp = 24.dp, tint: Color = Look.text) = Icon(image, null, Modifier.size(size), tint)

/** A button that is only a picture: 48 dp to touch, a name for screen readers. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Touch(image: ImageVector, name: String, modifier: Modifier = Modifier, tint: Color = Look.text, enabled: Boolean = true, onLong: (() -> Unit)? = null, onClick: () -> Unit) = Box(
    modifier.size(48.dp).clip(CircleShape).combinedClickable(enabled = enabled, role = Role.Button, onLongClick = onLong, onClick = onClick).semantics { contentDescription = name },
    Alignment.Center,
) { Glyph(image, tint = if (enabled) tint else tint.copy(alpha = 0.3f)) }

@Composable
fun Say(text: String, modifier: Modifier = Modifier, style: TextStyle = Body, lines: Int = Int.MAX_VALUE) =
    Text(text, modifier, style = style, maxLines = lines, overflow = TextOverflow.Ellipsis)

@Composable
fun Action(text: String, modifier: Modifier = Modifier, strong: Boolean = true, onClick: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.96f else 1f, label = "press")
    Box(
        modifier.graphicsLayer { scaleX = scale; scaleY = scale }.heightIn(min = 48.dp).clip(RoundedCornerShape(24.dp))
            .background(if (strong) Look.accent else Color.Transparent)
            .clickable(touch, ripple(), role = Role.Button, onClick = onClick).padding(horizontal = 22.dp),
        Alignment.Center,
    ) { Say(text, style = Body.copy(fontWeight = FontWeight.SemiBold, color = if (strong) Look.onAccent else Look.accent), lines = 1) }
}

/** Picture, one or two lines, something at the end. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Line(
    title: String, modifier: Modifier = Modifier, under: String? = null, start: (@Composable () -> Unit)? = null, end: (@Composable () -> Unit)? = null,
    onLong: (() -> Unit)? = null, underLines: Int = 1, onClick: (() -> Unit)? = null,
) = Row(
    modifier.fillMaxWidth().heightIn(min = 56.dp)
        .then(if (onClick != null) Modifier.combinedClickable(onLongClick = onLong, onClick = onClick) else Modifier)
        .padding(start = 22.dp, end = if (end != null) 12.dp else 22.dp, top = 8.dp, bottom = 8.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    if (start != null) { Box(Modifier.width(44.dp)) { start() } }
    Column(Modifier.weight(1f)) {
        Say(title, lines = 1)
        if (!under.isNullOrEmpty()) Say(under, style = Small, lines = underLines)
    }
    if (end != null) { Spacer(Modifier.width(8.dp)); end() }
}

@Composable
fun Toggle(title: String, on: Boolean, under: String? = null, start: (@Composable () -> Unit)? = null, change: (Boolean) -> Unit) =
    Line(title, under = under, start = start, underLines = 3, end = { Flip(on, change) }) { change(!on) }

@Composable
fun Flip(on: Boolean, change: (Boolean) -> Unit) = Switch(
    on, change,
    colors = SwitchDefaults.colors(
        checkedTrackColor = Look.accent, checkedThumbColor = Look.onAccent, uncheckedTrackColor = Look.raised, uncheckedThumbColor = Look.quiet, uncheckedBorderColor = Color.Transparent,
    ),
)

@Composable
fun SiteIcon(icon: Bitmap?, name: String, size: Dp = 28.dp) {
    if (icon != null) Image(icon.asImageBitmap(), null, Modifier.size(size).clip(RoundedCornerShape(size / 5)))
    else Box(Modifier.size(size).clip(CircleShape).background(Look.accent.copy(alpha = 0.22f)), Alignment.Center) {
        Say(name.trim().take(1).uppercase().ifEmpty { "•" }, style = Body.copy(fontWeight = FontWeight.SemiBold, fontSize = (size.value * 0.52f).sp, color = Look.accent))
    }
}

/** The icon of an address that has no tab. */
@Composable
fun SiteIconOf(url: String, name: String, size: Dp = 28.dp) {
    val icon by produceState<Bitmap?>(null, hostOf(url)) { value = Icons.of(url) }
    SiteIcon(icon, name, size)
}

@Composable
fun Field(
    text: MutableState<String>, hint: String, modifier: Modifier = Modifier, secret: Boolean = false, action: ImeAction = ImeAction.Default, go: () -> Unit = {},
) = BasicTextField(
    text.value, { text.value = it }, modifier.fillMaxWidth().padding(vertical = 6.dp), textStyle = Body.copy(fontSize = 17.sp), singleLine = true, cursorBrush = SolidColor(Look.accent),
    visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
    keyboardOptions = KeyboardOptions(keyboardType = if (secret) KeyboardType.Password else KeyboardType.Text, imeAction = action),
    keyboardActions = KeyboardActions { go() },
    decorationBox = { inner ->
        Box(Modifier.heightIn(min = 52.dp).clip(RoundedCornerShape(26.dp)).background(Look.raised).padding(horizontal = 20.dp), Alignment.CenterStart) {
            if (text.value.isEmpty()) Say(hint, style = Body.copy(fontSize = 17.sp, color = Look.quiet), lines = 1)
            inner()
        }
    },
)

@Composable
fun Choices(rows: List<Pair<ChoicePrompt.Choice, Boolean>>, chosen: List<String>, many: Boolean, pick: (String) -> Unit) = LazyColumn(Modifier.heightIn(max = 420.dp)) {
    items(rows) { (choice, head) ->
        when {
            choice.separator -> Box(Modifier.fillMaxWidth().padding(vertical = 6.dp).height(1.dp).background(Look.line))
            head -> Say(choice.label, Modifier.padding(top = 14.dp, bottom = 4.dp), Small)
            else -> Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(enabled = !choice.disabled, role = if (many) Role.Checkbox else Role.RadioButton) { pick(choice.id) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Say(choice.label, Modifier.weight(1f).padding(vertical = 6.dp), if (choice.disabled) Small else Body)
                if (choice.id in chosen) Glyph(Glyph.check, tint = Look.accent)
            }
        }
    }
}

@Composable
fun Colours(color: MutableState<String>, given: List<String>) {
    val some = given.ifEmpty { listOf("#000000", "#5b5b5f", "#a9a6a8", "#ffffff", "#d93025", "#ff8a3d", "#f2cf63", "#3ba55c", "#1fa2a6", "#2f7df6", "#6f5be0", "#d6539b") }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        some.chunked(6).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { c ->
                    val shown = runCatching { Color(android.graphics.Color.parseColor(c)) }.getOrDefault(Color.Black)
                    Box(Modifier.size(40.dp).clip(CircleShape).background(shown).border(2.dp, if (c.equals(color.value, true)) Look.accent else Look.line, CircleShape).clickable { color.value = c }.semantics { contentDescription = c })
                }
            }
        }
        Field(color, "#rrggbb")
    }
}

/** A full screen of Aero's own: title, a way back, the content. */
@Composable
fun Sheet(title: String, back: () -> Unit, end: @Composable RowScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxSize().background(Look.ground).clickable(remember { MutableInteractionSource() }, null) {}.statusBarsPadding().navigationBarsPadding().imePadding(),
) {
    Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 8.dp, top = 10.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Touch(Glyph.back, tr("Geri", "Back"), onClick = back)
        Say(title, Modifier.weight(1f).padding(start = 6.dp), Head, 1)
        end()
    }
    content()
}

@Composable
fun Part(text: String) = Say(text, Modifier.padding(start = 22.dp, end = 22.dp, top = 24.dp, bottom = 4.dp), Small.copy(color = Look.accent, fontWeight = FontWeight.Medium))

/** Two or three words next to each other, one of them chosen. */
@Composable
fun Words(words: List<String>, chosen: Int, modifier: Modifier = Modifier, pick: (Int) -> Unit) = Row(modifier.padding(horizontal = 14.dp), Arrangement.spacedBy(2.dp)) {
    words.forEachIndexed { i, word ->
        Box(
            Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(22.dp)).background(if (i == chosen) Look.raised else Color.Transparent).clickable(role = Role.Tab) { pick(i) }.padding(horizontal = 16.dp),
            Alignment.Center,
        ) { Say(word, style = Body.copy(fontWeight = FontWeight.Medium, color = if (i == chosen) Look.text else Look.quiet), lines = 1) }
    }
}

@Composable
fun Nothing(title: String, text: String, modifier: Modifier = Modifier, button: String? = null, act: () -> Unit = {}) = Column(
    modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp),
) {
    Say(title, style = Body.copy(fontSize = 19.sp, fontWeight = FontWeight.Medium))
    Text(text, style = Small, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
    if (button != null) Action(button, Modifier.padding(top = 10.dp), onClick = act)
}

val Shade = Brush.verticalGradient(0f to Color(0x59000000), 0.3f to Color.Transparent, 0.62f to Color.Transparent, 1f to Color(0x8c000000))
