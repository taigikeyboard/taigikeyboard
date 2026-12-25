package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EditText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.viewinterop.AndroidView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.siansiansu.taigikeyboard.ime.popup.KeyAnchor
import com.siansiansu.taigikeyboard.ime.popup.NoOpPopupHost
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * End-to-end instrumented tests for Android space-bar flick and hold-to-move-cursor coexistence
 * against a real [EditText], real [InputConnection], real [KeyTouchCoordinator] + main-thread
 * [android.os.Handler], real [PrefHelper] DataStore, and real [ComposingManager] (Rust JNI `.so`).
 */
@RunWith(AndroidJUnit4::class)
class SpaceFlickE2eTest {
    @get:Rule
    val rule = createComposeRule()

    private lateinit var prefs: PrefHelper
    private lateinit var editText: EditText
    private lateinit var ic: InputConnection
    private lateinit var composingManager: ComposingManager
    private lateinit var coordinator: KeyTouchCoordinator

    private var density: Float = 1f
    private var minTravelPx: Float = 40f
    private var cursorUnitPx: Int = 8
    private var spaceCenterX: Float = 400f
    private var spaceCenterY: Float = 120f

    private var isOverlayOpen: Boolean = false
    private var imePickerCount: Int = 0
    private var cursorStepsTotal: Int = 0
    private var vibrateCount: Int = 0
    private var clearedCandidatesCount: Int = 0
    private var spaceDispatchCount: Int = 0

    @Before
    fun setUp() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        density = context.resources.displayMetrics.density
        minTravelPx = (SpaceFlick.MINIMUM_TRAVEL_DP * density).coerceAtLeast(1f)
        cursorUnitPx = (CURSOR_SWIPE_UNIT_DP * density).roundToInt().coerceAtLeast(1)

        prefs = PrefHelper(context)
        prefs.warmUp()
        resetPrefsAndWait()

        isOverlayOpen = false
        imePickerCount = 0
        cursorStepsTotal = 0
        vibrateCount = 0
        clearedCandidatesCount = 0
        spaceDispatchCount = 0

        composingManager = ComposingManager(settingsProvider = prefs)
        composingManager.bumpGeneration()

        rule.setContent {
            AndroidView(
                factory = { ctx ->
                    EditText(ctx).apply {
                        isFocusable = true
                        isFocusableInTouchMode = true
                        editText = this
                    }
                },
            )
        }

        rule.runOnIdle {
            editText.requestFocus()
            ic = checkNotNull(editText.onCreateInputConnection(EditorInfo()))
            val spaceWidth = (SPACE_WIDTH_DP * density).roundToInt()
            val spaceHeight = (SPACE_HEIGHT_DP * density).roundToInt()
            val spaceLeft = (SPACE_LEFT_DP * density).roundToInt()
            val spaceTop = (SPACE_TOP_DP * density).roundToInt()
            spaceCenterX = spaceLeft + spaceWidth / 2f
            spaceCenterY = spaceTop + spaceHeight / 2f

            val spaceBounds =
                KeyBounds(
                    keyId = 32L,
                    data = KeyData(code = KeyCode.SPACE, label = " ", type = KeyType.CHARACTER),
                    visible = Bounds(spaceLeft, spaceTop, spaceLeft + spaceWidth, spaceTop + spaceHeight),
                    hit = Bounds(spaceLeft, spaceTop, spaceLeft + spaceWidth, spaceTop + spaceHeight),
                    rowIndex = 3,
                    isFirstInRow = false,
                    isLastInRow = false,
                )

            coordinator = KeyTouchCoordinator(NoOpPopupHost, TestDispatcher())
            coordinator.updateBounds(
                newBounds = listOf(spaceBounds),
                keyboardWidth = spaceLeft * 2 + spaceWidth,
                desiredKeyWidth = spaceWidth,
                desiredKeyHeight = spaceHeight,
            )
        }
    }

    @After
    fun tearDown() {
        rule.runOnIdle {
            if (::coordinator.isInitialized) coordinator.reset()
            if (::composingManager.isInitialized && ::ic.isInitialized) {
                composingManager.reset(ic)
                composingManager.bumpGeneration()
            }
        }
        if (::prefs.isInitialized) resetPrefsAndWait()
    }

    @Test
    fun flickOff_horizontalSwipeMovesCursor_andLongPressOpensImePicker() {
        assertFalse("flick defaults to off", prefs.isSpaceFlickEnabled)
        setEditorText("abcdef", cursor = 6)

        // Immediate horizontal swipe moves the cursor when flick is off.
        val downTime = SystemClock.uptimeMillis()
        sendMotion(downTime, downTime, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        sendMotion(downTime, downTime + 40L, MotionEvent.ACTION_MOVE, spaceCenterX - cursorUnitPx * 4f, spaceCenterY)
        sendMotion(downTime, downTime + 80L, MotionEvent.ACTION_UP, spaceCenterX - cursorUnitPx * 4f, spaceCenterY)
        rule.runOnIdle {
            assertTrue("cursor should move left, got ${editText.selectionStart}", editText.selectionStart < 6)
            assertEquals("abcdef", editText.text.toString())
            assertEquals("tl", prefs.inputMode)
        }

        // Stationary 300 ms hold opens the IME picker when flick is off.
        val holdDown = SystemClock.uptimeMillis()
        sendMotion(holdDown, holdDown, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        Thread.sleep(HOLD_WAIT_MS)
        rule.waitForIdle()
        sendMotion(holdDown, holdDown + HOLD_WAIT_MS, MotionEvent.ACTION_UP, spaceCenterX, spaceCenterY)
        rule.runOnIdle {
            assertEquals(1, imePickerCount)
            assertEquals("abcdef", editText.text.toString())
        }
    }

    @Test
    fun flickOn_tapTypesSpace_withoutSwitchingOrMovingCursor() {
        prefs.isSpaceFlickEnabled = true
        setEditorText("hi", cursor = 2)

        val downTime = SystemClock.uptimeMillis()
        sendMotion(downTime, downTime, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        sendMotion(downTime, downTime + 60L, MotionEvent.ACTION_UP, spaceCenterX + 4f, spaceCenterY)

        rule.runOnIdle {
            assertEquals("hi ", editText.text.toString())
            assertEquals(1, spaceDispatchCount)
            assertEquals(0, cursorStepsTotal)
            assertEquals("tl", prefs.inputMode)
            assertEquals(0, imePickerCount)
        }
    }

    @Test
    fun flickOn_quickFlickSwitchesBetweenEnglishAndLastTaigiMode() {
        prefs.isSpaceFlickEnabled = true
        setEditorText("hi", cursor = 2)
        val travel = minTravelPx + 12f * density

        for (mode in listOf("tl", "poj", "tps")) {
            prefs.inputMode = mode
            performQuickFlick(dx = travel)
            assertEquals("mode $mode -> english", "english", prefs.inputMode)
            performQuickFlick(dx = -travel)
            assertEquals("english -> $mode", mode, prefs.inputMode)
        }

        rule.runOnIdle {
            assertEquals("hi", editText.text.toString())
            assertEquals(0, spaceDispatchCount)
            assertEquals(0, cursorStepsTotal)
            assertEquals(0, imePickerCount)
        }
    }

    @Test
    fun flickOn_quickFlickWhileComposing_commitsPreeditWithoutSpaceAndSwitches() {
        prefs.isSpaceFlickEnabled = true
        prefs.inputMode = "tl"
        setEditorText("", cursor = 0)

        var expectedPreedit = ""
        rule.runOnIdle {
            composingManager.startComposing("t", ic)
            composingManager.appendCharacter("a", ic)
            composingManager.appendCharacter("i", ic)
            assertTrue("expected active composition", composingManager.isComposing())
            expectedPreedit = composingManager.displayText.value
            assertTrue("expected non-empty preedit", expectedPreedit.isNotEmpty())
        }

        performQuickFlick(dx = minTravelPx + 12f * density)

        rule.runOnIdle {
            assertFalse("composition should be committed", composingManager.isComposing())
            assertEquals("english", prefs.inputMode)
            assertEquals(expectedPreedit, editText.text.toString())
            assertFalse("no trailing space on flick commit", editText.text.toString().endsWith(" "))
            assertTrue("candidates should clear on composing flick", clearedCandidatesCount >= 1)
            assertEquals(0, spaceDispatchCount)
            // Mode-switch reset after commit must leave the committed text untouched.
            composingManager.reset(ic)
            assertEquals(expectedPreedit, editText.text.toString())
        }
    }

    @Test
    fun flickOn_holdingSpaceBarMovesCursor_withoutInterferingWithFlick() {
        prefs.isSpaceFlickEnabled = true
        prefs.inputMode = "tl"
        setEditorText("abcdef", cursor = 6)

        // 1. Stationary hold >= 300 ms then drag left moves cursor with no space, switch, or picker.
        val holdDown = SystemClock.uptimeMillis()
        sendMotion(holdDown, holdDown, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        Thread.sleep(HOLD_WAIT_MS)
        rule.waitForIdle()
        sendMotion(holdDown, holdDown + HOLD_WAIT_MS + 20L, MotionEvent.ACTION_MOVE, spaceCenterX - cursorUnitPx * 3f, spaceCenterY)
        sendMotion(holdDown, holdDown + HOLD_WAIT_MS + 50L, MotionEvent.ACTION_UP, spaceCenterX - cursorUnitPx * 3f, spaceCenterY)

        var posAfterStationaryHold = 0
        rule.runOnIdle {
            posAfterStationaryHold = editText.selectionStart
            assertTrue("stationary hold drag should move cursor left from 6, got $posAfterStationaryHold", posAfterStationaryHold < 6)
            assertEquals("abcdef", editText.text.toString())
            assertEquals("tl", prefs.inputMode)
            assertEquals(0, imePickerCount)
            assertEquals(0, spaceDispatchCount)
        }

        // 2. Slide >= 40 dp quickly, keep holding past 300 ms, then drag right moves cursor right with no switch or space.
        val slideX = spaceCenterX + minTravelPx + 10f * density
        val slideDown = SystemClock.uptimeMillis()
        sendMotion(slideDown, slideDown, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        sendMotion(slideDown, slideDown + 80L, MotionEvent.ACTION_MOVE, slideX, spaceCenterY)
        Thread.sleep(HOLD_WAIT_MS)
        rule.waitForIdle()
        sendMotion(slideDown, slideDown + HOLD_WAIT_MS + 100L, MotionEvent.ACTION_MOVE, slideX + cursorUnitPx * 3f, spaceCenterY)
        sendMotion(slideDown, slideDown + HOLD_WAIT_MS + 130L, MotionEvent.ACTION_UP, slideX + cursorUnitPx * 3f, spaceCenterY)

        rule.runOnIdle {
            assertTrue(
                "slide-and-hold drag should move cursor right from $posAfterStationaryHold, got ${editText.selectionStart}",
                editText.selectionStart > posAfterStationaryHold,
            )
            assertEquals("abcdef", editText.text.toString())
            assertEquals("tl", prefs.inputMode)
            assertEquals(0, imePickerCount)
            assertEquals(0, spaceDispatchCount)
        }

        // 3. A quick flick immediately afterward still switches cleanly to English.
        performQuickFlick(dx = -(minTravelPx + 12f * density))
        rule.runOnIdle {
            assertEquals("english", prefs.inputMode)
            assertEquals("abcdef", editText.text.toString())
            assertEquals(0, spaceDispatchCount)
        }
    }

    @Test
    fun flickOn_overlayOpenBlocksFlick() {
        prefs.isSpaceFlickEnabled = true
        prefs.inputMode = "tl"
        isOverlayOpen = true
        setEditorText("hi", cursor = 2)

        performQuickFlick(dx = minTravelPx + 12f * density)

        rule.runOnIdle {
            assertEquals("tl", prefs.inputMode)
            assertEquals(0, cursorStepsTotal)
        }
    }

    private fun performQuickFlick(dx: Float) {
        val downTime = SystemClock.uptimeMillis()
        sendMotion(downTime, downTime, MotionEvent.ACTION_DOWN, spaceCenterX, spaceCenterY)
        sendMotion(downTime, downTime + 40L, MotionEvent.ACTION_MOVE, spaceCenterX + dx, spaceCenterY)
        sendMotion(downTime, downTime + 80L, MotionEvent.ACTION_UP, spaceCenterX + dx, spaceCenterY)
        rule.waitForIdle()
    }

    private fun sendMotion(
        downTime: Long,
        eventTime: Long,
        action: Int,
        x: Float,
        y: Float,
    ) {
        rule.runOnIdle {
            val event = MotionEvent.obtain(downTime, eventTime, action, x, y, 0)
            try {
                coordinator.onMotionEvent(event)
            } finally {
                event.recycle()
            }
        }
    }

    private fun setEditorText(
        text: String,
        cursor: Int,
    ) {
        rule.runOnIdle {
            editText.setText(text)
            editText.setSelection(cursor)
        }
    }

    private fun resetPrefsAndWait() {
        runBlocking { prefs.resetToDefaults() }
        val deadline = SystemClock.uptimeMillis() + 3_000L
        while (SystemClock.uptimeMillis() < deadline && (prefs.isSpaceFlickEnabled || prefs.inputMode != "tl")) {
            Thread.sleep(20L)
        }
    }

    private inner class TestDispatcher : KeyEventDispatcher {
        override fun dispatchKeyPress(data: KeyData) {
            if (data.code == KeyCode.SPACE) {
                spaceDispatchCount++
                ic.commitText(" ", 1)
            }
        }

        override fun showInputMethodPicker() {
            imePickerCount++
        }

        override fun keyPressVibrate() {
            vibrateCount++
        }

        override fun keyPressSound(data: KeyData) = Unit

        override val longPressDelayMs: Long = LONG_PRESS_DELAY_MS

        override val cursorSwipeUnitPx: Int
            get() = cursorUnitPx

        override fun tryBeginCursorSwipe(): Boolean = !composingManager.isComposing()

        override fun moveCursor(steps: Int) {
            cursorStepsTotal += steps
            val keyCode = if (steps < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT
            repeat(abs(steps)) {
                editText.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
                editText.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
            }
            vibrateCount++
        }

        override val isSpaceFlickEnabled: Boolean
            get() = prefs.isSpaceFlickEnabled

        override val isSpaceFlickAllowed: Boolean
            get() = !isOverlayOpen

        override val spaceFlickMinTravelPx: Float
            get() = minTravelPx

        override fun onSpaceFlick() {
            performSpaceFlickSwitch(
                isOverlayOpen = isOverlayOpen,
                isComposing = composingManager.isComposing(),
                commitCompositionWithoutSpace = {
                    composingManager.commitComposition(ic)
                    composingManager.disarmAutoSpace()
                },
                clearCandidates = { clearedCandidatesCount++ },
                currentInputMode = prefs.inputMode,
                lastTaigiInputMode = prefs.lastTaigiInputMode,
                setInputMode = { prefs.inputMode = it },
            )
        }

        override fun resolveAnchor(
            bounds: KeyBounds,
            keyboardWidth: Int,
            desiredKeyWidth: Int,
            desiredKeyHeight: Int,
        ): KeyAnchor =
            KeyAnchor(
                data = bounds.data,
                measuredWidth = bounds.visible.width,
                measuredHeight = bounds.visible.height,
                xInKeyboard = bounds.visible.left,
                keyboardWidth = keyboardWidth,
                xInWindow = bounds.visible.left,
                yInWindow = bounds.visible.top,
                computedLabel = bounds.data.label,
                popupCells = lazyOf(emptyList()),
                isLandscape = false,
                desiredKeyWidth = desiredKeyWidth,
                desiredKeyHeight = desiredKeyHeight,
            )
    }

    private companion object {
        const val LONG_PRESS_DELAY_MS = 300L
        const val HOLD_WAIT_MS = 360L
        const val CURSOR_SWIPE_UNIT_DP = 8f
        const val SPACE_LEFT_DP = 60f
        const val SPACE_TOP_DP = 10f
        const val SPACE_WIDTH_DP = 240f
        const val SPACE_HEIGHT_DP = 48f
    }
}
