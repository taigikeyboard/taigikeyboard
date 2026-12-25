package com.siansiansu.taigikeyboard.ime.text.overlays

import android.content.Context
import android.util.AttributeSet
import android.util.TypedValue
import android.view.Gravity
import android.widget.FrameLayout
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.ViewCompositionStrategy
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.i18n.DisplayLanguage
import com.siansiansu.taigikeyboard.i18n.ProvideDisplayLanguage
import com.siansiansu.taigikeyboard.ime.core.CompositionRoot
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.smartbar.KeyboardChromeColors
import com.siansiansu.taigikeyboard.ime.theme.KeyboardMaterialTheme
import com.siansiansu.taigikeyboard.ime.theme.isKeyboardNightMode

/**
 * Layout selection overlay view.
 *
 * Thin FrameLayout shell hosting Compose M3 content ([LayoutOverlayContent] — preview-card
 * sections), following the ComposeView pattern of SymbolSelectionOverlayView. Card colors honor
 * the user-customizable keyboard theme ([KeyboardChromeColors]).
 */
class LayoutSelectionOverlayView : FrameLayout {
    companion object {
        private const val TAG = "LayoutSelectionOverlay"
    }

    // A7: IME-only overlay; `context` resolves to the `TaigiKeyboard` service.
    private val prefs: PrefHelper get() = (context as TaigiKeyboard).prefs
    private val logger by lazy { CompositionRoot.shared(context).logger }

    private var isShowing: Boolean = false
    private var composeView: ComposeView? = null

    // Bumped on each show() to re-resolve keyboard colors + re-seed the selected layout from prefs.
    private val refreshTrigger = mutableIntStateOf(0)
    private val smartbarHeightPx = mutableIntStateOf(0)

    var onLayoutSelected: ((String) -> Unit)? = null

    constructor(context: Context) : this(context, null)
    constructor(context: Context, attrs: AttributeSet?) : this(context, attrs, 0)
    constructor(context: Context, attrs: AttributeSet?, defStyleAttr: Int) : super(context, attrs, defStyleAttr)

    init {
        visibility = GONE
        val typedValue = TypedValue()
        if (context.theme.resolveAttribute(R.attr.keyboard_bgColor, typedValue, true)) {
            setBackgroundColor(typedValue.data)
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()

        // DisposeOnDetachedFromWindow (not …ViewTreeLifecycleDestroyed): the IME input view
        // detaches on config change while the service Lifecycle stays alive, so the composition
        // must dispose at the detach boundary. See SymbolSelectionOverlayView for the same rationale.
        composeView =
            ComposeView(context).apply {
                setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnDetachedFromWindow)
            }

        addView(
            composeView,
            LayoutParams(
                LayoutParams.MATCH_PARENT,
                LayoutParams.MATCH_PARENT,
            ),
        )

        composeView?.setContent {
            KeyboardMaterialTheme {
                val trigger by refreshTrigger
                // i18n live-switch: the IME (same process) follows the SAME DataStore tag the host
                // writes, so a host-side change recomposes this overlay live (no IME service restart).
                val displayLanguageTag by prefs
                    .observeDisplayLanguage()
                    .collectAsState(initial = prefs.displayLanguageTag)
                ProvideDisplayLanguage(DisplayLanguage.fromTag(displayLanguageTag)) {
                    LayoutOverlayContent(
                        appearance = rememberKeyboardOverlayAppearance(prefs, trigger),
                        selectedKey = remember(trigger) { prefs.keyboardLayoutType },
                        // Tapping the active custom layout's base selects the built-in layout.
                        selectedCustomLayoutId = remember(trigger) { prefs.activeCustomLayout?.id },
                        customLayouts = remember(trigger) { prefs.loadCustomLayouts() },
                        tables = CompositionRoot.shared(context).customLayoutTables,
                        isDark = isKeyboardNightMode(context),
                        previewInputMode = remember(trigger) { prefs.romanizationScript.inputMode },
                        resetKey = trigger,
                        topInsetPx = smartbarHeightPx.intValue.toFloat(),
                        onLayoutSelected = { key ->
                            // Persist BEFORE notifying so onKeyboardLayoutTypeChanged sees the new pref.
                            prefs.keyboardLayoutType = key
                            notifySelected(key)
                        },
                        onCustomLayoutSelected = { layout ->
                            // Its own write: the built-in setter would clear the custom selection.
                            prefs.applyCustomLayout(layout)
                            notifySelected(layout.base)
                        },
                        goodTaigiMode = remember(trigger) { prefs.inputMode.takeIf { prefs.goodTaigi.startsWith("1") } },
                        goodTaigiLayouts = remember(trigger) { prefs.loadGoodTaigiLayouts() },
                        selectedGoodTaigiLayoutId = remember(trigger) { prefs.activeGoodTaigiLayout?.id },
                        onGoodTaigiLayoutSelected = { layout ->
                            prefs.applyGoodTaigiLayout(layout)
                            notifySelected(prefs.keyboardLayoutType)
                        },
                        onGoodTaigiSelected = { mode ->
                            prefs.selectGoodTaigi(mode)
                            notifySelected(prefs.keyboardLayoutType)
                        },
                    )
                }
            }
        }
    }

    private fun notifySelected(layoutType: String) {
        onLayoutSelected?.invoke(layoutType)
        // The registered callback already hides synchronously; this defensive close covers a null
        // callback so the overlay still collapses on selection.
        hide()
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        // Remove the child + drop the ref so a later reattach rebuilds a single fresh ComposeView
        // instead of stacking a second one on top of the (now composition-disposed) old child.
        composeView?.let { removeView(it) }
        composeView = null
    }

    /**
     * Show the overlay.
     * @param keyboardHeight Total keyboard height (smartbar + keyboard) to size the overlay.
     * @param smartbarHeight Live candidate-bar height; the overlay starts below it.
     */
    fun show(
        keyboardHeight: Int,
        smartbarHeight: Int,
    ) {
        if (isShowing) return

        smartbarHeightPx.intValue = smartbarHeight
        if (keyboardHeight > 0) {
            val overlayHeight = keyboardHeight - smartbarHeight
            layoutParams = (layoutParams as? FrameLayout.LayoutParams)?.apply {
                height = overlayHeight
                topMargin = smartbarHeight
            } ?: FrameLayout
                .LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    overlayHeight,
                ).apply {
                    gravity = Gravity.TOP
                    topMargin = smartbarHeight
                }
        }

        // Re-resolve colors + re-seed the selected layout from prefs.
        refreshTrigger.intValue++
        visibility = VISIBLE
        isShowing = true

        logger.debug(TAG) { "[SHOW] Layout selection overlay shown, height=$keyboardHeight" }
    }

    /**
     * Hide the overlay.
     */
    fun hide() {
        if (!isShowing) return

        visibility = GONE
        isShowing = false

        logger.debug(TAG) { "[HIDE] Layout selection overlay hidden" }
    }

    fun isVisible(): Boolean = isShowing
}
