package com.siansiansu.taigikeyboard.ime.core

import org.junit.Assert.assertEquals
import org.junit.Test

// Pins the keyboard bottom gap rule (INVARIANT_keyboard_navbar_inset_padding).
class KeyboardBottomInsetTest {
    // Samsung A55 (density 2.8125): navigation_bar_frame_height 48dp = 135px.
    private val frame = 135

    @Test
    fun paddingPx_threeButtonInset_keepsInset() {
        // trace: three-button navigationBars = 135px → max(135, 135)
        assertEquals(135, KeyboardBottomInset.paddingPx(insetPx = 135, frameHeightPx = frame, isGestureNavigation = false))
    }

    @Test
    fun paddingPx_insetTallerThanFrame_keepsInset() {
        assertEquals(160, KeyboardBottomInset.paddingPx(insetPx = 160, frameHeightPx = frame, isGestureNavigation = true))
    }

    @Test
    fun paddingPx_smallGestureInset_raisedToFrame() {
        // trace: gesture pill only, navigationBars = 42px → raised to the IME navigation bar height
        assertEquals(frame, KeyboardBottomInset.paddingPx(insetPx = 42, frameHeightPx = frame, isGestureNavigation = true))
    }

    @Test
    fun paddingPx_noInsetWithGestureNavigation_usesFrame() {
        // trace: Xiaomi third-party keyboard, full-screen gestures, every bottom inset 0
        assertEquals(frame, KeyboardBottomInset.paddingPx(insetPx = 0, frameHeightPx = frame, isGestureNavigation = true))
    }

    @Test
    fun paddingPx_noInsetWithoutGestureNavigation_isZero() {
        assertEquals(0, KeyboardBottomInset.paddingPx(insetPx = 0, frameHeightPx = frame, isGestureNavigation = false))
    }
}
