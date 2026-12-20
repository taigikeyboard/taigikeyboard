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
internal class GridSettings(config: String) {
    private val parts = config.split('\u001e')
    val flags = parts.first().take(5).padEnd(5, '0') + (parts.getOrNull(1) ?: "100").take(3).padEnd(3, '0')
    val quick = entries(parts.first().drop(5))
    val marks = entries(parts.getOrNull(2).orEmpty())

    private fun entries(value: String) = value.split('\u001f').takeIf { it.size == 18 }.orEmpty()

    fun encode(
        flags: String = this.flags,
        quick: List<String> = this.quick,
        marks: List<String> = this.marks,
    ) = listOf(flags.take(5) + quick.joinToString("\u001f"), flags.drop(5), marks.joinToString("\u001f")).joinToString("\u001e")
}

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
    DisposableEffect(session) { onDispose { session.cancelMark() } }
    val hanji = service.smartbarManager.getCachedIsHanjiFirst()
    val request = remember(config, raw, mode, left, hanji) {
        val settings = GridSettings(config)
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
            for (j in 0..if (config.getOrNull(1) == '1') 8 else 0) {
                val label = labels[key(i) * 9 + j]
                if (label.isEmpty()) continue
                paint.color = appearance.colorSettings.keyTextColor ?: palette.keyFg
                paint.alpha = if (j == 0) 255 else 155
                paint.textSize = h * if (j == 0) 0.33f else 0.18f
                paint.textSize *= minOf(1f, w * (if (j == 0) 0.50f else 0.29f) / paint.measureText(label))
                canvas.drawText(label, x + w * dx[j] * 0.31f, y + h * dy[j] * 0.31f - (paint.ascent() + paint.descent()) / 2, paint)
            }
        }
        if (session.preview.isNotEmpty()) {
            val x = session.x.coerceIn(w / 2, size.width - w / 2)
            val y = session.y - h
            paint.color = 0xff275f99.toInt()
            canvas.drawRoundRect(x - w / 2, y - h / 2, x + w / 2, y + h / 2, 12 * density, 12 * density, paint)
            paint.color = android.graphics.Color.WHITE
            paint.textSize = h * 0.36f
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
    private var pending: Runnable? = null

    fun cancelMark() {
        pending?.let { handler.removeCallbacks(it) }
        pending = null
    }

    private var endpoint = ""
    private var landing = -1
    private var last = 0L
    private var startX = 0f
    private var startY = 0f
    private var moved = 0
    private var choice = 0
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
                val secondMark = pending != null && i == 18
                if (!secondMark) pending?.run()
                cancelMark()
                moved = 0
                startX = x
                startY = y
                stroke = request.toBuilder().setKey(i).setRaw(raw)
                if (secondMark) {
                    stroke?.setPrevious("@mark")
                } else if (i == landing && event.eventTime - last < 380 && history.lastOrNull()?.second == raw) {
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
                stroke = null
                preview = ""
                return true
            }
        }
        val s = stroke ?: return true
        s.addPath(((x - startX) * 100 / w).toInt()).addPath(((y - startY) * 100 / h).toInt()).addPath((event.eventTime - event.downTime).toInt())
        val input = if (s.previous == "@quick") s.clone().setRaw(history.lastOrNull()?.first.orEmpty()) else s
        val result = RustEngineBridge.goodTaigi(input.build()) ?: return true
        preview = if (s.key == 14) "" else result.preview
        if (result.action == "cursor") {
            val steps = ((x - startX) / ime.cursorSwipeUnitPx).toInt()
            val delta = steps - moved
            if (delta != 0) {
                history.clear()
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
            stroke = null
            preview = ""
            landing = i
            last = event.eventTime
            if (s.raw != raw) return true
            // Only a customized second bank needs a double-tap window.
            if (s.key == 18 && s.previous != "@mark" && s.marksList.drop(9).any { it.isNotEmpty() } &&
                event.eventTime - event.downTime < 300 && kotlin.math.abs(x - startX) < w * 0.18f &&
                kotlin.math.abs(y - startY) < h * 0.18f
            ) {
                val connection = service.currentInputConnection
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

    private fun undo() {
        val (before, after) = history.removeLastOrNull() ?: return
        if (after != raw) return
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
        if (history.lastOrNull()?.second != raw) {
            history.clear()
            choice = 0
        }
        if (result.replace) undo()
        val before = raw

        fun press(code: Int) = ime.dispatchKeyPress(KeyData(code))
        val bar = service.smartbarManager
        val words = bar.gridSuggestions()
        when (result.action) {
            "abc" -> service.prefs.goodTaigi = "0" + service.prefs.goodTaigi.drop(1)
            "numbers" -> press(KeyCode.VIEW_SYMBOLS)
            "shift" -> press(KeyCode.SHIFT)
            "emoji" -> press(KeyCode.SWITCH_TO_MEDIA_CONTEXT)
            "delete" -> {
                choice = 0
                if (history.isEmpty()) press(KeyCode.DELETE) else undo()
            }
            "space" -> press(KeyCode.SPACE)
            "translate" -> bar.toggleTranslateSwapped()
            "direct" -> service.currentInputConnection?.let { manager.getComposingManager()?.commitComposition(it) }
            "cursor" -> Unit
            "previous", "next" -> if (words.isNotEmpty()) {
                choice = (choice + words.size + if (result.action == "next") 1 else -1) % words.size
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
                if (raw != before && raw.startsWith(before)) {
                    if (history.size >= 64) history.removeAt(0)
                    history.add(before to raw)
                    endpoint = result.endpoint
                    choice = 0
                }
            }
        }
    }
}
