package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.graphics.Paint
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.platform.LocalDensity
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiResult
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData

// Preserve the legacy five flags and first shortcut bank verbatim.
internal class GridSettings(
    config: String,
) {
    private val parts = config.split('\u001e')
    val flags = parts.first().take(5).padEnd(5, '0') + (parts.getOrNull(1) ?: "100").take(3).padEnd(3, '0')
    val quick = entries(parts.first().drop(5))
    val marks = entries(parts.getOrNull(2).orEmpty())

    // digits, wheel, tone ring, POJ dot, wheel style, mint tint, bead tint
    val extra = (parts.getOrNull(3) ?: "0100000").take(7).padEnd(7, '0')
    val open = entries(parts.getOrNull(4).orEmpty())
    val stopped = entries(parts.getOrNull(5).orEmpty())
    val ring = entries(parts.getOrNull(6).orEmpty(), 9)

    private fun entries(
        value: String,
        count: Int = 18,
    ) = value.split('\u001f').takeIf { it.size == count }.orEmpty()

    fun encode(
        flags: String = this.flags,
        quick: List<String> = this.quick,
        marks: List<String> = this.marks,
        extra: String = this.extra,
        open: List<String> = this.open,
        stopped: List<String> = this.stopped,
        ring: List<String> = this.ring,
    ) = listOf(
        flags.take(5) + quick.joinToString("\u001f"),
        flags.drop(5),
        marks.joinToString("\u001f"),
        extra,
        open.joinToString("\u001f"),
        stopped.joinToString("\u001f"),
        ring.joinToString("\u001f"),
    ).joinToString("\u001e")

    fun bank(i: Int) = listOf(quick, marks, open, stopped, ring)[i]

    fun save(
        i: Int,
        values: List<String>,
    ) = when (i) {
        0 -> encode(quick = values)
        1 -> encode(marks = values)
        2 -> encode(open = values)
        3 -> encode(stopped = values)
        else -> encode(ring = values)
    }
}

internal val gridColors = listOf(0xff107669.toInt(), 0xff295fac.toInt(), 0xff7551a4.toInt(), 0xffad4464.toInt(), 0xff995420.toInt())

private val dx = listOf(0, 1, 1, 0, -1, -1, -1, 0, 1)
private val dy = listOf(0, 0, 1, 1, 1, 0, -1, -1, -1)

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun GoodTaigiGrid(
    ime: ImeKeyEventDispatcher,
    config: String,
    appearance: KeyboardAppearance,
    dimensions: KeyDimensions,
    left: Boolean,
) {
    val service = ime.taigikeyboard
    val composer = service.textInputManager.getComposingManager() ?: return
    val raw by composer.rawInput.collectAsState()
    val mode = appearance.inputMode
    val session = remember(ime, config, mode, left, composer) { GridSession(ime) }
    DisposableEffect(session) { onDispose { session.dispose() } }
    val hanji = service.smartbarManager.getCachedIsHanjiFirst()
    val settings = remember(config) { GridSettings(config) }
    val defaults = remember { RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())?.defaultsList.orEmpty() }
    val request = remember(config, raw, mode, left, hanji) {
        GoodTaigiStroke
            .newBuilder()
            .setKey(-1)
            .setRaw(raw)
            .setMode(mode)
            .setDialect(config.getOrNull(2) == '1')
            .setKeepEn(config.getOrNull(3) == '0')
            .setLetters(config.getOrNull(4) == '1')
            .setLeft(left)
            .setHanji(hanji)
            .setHideTriples(settings.flags[5] == '0')
            .setTriangle(settings.flags[6] == '1')
            .setDirectNg(settings.flags[7] == '1')
            .setDigits(settings.extra[0] == '1')
            .setPojDot(settings.extra[3] == '1' && mode == "poj")
            .setToneRing(settings.extra[2] == '1')
            .addAllRing(settings.ring)
            .addAllTones(settings.open.ifEmpty { defaults.drop(36).take(18) })
            .addAllTones(settings.stopped.ifEmpty { defaults.drop(54).take(18) })
            .addAllShortcuts(settings.quick)
            .addAllMarks(settings.marks)
            .build()
    }
    val labels = remember(request) { RustEngineBridge.goodTaigi(request)?.labelsList.orEmpty() }
    val paint = remember(appearance.typeface) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textAlign = Paint.Align.CENTER
            typeface = appearance.typeface
        }
    }
    val palette = ThemePalette.from(androidx.compose.ui.platform.LocalContext.current)
    val pitch = dimensions.desiredKeyHeight + 2 * dimensions.keyMarginV
    val height = with(LocalDensity.current) { (pitch * 4).toDp() }

    fun key(i: Int) = if (left && i % 5 in listOf(0, 4)) i / 5 * 5 + 4 - i % 5 else i
    Canvas(
        Modifier.fillMaxWidth().height(height).pointerInteropFilter {
            session.touch(it, dimensions.containerWidth / 5f, pitch.toFloat(), request, ::key)
        },
    ) {
        if (labels.size != 180) return@Canvas
        val canvas = drawContext.canvas.nativeCanvas
        val w = size.width / 5
        val h = size.height / 4
        for (i in 0..19) {
            val x = w * (i % 5 + 0.5f)
            val y = h * (i / 5 + 0.5f)
            paint.color = appearance.colorSettings.normalKeyFillColor ?: palette.keyBg
            canvas.drawRoundRect(x - w / 2 + 2 * density, y - h / 2 + 2 * density, x + w / 2 - 2 * density, y + h / 2 - 2 * density, 7 * density, 7 * density, paint)
            if ((key(i) == 0 && request.letters) || (key(i) == 5 && request.digits)) {
                paint.color = 0x18235ba6
                canvas.drawRoundRect(x - w / 2 + 2 * density, y - h / 2 + 2 * density, x + w / 2 - 2 * density, y + h / 2 - 2 * density, 7 * density, 7 * density, paint)
            }
            for (j in 0..if (config.getOrNull(1) == '1') 8 else 0) {
                val label = labels[key(i) * 9 + j]
                if (label.isEmpty()) continue
                paint.color = appearance.colorSettings.keyTextColor ?: palette.keyFg
                paint.alpha = if (j == 0) 255 else 155
                paint.textSize = h * if (j != 0) 0.18f else if (label == "斷") 0.26f else 0.33f
                paint.textSize *= minOf(1f, w * (if (j == 0) 0.50f else 0.29f) / paint.measureText(label))
                canvas.drawText(label, x + w * dx[j] * 0.31f, y + h * dy[j] * 0.31f - (paint.ascent() + paint.descent()) / 2, paint)
            }
        }
        if (session.choosing) {
            val column = size.width / 4
            paint.alpha = 255
            paint.color = appearance.colorSettings.normalKeyFillColor ?: palette.keyBg
            canvas.drawRect(0f, 0f, size.width, size.height, paint)
            session.options.forEachIndexed { i, text ->
                val x = (i % 4 + .5f) * column
                val y = (i / 4 + .5f) * h
                paint.color = appearance.colorSettings.keyTextColor ?: palette.keyFg
                paint.textSize = minOf(h * .34f, column * .86f / text.length.coerceAtLeast(1))
                canvas.drawText(text, x, y - (paint.ascent() + paint.descent()) / 2, paint)
                if (i == session.focused % 16) {
                    paint.color = android.graphics.Color.rgb(16, 173, 159)
                    canvas.drawCircle(x, y + h * .32f, h * .07f, paint)
                }
            }
        } else if (session.tracking) {
            val y = (session.y - h).coerceIn(h / 2, size.height - h / 2)
            paint.color = palette.keyBg
            canvas.drawRoundRect(w * .16f, y - h * .32f, size.width - w * .16f, y + h * .32f, 12 * density, 12 * density, paint)
            for (j in 1..29) {
                val half = if (j % 5 == 0)h * .19f else h * .10f
                val x = w * .2f + (size.width - w * .4f) * j / 30
                paint.color = palette.keyFg
                canvas.drawRect(x - density * .5f, y - half, x + density * .5f, y + half, paint)
            }
            paint.color = 0xff3374d5.toInt()
            val px = session.x.coerceIn(w * .2f, size.width - w * .2f)
            canvas.drawRect(px - 2 * density, y - h * .26f, px + 2 * density, y + h * .26f, paint)
        } else if (session.preview.isNotEmpty()) {
            val ring = settings.extra[1] == '1' && session.labels.size == 9 && session.labels.drop(1).any(String::isNotBlank)
            val radius = if (ring) minOf(1.3f * h, w * 1.18f) else h * .48f
            val x = session.x.coerceIn(radius, size.width - radius)
            val y = (session.y - radius - h * .24f).coerceIn(radius, size.height - radius)
            val style = settings.extra[4]
            val accent = if (style == '0') 0xff275f99.toInt() else gridColors.getOrElse(settings.extra[if (style == '1')5 else 6].digitToIntOrNull() ?: 0) { gridColors.first() }
            if (ring) {
                paint.color = if (style == '0')0xf1edf4ff.toInt() else 0xf6ffffff.toInt()
                canvas.drawCircle(x, y, radius, paint)
                for (j in 1..8) {
                    val text = session.labels[j].trim()
                    val distance = if (j % 2 == 0) .52f else .74f
                    val cx = x + radius * dx[j] * distance
                    val cy = y + radius * dy[j] * distance
                    val selected = j == session.picked
                    if (style == '2' || selected) {
                        paint.color = if (selected) accent else (accent and 0xffffff) or 0x22000000
                        canvas.drawCircle(cx, cy, radius * .23f, paint)
                    }
                    if (text.isEmpty())continue
                    paint.color = if (selected) android.graphics.Color.WHITE else 0xff142942.toInt()
                    paint.textSize = radius * .2f
                    paint.textSize *= minOf(1f, radius * .46f / paint.measureText(text))
                    canvas.drawText(text, cx, cy - (paint.ascent() + paint.descent()) / 2, paint)
                }
            }
            paint.color = accent
            val core = if (ring) radius * .42f else radius
            canvas.drawRoundRect(x - core, y - core, x + core, y + core, core, core, paint)
            paint.color = android.graphics.Color.WHITE
            paint.textSize = h * .34f
            paint.textSize *= minOf(1f, core * 1.75f / paint.measureText(session.preview))
            canvas.drawText(session.preview, x, y - (paint.ascent() + paint.descent()) / 2, paint)
        }
    }
}

private class GridSession(
    val ime: ImeKeyEventDispatcher,
) {
    private val service = ime.taigikeyboard
    private val manager get() = service.textInputManager
    private val raw get() = manager.getComposingManager()?.getRawInput().orEmpty()
    private val history = mutableListOf<Pair<String, String>>()
    private var stroke: GoodTaigiStroke.Builder? = null
    private val handler = Handler(Looper.getMainLooper())
    private var pendingKey = -1
    private var pending: Runnable? = null

    var tracking by mutableStateOf(false)
    private var hold: Runnable? = null
    private var pageTurn: Runnable? = null
    private var edge = 0
    private var caretMoved = false
    var choosing by mutableStateOf(false)
    var focused by mutableStateOf(0)
    val options get() = service.smartbarManager.gridSuggestions().drop(focused / 16 * 16).take(16).map { it.displayText }

    private fun aim(w: Float, h: Float) {
        val words = service.smartbarManager.gridSuggestions()
        if (words.isEmpty()) return
        if (!choosing) focused = choice.coerceIn(words.indices)
        choosing = true
        if (kotlin.math.abs(x - startX) + kotlin.math.abs(y - startY) < h * .15f) return
        val col = (x / (w * 1.25f)).toInt().coerceIn(0, 3)
        val row = (y / h).toInt().coerceIn(0, 3)
        val page = focused / 16 * 16
        focused = (page + row * 4 + col).coerceIn(words.indices)
        val direction = when {
            y < h * .16f -> -1
            y > h * 3.84f -> 1
            else -> 0
        }
        if (edge == direction) return
        pageTurn?.let { handler.removeCallbacks(it) }
        edge = direction
        if (edge != 0) {
            pageTurn = Runnable {
                val next = page + 16 * direction
                if (choosing && next in words.indices) focused = (next + col).coerceIn(words.indices)
            }.also { handler.postDelayed(it, 380L) }
        }
    }

    fun dispose() {
        cancelMark()
        resetContact()
    }

    private fun resetContact() {
        hold?.let { handler.removeCallbacks(it) }
        hold = null
        choosing = false
        pageTurn?.let { handler.removeCallbacks(it) }
        pageTurn = null
        edge = 0
        stroke = null
        preview = ""
        tracking = false
    }

    private fun cancelMark() {
        pending?.let { handler.removeCallbacks(it) }
        pending = null
    }

    private var endpoint = ""
    private var repeatRaw = ""
    private var landing = -1
    private var last = 0L
    private var startX = 0f
    private var startY = 0f
    private var moved = 0
    private var previousChoices = emptyList<String>()
    private var choice = 0
    var labels by mutableStateOf<List<String>>(emptyList())
    var picked by mutableStateOf(0)
    var preview by mutableStateOf("")
    var x by mutableStateOf(0f)
    var y by mutableStateOf(0f)

    fun touch(
        event: MotionEvent,
        w: Float,
        h: Float,
        request: GoodTaigiStroke,
        key: (Int) -> Int,
    ): Boolean {
        x = event.x
        y = event.y
        val i = key((y / h).toInt().coerceIn(0, 3) * 5 + (x / w).toInt().coerceIn(0, 4))
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val secondMark = pending != null && i == pendingKey
                if (!secondMark) pending?.run()
                cancelMark()
                moved = 0
                startX = x
                startY = y
                stroke = request.toBuilder().setKey(i).setRaw(raw)
                if (secondMark) {
                    stroke?.setPrevious(if (i == 5)"@double" else "@mark")
                } else if (i == landing && event.eventTime - last < 380 && (history.lastOrNull()?.second == raw || endpoint == "@again" && repeatRaw == raw)) {
                    stroke?.setPrevious(endpoint)
                }
                ime.keyPressVibrate()
                ime.keyPressSound(
                    KeyData(
                        when (i) {
                            4 -> KeyCode.DELETE
                            14 -> KeyCode.SPACE
                            19 -> KeyCode.ENTER
                            else -> 0
                        },
                    ),
                )
            }
            MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_DOWN -> {
                resetContact()
                return true
            }
        }
        val s = stroke ?: return true
        s.addPath(((x - startX) * 100 / w).toInt()).addPath(((y - startY) * 100 / h).toInt()).addPath((event.eventTime - event.downTime).toInt())
        val input = if (s.previous == "@quick") s.clone().setRaw(history.lastOrNull()?.first.orEmpty()) else s
        val result = RustEngineBridge.goodTaigi(input.build())
        if (result == null) {
            resetContact()
            return true
        }
        val onset = (s.key in 1..3 || s.key == 6) && s.previous.isEmpty()
        if (event.actionMasked == MotionEvent.ACTION_DOWN || onset && event.actionMasked == MotionEvent.ACTION_MOVE) {
            hold?.let { handler.removeCallbacks(it) }
            val delay = if (onset) 125L else if (s.key == 14) 300L else 350L
            hold = Runnable {
                if (stroke === s) {
                    val len = s.pathCount
                    val px = s.getPath(len - 3)
                    val py = s.getPath(len - 2)
                    if (!onset && maxOf(kotlin.math.abs(px), kotlin.math.abs(py)) >= 18) return@Runnable
                    val sample = s.clone().addPath(px).addPath(py).addPath(s.getPath(len - 1) + delay.toInt())
                    RustEngineBridge.goodTaigi(sample.build())?.let { held ->
                        labels = held.labelsList
                        picked = held.picked
                        preview = if (s.key == 14) "" else held.preview
                        tracking = held.action == "cursor"
                        if (held.action == "choose" && raw == s.raw) aim(w, h)
                    }
                }
            }.also { handler.postDelayed(it, delay) }
        }
        if (result.action == "choose" || choosing) {
            if (s.raw == raw) aim(w, h)
            if (event.actionMasked == MotionEvent.ACTION_UP) {
                val bar = service.smartbarManager
                val words = bar.gridSuggestions()
                val commit = choosing && focused in words.indices && raw == s.raw
                resetContact()
                if (commit) {
                    history.clear()
                    endpoint = ""
                    choice = 0
                    bar.onTaigiCandidateClicked(words[focused], focused)
                }
            }
            return true
        }
        tracking = result.action == "cursor"
        labels = result.labelsList
        picked = result.picked
        preview = if (s.key == 14) "" else result.preview
        if (result.action == "cursor") {
            val steps = ((x - startX) / ime.cursorSwipeUnitPx).toInt()
            val delta = steps - moved
            if (delta != 0) {
                history.clear()
                caretMoved = true
                endpoint = ""
                val ic = service.currentInputConnection
                if (manager.getComposingManager()?.isComposing() == true && ic != null) {
                    repeat(kotlin.math.abs(delta)) { manager.getComposingManager()?.moveCaret(ic, delta > 0) }
                } else if (ime.tryBeginCursorSwipe()) {
                    ime.moveCursor(delta)
                }
                moved = steps
            }
        }
        if (event.actionMasked == MotionEvent.ACTION_UP) {
            resetContact()
            landing = i
            last = event.eventTime
            if (s.raw != raw) return true
            // Delay only a center tap whose next tap can replace it.
            val pendingDigit = s.key == 5 && s.digits && result.endpoint == "@double"
            val pendingMark = s.key == 18 && s.previous != "@mark" && s.marksList.drop(9).any { it.isNotEmpty() }
            if ((pendingMark || pendingDigit) &&
                event.eventTime - event.downTime < 300 &&
                kotlin.math.abs(x - startX) < w * 0.18f &&
                kotlin.math.abs(y - startY) < h * 0.18f
            ) {
                val connection = service.currentInputConnection
                pendingKey = s.key
                pending = Runnable {
                    cancelMark()
                    if (connection === service.currentInputConnection && s.raw == raw) apply(result)
                }.also { handler.postDelayed(it, 300) }
            } else {
                apply(result)
            }
        }
        return true
    }

    // Edit only the pending tail. Restarting composition would discard prior picks.
    private fun editBoundary(suffix: String, remove: Boolean) {
        val ic = service.currentInputConnection ?: return
        val composer = manager.getComposingManager() ?: return
        if (caretMoved) repeat(raw.codePointCount(0, raw.length)) { composer.moveCaret(ic, true) }
        caretMoved = false
        val steps = suffix.codePointCount(0, suffix.length)
        repeat(steps) { composer.moveCaret(ic, false) }
        if (remove) composer.deleteBackward(ic) else composer.appendHyphen(ic)
        repeat(steps) { composer.moveCaret(ic, true) }
        manager.requestTaigiCandidateRefresh()
    }

    private fun undo() {
        val (before, after) = history.removeLastOrNull() ?: return
        if (after != raw) return
        if (!after.startsWith(before)) {
            val index = before.commonPrefixWith(after).length
            if (after.getOrNull(index) == '-' && after.removeRange(index, index + 1) == before) {
                editBoundary(after.substring(index + 1), true)
            }
            return
        }
        val ic = service.currentInputConnection ?: return
        while (raw.length > before.length && raw.startsWith(before)) {
            val old = raw
            manager.getComposingManager()?.deleteBackward(ic)
            if (old == raw) break
        }
        manager.requestTaigiCandidateRefresh()
    }

    private fun apply(result: GoodTaigiResult) {
        endpoint = ""
        if (history.lastOrNull()?.let { it.second != raw } == true) {
            history.clear()
            choice = 0
        }
        if (result.replace) undo()
        if (result.action != "split" && result.action != "delete" &&
            history.lastOrNull()?.let { !it.second.startsWith(it.first) } == true
        ) history.clear()
        val before = raw

        fun press(code: Int) = ime.dispatchKeyPress(KeyData(code))
        val bar = service.smartbarManager
        val words = bar.gridSuggestions()
        val labels = words.map { it.displayText }
        if (previousChoices != labels) {
            previousChoices = labels
            choice = 0
        }
        if (before.isEmpty()) caretMoved = false
        when (result.action) {
            "abc" -> {
                service.currentInputConnection?.let { manager.getComposingManager()?.commitComposition(it) }
                service.prefs.inputMode = "english"
            }
            "numbers" -> press(KeyCode.VIEW_SYMBOLS)
            "shift" -> press(KeyCode.SHIFT)
            "emoji" -> press(KeyCode.SWITCH_TO_MEDIA_CONTEXT)
            "split" -> {
                val suffix = result.tokensList.firstOrNull()
                if (!suffix.isNullOrEmpty() && before.endsWith(suffix)) {
                    editBoundary(suffix, false)
                    if (raw != before) history.add(before to raw)
                }
                endpoint = result.endpoint
                repeatRaw = if (endpoint == "@again") raw else ""
                choice = 0
            }
            "delete" -> {
                choice = 0
                if (history.isEmpty()) press(KeyCode.DELETE) else undo()
            }
            "space" -> press(KeyCode.SPACE)
            "translate" -> bar.toggleTranslateSwapped()
            "direct" -> service.currentInputConnection?.let { manager.getComposingManager()?.commitComposition(it) }
            "cursor" -> Unit
            "next" -> if (words.isNotEmpty()) {
                history.clear()
                choice = (choice + 1) % words.size
                bar.highlightGridChoice(choice)
            } else {
                press(KeyCode.SPACE)
            }
            "enter" -> {
                if (raw.isNotEmpty() && choice in words.indices) bar.onTaigiCandidateClicked(words[choice], choice) else press(KeyCode.ENTER)
                choice = 0
            }
            "punctuation" -> ime.dispatchKeyPress(KeyData.ofEntry(result.preview))
            else -> {
                result.tokensList.forEach { token ->
                    token.forEach { ime.dispatchKeyPress(KeyData.ofEntry(it.toString())) }
                }
                if (result.literal.isNotEmpty()) {
                    service.currentInputConnection?.let {
                        manager.getComposingManager()?.commitComposition(it)
                        it.commitText(result.literal, 1)
                    }
                    history.clear()
                    choice = 0
                } else if (!caretMoved && raw != before && raw.startsWith(before)) {
                    if (history.size >= 64) history.removeAt(0)
                    history.add(before to raw)
                    endpoint = result.endpoint
                    choice = 0
                }
            }
        }
    }
}
