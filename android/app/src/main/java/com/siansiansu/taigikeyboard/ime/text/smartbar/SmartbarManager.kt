package com.siansiansu.taigikeyboard.ime.text.smartbar

import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import androidx.core.view.children
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.NextWordDecideResult
import com.siansiansu.taigikeyboard.i18n.StringResolver
import com.siansiansu.taigikeyboard.ime.core.CompositionRoot
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.core.logging.TraceContext
import com.siansiansu.taigikeyboard.ime.core.logging.TraceId
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.settings.CandidateDisplayMode
import com.siansiansu.taigikeyboard.ime.settings.OneHandedMode
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.TextInputManager
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateClickHandler
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateDisplayParams
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateMode
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateStripState
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardMode
import com.siansiansu.taigikeyboard.ime.text.nextword.NextWordController
import com.siansiansu.taigikeyboard.ime.text.overlays.CandidateOverlayView
import com.siansiansu.taigikeyboard.ime.text.overlays.LayoutSelectionOverlayView
import com.siansiansu.taigikeyboard.ime.text.overlays.OneHandedMenuOverlayView
import com.siansiansu.taigikeyboard.ime.text.overlays.SettingsSelectionOverlayView
import com.siansiansu.taigikeyboard.ime.text.overlays.SymbolSelectionOverlayView
import com.siansiansu.taigikeyboard.ime.theme.ThemeAppearanceCache
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.isKeyboardNightMode
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.atomic.AtomicReference

/**
 * Smartbar manager — owns the candidate StateFlow and display state; the strip
 * renders the whole candidate list.
 */
class SmartbarManager(
    private val taigikeyboard: TaigiKeyboard,
    private val prefs: PrefHelper,
    private val compositionRoot: CompositionRoot,
    private val textInputManager: TextInputManager,
) : TaigiKeyboard.EventListener {
    private var isComposingEnabled: Boolean = false
    var smartbarView: SmartbarView? = null
        private set
    var candidateOverlayView: CandidateOverlayView? = null
        private set
    var layoutSelectionOverlayView: LayoutSelectionOverlayView? = null
        private set
    var symbolSelectionOverlayView: SymbolSelectionOverlayView? = null
        private set
    var settingsSelectionOverlayView: SettingsSelectionOverlayView? = null
        private set
    var oneHandedMenuOverlayView: OneHandedMenuOverlayView? = null
        private set

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    // Current suggestions list (for frequency recording, AtomicReference for thread safety)
    private val currentSuggestionsRef = AtomicReference<List<TaigiWord>>(emptyList())
    private inline var currentSuggestions: List<TaigiWord>
        get() = currentSuggestionsRef.get()
        set(value) {
            currentSuggestionsRef.set(value)
        }

    // Expand/collapse state
    private var isExpanded: Boolean = false
    private var hasCandidates: Boolean = false

    /** Current laid-out keyboard height (smartbar + keyboard body incl. its nav-bar padding). */
    var keyboardHeightProvider: () -> Int = { 0 }

    /** True when the live IME window and active keyboard mode support split layout. */
    var canSplitCurrentModeProvider: () -> Boolean = { false }

    /** True when the live IME window supports split layout in character/symbol modes. */
    var canSplitWindowProvider: () -> Boolean = { false }

    // EFFECTIVE script-flag cache (avoid DataStore async write timing issues). Holds the
    // derived Hanji-first flag (stored AND mode != ROMAN_ONLY); every strip /
    // overlay / layout reader goes through these, never the stored prefs.
    private var cachedIsHanjiFirst: Boolean = false
    private var cachedIsFullWidthPunctuation: Boolean = false

    // Compose-side render state. Subsystems that read `currentSuggestions` /
    // `hasCandidates` continue to do so directly; this flow drives only the
    // candidate strip + English 3-col rendering.
    private var candidateUpdateSeq: Long = 0L

    // Resolved-theme cache for the candidate strip colors + text scale. Mirrors the
    // KeyboardAppearanceResolver cache (keys) so both read the SAME resolved theme,
    // not raw prefs.colorSettings — a built-in/user theme then drives the candidate
    // bar too, while the default theme stays byte-identical.
    private val themeCache = ThemeAppearanceCache(prefs)
    private val _candidateStripState =
        MutableStateFlow(
            CandidateStripState(
                mode = CandidateMode.Empty,
                display = INITIAL_DISPLAY_PARAMS,
                updateSeq = 0L,
            ),
        )
    val candidateStripState: StateFlow<CandidateStripState> = _candidateStripState.asStateFlow()

    // --- Delegated handlers ---

    private val nextWordController =
        NextWordController(
            // Use the IME-lifecycle scope so the context-timeout `delay` job
            // is cancelled in `TaigiKeyboard.onDestroy`. A7 also cancels
            // SmartbarManager's own scope in `onDestroy`, but the 30 s
            // NextWord timeout stays on the service scope so cancellation
            // semantics match iOS (`nextword-engine-boundary.md` §13.5).
            scope = taigikeyboard.serviceScope,
            settingsProvider = taigikeyboard.prefs,
            awaitLexiconReady = compositionRoot::awaitLexiconReady,
            logger = compositionRoot.logger,
            onUpdateCandidates = { updateCandidates(it) },
            onClearCandidates = { clearCandidates() },
        )

    private val toolbarManager =
        ToolbarManager(
            prefs = prefs,
            logger = compositionRoot.logger,
            smartbarViewProvider = { smartbarView },
            candidateOverlayViewProvider = { candidateOverlayView },
            layoutSelectionOverlayViewProvider = { layoutSelectionOverlayView },
            symbolSelectionOverlayViewProvider = { symbolSelectionOverlayView },
            settingsSelectionOverlayViewProvider = { settingsSelectionOverlayView },
            oneHandedMenuOverlayViewProvider = { oneHandedMenuOverlayView },
            onInputModeChanged = { mode ->
                when (mode) {
                    "emoji" -> taigikeyboard.setActiveInput(R.id.media_input)
                    "hide_self" -> taigikeyboard.requestHideSelf(0)
                }
            },
            onLayoutSelected = { newLayoutType ->
                textInputManager.onKeyboardLayoutTypeChanged(newLayoutType)
            },
            getKeyboardHeight = { keyboardHeightProvider() },
            getSmartbarHeight = { smartbarHeightPx() },
            canSplitCurrentMode = { canSplitCurrentModeProvider() },
            canSplitWindow = { canSplitWindowProvider() },
        )

    internal var publishedCandidatesToken: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager.StateToken? = null
        private set

    private val candidateClickHandler =
        CandidateClickHandler(
            taigikeyboard = taigikeyboard,
            getCurrentSuggestions = { currentSuggestions },
            getComposingManager = { taigikeyboard.textInputManager.getComposingManager() },
            getPublishedCandidatesToken = { publishedCandidatesToken },
            onClearCandidates = { clearCandidates() },
            onNextWordPrediction = { displayText, roman -> nextWordController.handleNextWordPrediction(displayText, roman) },
            onRequestCandidateRefresh = { taigikeyboard.textInputManager.requestTaigiCandidateRefresh() },
        )

    // --- Public delegation API to ToolbarManager ---

    var activeContainer: SmartbarContainer
        get() = toolbarManager.activeContainer
        set(value) {
            toolbarManager.activeContainer = value
        }

    fun isShowingNextWordCandidates(): Boolean = nextWordController.isShowingNextWordCandidates()

    fun handleBackspaceForNextWord(textBeforeCursor: String) = nextWordController.handleBackspaceForNextWord(textBeforeCursor)

    fun noteCharacterTypedOutsideComposition(char: String) = nextWordController.noteCharacterTypedOutsideComposition(char)

    fun nextWordRequestContext() = nextWordController.requestContext()

    /**
     * Run the composition's next-word decision (`ComposingTransition.Effect.NextWordDecided`:
     * the engine applied the commit's, unnail's or abort's next-word handshake in the
     * composing call) on the underlying [NextWordController]. Wired into
     * [com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager] via its
     * `nextWordRouter` constructor parameter.
     *
     * A decision that clears the predictions clears the strip here, without a second
     * `ClearForNewComposing` (the engine already ran it): the decision is applied
     * with the UI already cleared. A Continuous backspace-pop's decision clears
     * nothing unless predictions were showing, so live composing candidates do not
     * flicker.
     */
    fun dispatchComposingNextWordDecision(decision: NextWordDecideResult) {
        if (decision.effects.any { it is NextWordDecideResult.Effect.ClearPredictionsUI }) {
            clearCandidateStrip()
        }
        nextWordController.applyComposingDecision(decision)
    }

    fun collapseToolbarIfOpen() = toolbarManager.collapseToolbarIfOpen()

    fun selectOneHandedMode(mode: OneHandedMode) = toolbarManager.selectOneHandedMode(mode)

    fun refreshKeyboardButton(resolver: StringResolver) = toolbarManager.refreshKeyboardButton(resolver)

    /** Dismisses overlays that snapshot split eligibility and window height when geometry or fold state changes. */
    fun onSplitEligibilityMaybeChanged() {
        oneHandedMenuOverlayView?.hide()
        settingsSelectionOverlayView?.hide()
    }

    val preferredContainer: SmartbarContainer get() = toolbarManager.preferredContainer

    // --- Number row ---

    private val numberRowButtonOnClickListener =
        View.OnClickListener { v ->
            val keyData =
                when (v.id) {
                    R.id.number_row_0 -> KeyData(48, "0")
                    R.id.number_row_1 -> KeyData(49, "1")
                    R.id.number_row_2 -> KeyData(50, "2")
                    R.id.number_row_3 -> KeyData(51, "3")
                    R.id.number_row_4 -> KeyData(52, "4")
                    R.id.number_row_5 -> KeyData(53, "5")
                    R.id.number_row_6 -> KeyData(54, "6")
                    R.id.number_row_7 -> KeyData(55, "7")
                    R.id.number_row_8 -> KeyData(56, "8")
                    R.id.number_row_9 -> KeyData(57, "9")
                    else -> KeyData(0)
                }
            TraceContext.withTrace(TraceId.next()) {
                taigikeyboard.textInputManager.sendKeyPress(keyData)
            }
        }

    private val logger get() = compositionRoot.logger

    companion object {
        private const val TAG = "SmartbarManager"

        private val INITIAL_DISPLAY_PARAMS =
            CandidateDisplayParams(
                isHanjiFirst = false,
                candidateDisplayMode = CandidateDisplayMode.SIDE_BY_SIDE,
                fontType = "",
                layoutType = "",
                textSizeScale = 1.0f,
                candidateTextColor = null,
                themeTitleColor = 0,
                themeSubtitleColor = 0,
                themeKeyBgColor = 0,
                themePressedHighlightColor = 0,
                smartbarHeightPx = 0,
            )
    }

    fun registerSmartbarView(smartbarView: SmartbarView) {
        logger.i(TAG, "registerSmartbarView(smartbarView)")

        this.smartbarView = smartbarView

        val numberRow = smartbarView.findViewById<LinearLayout>(R.id.number_row)
        for (numberRowButton in numberRow.children) {
            if (numberRowButton is Button) {
                numberRowButton.setOnClickListener(numberRowButtonOnClickListener)
            }
        }

        // Expand/collapse button click
        smartbarView.expandToggleButton?.setOnClickListener {
            toggleExpandState()
        }

        // Toolbar toggle and actions (delegated)
        toolbarManager.setupToolbar(smartbarView)

        // Re-publish state with fresh display params so the new Compose strip
        // picks up the latest theme colors / height / font scale immediately
        // after onConfigurationChanged recreates the input view; otherwise
        // stale CandidateDisplayParams persist until the next updateCandidates
        // / updateEnglishCandidates / clearCandidates call.
        pushCandidateState(_candidateStripState.value.mode)
    }

    internal fun gridSuggestions() = currentSuggestions

    /** The candidate the strip highlights: the one a GoodTaigi Enter commits. */
    internal val gridChoice get() = (_candidateStripState.value.mode as? CandidateMode.Taigi)?.selected ?: 0

    internal fun highlightGridChoice(index: Int) {
        if (index in currentSuggestions.indices) pushCandidateState(CandidateMode.Taigi(currentSuggestions, index))
    }

    fun onTaigiCandidateClicked(
        word: TaigiWord,
        index: Int,
    ) {
        candidateClickHandler.handleCandidateClick(word, index)
    }

    fun onEnglishCandidateClicked(index: Int) {
        candidateClickHandler.handleEnglishCandidateClick(index)
    }

    fun registerLayoutSelectionOverlayView(overlayView: LayoutSelectionOverlayView) {
        logger.i(TAG, "registerLayoutSelectionOverlayView(overlayView)")

        this.layoutSelectionOverlayView = overlayView

        overlayView.onLayoutSelected = { newLayoutType ->
            textInputManager.onKeyboardLayoutTypeChanged(newLayoutType)
            layoutSelectionOverlayView?.hide()
            if (prefs.isToolbarAutoCollapse) collapseToolbarIfOpen()
        }
    }

    fun registerSymbolSelectionOverlayView(overlayView: SymbolSelectionOverlayView) {
        logger.i(TAG, "registerSymbolSelectionOverlayView(overlayView)")

        this.symbolSelectionOverlayView = overlayView

        overlayView.onSymbolSelected = { symbol ->
            val cm = textInputManager.getComposingManager()
            val wasComposing = cm?.isComposing() == true
            taigikeyboard.beginInputEvent()
            try {
                taigikeyboard.currentInputConnection?.let { ic ->
                    ic.beginBatchEdit()
                    try {
                        if (wasComposing) {
                            cm?.commitComposition(ic)
                        }
                        ic.commitText(symbol, 1)
                    } finally {
                        ic.endBatchEdit()
                    }
                    cm?.disarmAutoSpace()
                    taigikeyboard.clearSpaceMarks()
                    if (wasComposing) {
                        clearCandidates()
                    }
                }
            } finally {
                taigikeyboard.finalizeInputEvent(cm, wasComposingAtEventStart = wasComposing)
            }
        }
    }

    fun registerOneHandedMenuOverlayView(overlayView: OneHandedMenuOverlayView) {
        oneHandedMenuOverlayView = overlayView
        overlayView.onSelectMode = { mode -> toolbarManager.selectOneHandedMode(mode) }
        overlayView.onSelectDismiss = { toolbarManager.selectDismissToolbarAction() }
        overlayView.onToggleSplit = { toolbarManager.toggleSplitKeyboard() }
    }

    fun registerSettingsSelectionOverlayView(overlayView: SettingsSelectionOverlayView) {
        logger.i(TAG, "registerSettingsSelectionOverlayView(overlayView)")

        this.settingsSelectionOverlayView = overlayView

        overlayView.onHide = {
            refreshScriptFlagCache()
            // Double-tap toggles are live-read by ComposingManager via
            // EngineSettingsProvider.current — no manual refresh needed.
        }

        overlayView.onOpenApp = {
            val context = overlayView.context
            val intent =
                android.content.Intent(
                    context,
                    com.siansiansu.taigikeyboard.settings.SettingsMainActivity::class.java,
                )
            intent.flags = android.content.Intent.FLAG_ACTIVITY_NEW_TASK or
                android.content.Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED or
                android.content.Intent.FLAG_ACTIVITY_CLEAR_TOP
            context.startActivity(intent)
            taigikeyboard.requestHideSelf(0)
            settingsSelectionOverlayView?.hide()
        }
    }

    fun registerCandidateOverlayView(overlayView: CandidateOverlayView) {
        logger.i(TAG, "registerCandidateOverlayView(overlayView)")

        this.candidateOverlayView = overlayView

        overlayView.onCollapse = {
            collapseCandidateView()
        }

        overlayView.onSuggestionSelected = { word, index ->
            candidateClickHandler.handleOverlaySuggestionSelected(word, index)
        }

        overlayView.onTranslateToggle = {
            toggleTranslateSwapped()
        }
    }

    override fun onDestroy() {
        logger.i(TAG, "onDestroy()")

        // A7: cancel the manager-owned scope so CandidateClickHandler jobs do
        // not outlive the IME service instance. Pre-A7 this scope leaked
        // because `SmartbarManager` was a resurrectable companion singleton.
        scope.cancel()

        smartbarView = null
        layoutSelectionOverlayView = null
        symbolSelectionOverlayView = null
        settingsSelectionOverlayView = null
    }

    fun onStartInputView(
        keyboardMode: KeyboardMode,
        isComposingEnabled: Boolean,
    ) {
        this.isComposingEnabled = isComposingEnabled

        // Reset NextWord context (switching input fields)
        nextWordController.resetContext()

        // A host can turn a text editor into a password one by a restart alone, with no
        // `onFinishInputView`: the previous field's candidates, and a fetch still in flight, end here.
        if (!isComposingEnabled) clearCandidates()

        // Initialize cache
        refreshScriptFlagCache()

        when {
            keyboardMode == KeyboardMode.NUMERIC ||
                keyboardMode == KeyboardMode.PHONE ||
                keyboardMode == KeyboardMode.PHONE2 -> {
                smartbarView?.visibility = View.GONE
            }

            else -> {
                smartbarView?.visibility = View.VISIBLE
                layoutSelectionOverlayView?.hide()
                symbolSelectionOverlayView?.hide()
                settingsSelectionOverlayView?.hide()
                activeContainer = SmartbarContainer.CANDIDATES
                toolbarManager.updateInputModeSwitcherState()
            }
        }
    }

    fun onFinishInputView() {
        clearCandidates()
        // The callout is transient: one left open would reopen with the next input view.
        oneHandedMenuOverlayView?.hide()
    }

    /** True when any full-keyboard overlay panel covers the keys (space-bar flick is blocked). */
    fun hasOpenOverlay(): Boolean =
        candidateOverlayView?.isVisible() == true ||
            layoutSelectionOverlayView?.isVisible() == true ||
            symbolSelectionOverlayView?.isVisible() == true ||
            settingsSelectionOverlayView?.isVisible() == true ||
            oneHandedMenuOverlayView?.isVisible() == true

    override fun onInputModeChanged(newInputMode: String) {
        refreshScriptFlagCache()
        toolbarManager.updateInputModeSwitcherState(newInputMode)
    }

    fun updateCandidates(
        suggestions: List<TaigiWord>,
        sourceToken: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager.StateToken? = null,
    ) {
        val view = smartbarView ?: return

        if (suggestions.isEmpty()) {
            clearCandidates()
            return
        }

        val isNextWord = suggestions.firstOrNull()?.id?.let { it < 0 } ?: false
        logger.debug(TAG) {
            "[DEBUG] updateCandidates: count=${suggestions.size}, isNextWord=$isNextWord, first='${suggestions.firstOrNull()?.displayText}'"
        }

        currentSuggestions = suggestions
        publishedCandidatesToken = if (isNextWord) null else sourceToken
        hasCandidates = true
        nextWordController.setShowingNextWord(isNextWord)

        // Switch to candidates view (but don't force-switch from toolbar)
        if (activeContainer != SmartbarContainer.CANDIDATES &&
            activeContainer != SmartbarContainer.TOOLBAR
        ) {
            activeContainer = SmartbarContainer.CANDIDATES
        }

        logger.debug(TAG) {
            "[DEBUG] updateCandidates completed: count=${suggestions.size}, containerVisible=${view.candidatesContainer?.visibility == View.VISIBLE}"
        }

        updateExpandButtonVisibility()

        pushCandidateState(CandidateMode.Taigi(suggestions))
    }

    fun getCachedIsHanjiFirst(): Boolean = cachedIsHanjiFirst

    /** Layout-facing punctuation width, cached beside the candidate projection; feeds the layout / appearance providers. */
    fun getCachedIsFullWidthPunctuation(): Boolean = cachedIsFullWidthPunctuation

    /**
     * 文/A key + overlay control button. Flips the STORED swap: under
     * SIDE_BY_SIDE that flips the lead script and the punctuation width, under
     * COMBINED only the punctuation width (each cell commits its own script).
     * Inert under ROMAN_ONLY (always half-width) and TPS (always full-width,
     * hanji-first), where the key is hidden (`LayoutManager` /
     * `CandidateOverlayContent`); the guard keeps any other caller safe.
     * Both caches re-derive from the stored flag.
     */
    fun toggleTranslateSwapped() {
        if (!prefs.isScriptToggleAvailable) return
        prefs.storedIsHanjiFirst = !prefs.storedIsHanjiFirst
        refreshScriptFlagCache()
        refreshSurfacesForScriptFlags()

        logger.debug(TAG) { "[TRANSLATE] swapped=$cachedIsHanjiFirst fullWidth=$cachedIsFullWidthPunctuation" }
    }

    /**
     * Candidate Display changed (host picker or in-keyboard overlay — both arrive via
     * `PrefHelper.observeCandidateDisplayMode`): the derived pair flips without
     * any stored flag moving, so the same live surfaces the 文/A toggle touches
     * must re-render now, not on the next event. The layout reload inside also
     * adds / removes the 文/A key.
     */
    fun onCandidateDisplayModeChanged() {
        refreshScriptFlagCache()
        refreshSurfacesForScriptFlags()
        // The repaint above reuses `currentSuggestions`; under Romanization Only the engine
        // returns a DIFFERENT list (same-roman rows collapsed, §44), so the
        // composition is fetched again and the repaint is overwritten.
        textInputManager.refetchCandidatesForDisplayModeChange()

        logger.debug(TAG) { "[DISPLAY_MODE] candidateDisplayMode=${prefs.candidateDisplayMode}" }
    }

    private fun refreshScriptFlagCache() {
        cachedIsHanjiFirst = prefs.isHanjiFirst
        cachedIsFullWidthPunctuation = prefs.isFullWidthPunctuation
    }

    private fun refreshSurfacesForScriptFlags() {
        // Repaint the live strip in its own mode (its list is `currentSuggestions`): going
        // through `updateCandidates` would turn an English strip into a Taigi one, whose
        // tap commits a prediction.
        if (currentSuggestions.isNotEmpty()) {
            val mode = _candidateStripState.value.mode
            pushCandidateState(mode)

            if (isExpanded && mode is CandidateMode.Taigi) {
                candidateOverlayView?.updateSuggestions(currentSuggestions)
            }
        }

        textInputManager.reloadCurrentLayout()
        textInputManager.reloadAllLayoutsInBackground()
        textInputManager.invalidateAllKeys()
    }

    /**
     * Bumped on every strip clear ([clearCandidates], a next-word decision that clears). An async candidate producer captures
     * it when it starts and publishes only if it is unchanged, so a strip
     * cleared by any path (space, Enter, candidate tap, symbol, mode switch)
     * cannot be repopulated by a result computed for the text before the
     * clear.
     */
    var clearEpoch: Int = 0
        private set

    fun clearCandidates() {
        logger.debug(TAG) {
            val stackTrace = Thread.currentThread().stackTrace
            val caller = stackTrace.getOrNull(3)?.methodName ?: "unknown"
            "[DEBUG] clearCandidates() called from: $caller, hadCandidates=$hasCandidates"
        }

        clearCandidateStrip()
        nextWordController.clearNextWordState()
    }

    // The strip itself, with no next-word engine call.
    private fun clearCandidateStrip() {
        clearEpoch++
        currentSuggestions = emptyList()
        publishedCandidatesToken = null
        hasCandidates = false

        if (activeContainer == SmartbarContainer.CANDIDATES ||
            activeContainer == SmartbarContainer.ENGLISH_CANDIDATES
        ) {
            activeContainer = SmartbarContainer.CANDIDATES
        }

        updateExpandButtonVisibility()

        if (isExpanded) {
            collapseCandidateView()
        }

        pushCandidateState(CandidateMode.Empty)
    }

    private fun toggleExpandState() {
        isExpanded = !isExpanded
        smartbarView?.setExpandButtonState(isExpanded)

        if (isExpanded) {
            expandCandidateView()
        } else {
            collapseCandidateView()
        }

        logger.debug(TAG) { "[EXPAND] State toggled: isExpanded=$isExpanded" }
    }

    private fun updateExpandButtonVisibility() {
        smartbarView?.setExpandButtonVisible(hasCandidates)
    }

    private fun expandCandidateView() {
        logger.debug(TAG) { "[EXPAND] Expanding candidate view" }

        val overlay = candidateOverlayView
        if (overlay == null) {
            logger.w(TAG, "[EXPAND] Overlay view not registered")
            return
        }

        layoutSelectionOverlayView?.hide()
        symbolSelectionOverlayView?.hide()
        settingsSelectionOverlayView?.hide()

        // Resolve the active theme once so the overlay paints the theme surface
        // (continuous with the keyboard) instead of the flat `?smartbar_bgColor` chrome.
        // The first-candidate + pressed tints come from currentDisplay() so strip and
        // overlay share one resolution.
        val colorSettings = themeCache.resolve(isKeyboardNightMode(taigikeyboard.context)).colors
        val display = currentDisplay()
        overlay.show(
            currentSuggestions,
            keyboardHeightProvider(),
            colorSettings.surface,
            colorSettings.candidateTextColor,
            display.themeKeyBgColor,
            display.themePressedHighlightColor,
            colorSettings.candidateTints?.second,
        )
    }

    private fun collapseCandidateView() {
        isExpanded = false
        smartbarView?.setExpandButtonState(false)
        candidateOverlayView?.hide()

        logger.debug(TAG) { "[EXPAND] Collapsing candidate view" }
    }

    fun updateEnglishCandidates(suggestions: List<TaigiWord>) {
        smartbarView ?: return

        if (suggestions.isEmpty()) {
            clearCandidates()
            return
        }

        currentSuggestions = suggestions.take(3)
        hasCandidates = true
        nextWordController.clearNextWordState()

        if (activeContainer != SmartbarContainer.ENGLISH_CANDIDATES) {
            activeContainer = SmartbarContainer.ENGLISH_CANDIDATES
        }

        logger.debug(TAG) { "[ENGLISH] Updated 3-column candidates: ${currentSuggestions.map { it.roman }}" }

        pushCandidateState(CandidateMode.English(currentSuggestions))
    }

    private fun pushCandidateState(mode: CandidateMode) {
        candidateUpdateSeq += 1
        _candidateStripState.value =
            CandidateStripState(
                mode = mode,
                display = currentDisplay(),
                updateSeq = candidateUpdateSeq,
            )
    }

    /**
     * The bar was laid out at a new height: resize the text of the candidates already on show. Not a
     * push — `updateSeq` stays, so the strip keeps its scroll position.
     */
    fun onSmartbarHeightChanged() {
        _candidateStripState.value = _candidateStripState.value.copy(display = currentDisplay())
    }

    /** Live bar height; the unscaled dimension until the first layout. */
    private fun smartbarHeightPx(): Int =
        smartbarView?.height?.takeIf { it > 0 }
            ?: taigikeyboard.context.resources.getDimensionPixelSize(R.dimen.smartbar_height)

    private fun currentDisplay(): CandidateDisplayParams {
        val context = taigikeyboard.context
        val theme = themeCache.resolve(isKeyboardNightMode(context))
        val colorSettings = theme.colors
        // Themed keyboards tint first-candidate + pressed from the palette (gradient first stop,
        // else the fixed key fill); adaptive themes keep the neutral key_bgColor /
        // semiTransparentColor attrs.
        val tints = colorSettings.candidateTints
        return CandidateDisplayParams(
            isHanjiFirst = cachedIsHanjiFirst,
            candidateDisplayMode = prefs.candidateDisplayMode,
            fontType = prefs.fontType,
            layoutType = prefs.keyboardLayoutType,
            textSizeScale = theme.candidateTextSizeScale,
            candidateTextColor = colorSettings.candidateTextColor,
            themeTitleColor = getColorFromAttr(context, R.attr.smartbar_candidate_fgColor),
            themeSubtitleColor = getColorFromAttr(context, R.attr.smartbar_candidate_subtitle_fgColor),
            themeKeyBgColor = tints?.first ?: getColorFromAttr(context, R.attr.key_bgColor),
            themePressedHighlightColor = tints?.second ?: getColorFromAttr(context, R.attr.semiTransparentColor),
            smartbarHeightPx = smartbarHeightPx(),
        )
    }
}
