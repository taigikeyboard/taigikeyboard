// Adapter the keyboard-body Composable uses to call back into the IME service.
// Lives next to the KeyEventDispatcher interface it satisfies.
// The compose-host provider preserves the legacy null-tolerant behaviour
// (popup anchor resolution stays a no-op until the keyboard view is mounted).

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.content.Context
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.InputMethodManager
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.popup.KeyAnchor
import com.siansiansu.taigikeyboard.ime.popup.buildPopupCells
import com.siansiansu.taigikeyboard.ime.popup.tpsPopupWithBaseGlyph
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.CapsStateManager
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.isTpsGlyphWithPopup
import kotlin.math.abs
import kotlin.math.roundToInt

private const val LONG_PRESS_DELAY_MS = 300L

// FlorisBoard's default swipe unit: 32 dp distance threshold / 4 (`AppPrefs.kt:330`, `SwipeGesture.kt:77`).
private const val CURSOR_SWIPE_UNIT_DP = 8f

internal class ImeKeyEventDispatcher(
    internal val taigikeyboard: TaigiKeyboard,
    private val prefs: PrefHelper,
    private val capsStateManager: CapsStateManager,
    private val composeHostProvider: () -> View?,
    private val keyAreaOffsetXProvider: () -> Int,
    private val isComposingProvider: () -> Boolean,
    private val onCursorSwipeStart: () -> Unit,
    private val onDispatchKeyPress: (KeyData) -> Unit,
    private val isSplitProvider: () -> Boolean = { false },
    private val isSpaceFlickAllowedProvider: () -> Boolean = { false },
    private val onSpaceFlick: () -> Unit = {},
) : KeyEventDispatcher {
    private val locationScratch = IntArray(2)

    override fun dispatchKeyPress(data: KeyData) = onDispatchKeyPress(data)

    override fun showInputMethodPicker() {
        val im = taigikeyboard.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
        im.showInputMethodPicker()
    }

    override fun keyPressVibrate() = taigikeyboard.keyPressVibrate()

    override fun keyPressSound(data: KeyData) = taigikeyboard.keyPressSound(data)

    // Fixed since the FlorisBoard long-press setting had no UI here.
    override val longPressDelayMs: Long = LONG_PRESS_DELAY_MS

    override val cursorSwipeUnitPx: Int
        get() = (CURSOR_SWIPE_UNIT_DP * taigikeyboard.resources.displayMetrics.density).roundToInt().coerceAtLeast(1)

    override fun tryBeginCursorSwipe(): Boolean {
        if (isComposingProvider()) return false
        onCursorSwipeStart()
        return true
    }

    // DPAD key events leave character boundaries (surrogate pairs, combining marks) to the editor —
    // FlorisBoard `KeyboardManager.handleArrow` does the same.
    override fun moveCursor(steps: Int) {
        val keyCode = if (steps < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT
        repeat(abs(steps)) { taigikeyboard.sendDownUpKeyEvents(keyCode) }
        // One haptic tick per MOVE batch, not per step.
        taigikeyboard.keyPressVibrate()
    }

    override val isSpaceFlickEnabled: Boolean
        get() = prefs.isSpaceFlickEnabled

    override val isSpaceFlickAllowed: Boolean
        get() = isSpaceFlickAllowedProvider()

    override val spaceFlickMinTravelPx: Float
        get() = (SpaceFlick.MINIMUM_TRAVEL_DP * taigikeyboard.resources.displayMetrics.density).coerceAtLeast(1f)

    override fun onSpaceFlick() = onSpaceFlick.invoke()

    override fun resolveAnchor(
        bounds: KeyBounds,
        keyboardWidth: Int,
        desiredKeyWidth: Int,
        desiredKeyHeight: Int,
    ): KeyAnchor {
        // composeHost == keyboard ComposeView; window coords + key-relative
        // offset give the absolute window position PopupWindow.showAtLocation
        // needs. Null composeHost leaves the scratch untouched; the field
        // starts at [0, 0] so the pre-mount path resolves to window origin
        // (legacy behaviour).
        composeHostProvider()?.getLocationInWindow(locationScratch)
        val anchorTopXInWindow = locationScratch[0] + keyAreaOffsetXProvider() + bounds.visible.left
        val anchorTopYInWindow = locationScratch[1] + bounds.visible.top

        val isLandscape = taigikeyboard.resources.configuration.orientation ==
            android.content.res.Configuration.ORIENTATION_LANDSCAPE
        val inputMode = prefs.inputMode
        val caps = capsStateManager.caps
        val capsLock = capsStateManager.capsLock
        val isNasalMarkerUppercaseEnabled = prefs.isNasalMarkerUppercaseEnabled
        val computedLabel = computeKeyLetter(bounds.data, inputMode, caps, capsLock, isNasalMarkerUppercaseEnabled)
        // TPS glyph keys get their own glyph prepended to the long-press popup
        // so the base letter stays selectable (base-first; parity with iOS
        // Callouts.TPSCallouts.calloutChars). Applied at anchor resolution, not
        // in the layout JSON, because the keycap hint draws data.popup directly. A custom layout's own
        // list is shown as stored, so it gets no prepend. Runs on every key-down: the label set is read
        // only for a TPS glyph key (no symbol-page key is one, so the keyboard mode needs no check).
        val isPrependCandidate = prefs.isTpsLayout && bounds.data.isTpsGlyphWithPopup()
        val anchorData =
            tpsPopupWithBaseGlyph(bounds.data, isPrependCandidate && bounds.data.label !in prefs.customCalloutLabels(inputMode))

        // Popup cells are only consumed by the long-press extend() path, so
        // build them lazily; a plain tap never runs buildPopupCells. Caps state
        // was captured above, so a shift release during the long-press delay
        // does not change what the popup shows.
        val popupCells = if (anchorData.popup.isEmpty()) {
            lazyOf(emptyList())
        } else {
            lazy(LazyThreadSafetyMode.NONE) {
                buildPopupCells(anchorData, inputMode, caps, capsLock, isNasalMarkerUppercaseEnabled, taigikeyboard.resources)
            }
        }

        return KeyAnchor(
            data = anchorData,
            measuredWidth = bounds.visible.width,
            measuredHeight = bounds.visible.height,
            xInKeyboard = bounds.visible.left,
            keyboardWidth = keyboardWidth,
            xInWindow = anchorTopXInWindow,
            yInWindow = anchorTopYInWindow,
            computedLabel = computedLabel,
            popupCells = popupCells,
            isLandscape = isLandscape,
            desiredKeyWidth = desiredKeyWidth,
            desiredKeyHeight = desiredKeyHeight,
            isSplit = isSplitProvider(),
        )
    }
}
