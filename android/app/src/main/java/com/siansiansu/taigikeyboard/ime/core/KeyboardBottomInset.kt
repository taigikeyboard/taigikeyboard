package com.siansiansu.taigikeyboard.ime.core

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Resources
import android.provider.Settings
import androidx.core.view.WindowInsetsCompat
import kotlin.math.roundToInt

/**
 * The space kept below the keyboard keys so the bottom row clears the navigation area
 * (`INVARIANT_keyboard_navbar_inset_padding`).
 *
 * The system's IME navigation bar (AOSP gesture mode) makes the keyboard's bottom inset at least
 * `navigation_bar_frame_height`, so that height is the conventional gap; a smaller reported inset
 * is raised to it (as `references/trime` `BaseInputView.getNavBarBottomInset` does). Some OEMs
 * (Xiaomi MIUI / HyperOS) draw no IME navigation bar for third-party keyboards and report no
 * bottom inset at all while gesture navigation is on; the gesture setting then decides.
 */
object KeyboardBottomInset {
    /** AOSP `navigation_bar_frame_height` default, used when the resource is missing. */
    private const val FALLBACK_FRAME_HEIGHT_DP = 48

    /** AOSP `Settings.Secure.NAVIGATION_MODE` (hidden): 2 = gestural. */
    private const val AOSP_NAVIGATION_MODE = "navigation_mode"
    private const val AOSP_NAVIGATION_MODE_GESTURAL = 2

    /** MIUI / HyperOS `Settings.Global`: 1 = full-screen gestures (`gyf-dev/ImmersionBar` `Constants`). */
    private const val MIUI_FULL_SCREEN_GESTURE = "force_fsg_nav_bar"

    /** [insetPx] = the largest bottom inset among navigation bars and system gestures. */
    fun paddingPx(
        insetPx: Int,
        frameHeightPx: Int,
        isGestureNavigation: Boolean,
    ): Int =
        when {
            insetPx > 0 -> maxOf(insetPx, frameHeightPx)
            isGestureNavigation -> frameHeightPx
            else -> 0
        }

    fun paddingPx(
        insets: WindowInsetsCompat,
        context: Context,
    ): Int = paddingPx(maxBottomInsetPx(insets), frameHeightPx(context.resources), isGestureNavigation(context))

    fun maxBottomInsetPx(insets: WindowInsetsCompat): Int =
        maxOf(
            insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom,
            insets.getInsets(WindowInsetsCompat.Type.mandatorySystemGestures()).bottom,
            insets.getInsets(WindowInsetsCompat.Type.systemGestures()).bottom,
        )

    // AOSP `navigation_bar_frame_height_landscape` aliases this dimen, so one read serves both
    // orientations.
    @SuppressLint("DiscouragedApi") // framework-internal dimen, no public API exposes it
    fun frameHeightPx(resources: Resources): Int {
        val id = resources.getIdentifier("navigation_bar_frame_height", "dimen", "android")
        return if (id != 0) {
            resources.getDimensionPixelSize(id)
        } else {
            (FALLBACK_FRAME_HEIGHT_DP * resources.displayMetrics.density).roundToInt()
        }
    }

    fun isGestureNavigation(context: Context): Boolean {
        val resolver = context.contentResolver
        return Settings.Secure.getInt(resolver, AOSP_NAVIGATION_MODE, -1) == AOSP_NAVIGATION_MODE_GESTURAL ||
            Settings.Global.getInt(resolver, MIUI_FULL_SCREEN_GESTURE, 0) == 1
    }
}
