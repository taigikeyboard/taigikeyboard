package com.siansiansu.taigikeyboard.ime.text

import android.view.View
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.EditorInfo
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.ime.core.InputView
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.popup.KeyPopupManager
import com.siansiansu.taigikeyboard.ime.settings.OneHandedMode
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyVariation
import com.siansiansu.taigikeyboard.ime.text.keyboard.ImeKeyEventDispatcher
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyTouchCoordinator
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardMode
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardThemeSurfaceController
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardUiCoordinator
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardUiState
import com.siansiansu.taigikeyboard.ime.text.keyboard.SplitKeyboardPolicy
import com.siansiansu.taigikeyboard.ime.text.keyboard.TextInputKeyHandler
import com.siansiansu.taigikeyboard.ime.text.keyboard.performSpaceFlickSwitch
import com.siansiansu.taigikeyboard.ime.text.keyboard.showsGoodTaigiGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutManager
import com.siansiansu.taigikeyboard.ime.text.smartbar.SmartbarManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Manages all keyboard mode / layout / popup /
 * composing / smartbar / candidate-fetch coordination.
 *
 * Implements [TaigiKeyboard.EventListener]; consumes key events and
 * routes them through Rust engine bridges + UI state managers. Holds
 * the lifetime of the [LayoutManager], [SmartbarManager], [ComposingManager],
 * [CandidateUpdateCoordinator], and [CapsStateManager] subsystems.
 */
class TextInputManager(
    private val taigikeyboard: TaigiKeyboard,
    private val prefs: com.siansiansu.taigikeyboard.ime.settings.PrefHelper,
) : CoroutineScope by MainScope(),
    TaigiKeyboard.EventListener {
    var textViewGroup: android.view.ViewGroup? = null
        private set

    var keyVariation: KeyVariation = KeyVariation.NORMAL

    // Assigned by TaigiKeyboard.onCreate immediately after the SmartbarManager
    // is constructed — A7 reverses the pre-existing lazy-lookup cycle.
    lateinit var smartbarManager: SmartbarManager

    // Composing manager (synchronized access via composingLock)
    private val composingLock = Any()
    private val composingManagerState = MutableStateFlow<ComposingManager?>(null)

    /** The live composer. Each new editor gets its own, so a view that outlives one editor collects this. */
    val composingManagerFlow: StateFlow<ComposingManager?> = composingManagerState.asStateFlow()

    // Composing related properties
    private var isComposingEnabled: Boolean = false

    // --- Compose-side state surface -------------------------------------------------

    /** Single popup window stack reused for the IME-service lifetime. */
    private val popupHost: KeyPopupManager = KeyPopupManager(taigikeyboard)

    /** Cached reference to the keyboard ComposeView host inside the input view.
     *  Resolved once after [KeyboardUiCoordinator.mountKeyboardComposeView] so
     *  the popup anchor resolution avoids a `findViewById` walk. */
    private var composeHost: View? = null

    /** Applies the View-layer side of the active theme (background gradient on the
     *  common `text_input_content` parent + smartbar chrome transparency). Bound in
     *  [onRegisterInputView]; the Compose key body resolves its own transparency. */
    private var themeSurface: KeyboardThemeSurfaceController? = null

    // --- Delegated handlers ---

    private val capsStateManager =
        CapsStateManager(
            taigikeyboard = taigikeyboard,
            onInvalidateAllKeys = { pushAppearance() },
            onInvalidateCharacterKeys = { pushAppearance() },
        )

    /** Layout-facing punctuation width: the smartbar cache once it exists, the pref before that (init order). */
    private val fullWidthPunctuationProvider: () -> Boolean = {
        if (this::smartbarManager.isInitialized) {
            smartbarManager.getCachedIsFullWidthPunctuation()
        } else {
            prefs.isFullWidthPunctuation
        }
    }

    private val isComposingProvider: () -> Boolean =
        { synchronized(composingLock) { composingManagerState.value?.isComposing() == true } }

    private val appearanceResolver = KeyboardAppearanceResolver(
        prefs = prefs,
        taigikeyboard = taigikeyboard,
        capsStateManager = capsStateManager,
        isComposingProvider = isComposingProvider,
        fullWidthPunctuationProvider = fullWidthPunctuationProvider,
    )

    /** Owns the keyboard-body UI state + layout-reload cancellation chain.
     *  TIM keeps the appearance snapshot owner and the smartbar/measure side
     *  effects via the [onLayoutChanged] / [onActiveModeChanged] callbacks. */
    private val uiCoordinator = KeyboardUiCoordinator(
        scope = this,
        layoutManagerFactory = { LayoutManager(taigikeyboard, prefs) },
        fullWidthPunctuationProvider = fullWidthPunctuationProvider,
        onLayoutChanged = { pushAppearance() },
        onActiveModeChanged = {
            smartbarManager.activeContainer = smartbarManager.preferredContainer
        },
    )

    /** Forwarder of [KeyboardUiCoordinator.keyboardUi] preserved on TIM for
     *  source-compatible public access. */
    val keyboardUi: StateFlow<KeyboardUiState> = uiCoordinator.keyboardUi

    /** Touch state machine that drives [popupHost] + key-press dispatch. */
    private val coordinator: KeyTouchCoordinator =
        KeyTouchCoordinator(
            popupHost = popupHost,
            dispatcher = ImeKeyEventDispatcher(
                taigikeyboard = taigikeyboard,
                prefs = prefs,
                capsStateManager = capsStateManager,
                composeHostProvider = { composeHost },
                keyAreaOffsetXProvider = { coordinator.keyAreaOffsetX },
                isComposingProvider = isComposingProvider,
                // The cursor leaves the text these marks and predictions were made for.
                onCursorSwipeStart = {
                    taigikeyboard.clearSpaceMarks()
                    getComposingManager()?.disarmAutoSpace()
                    smartbarManager.clearCandidates()
                },
                onDispatchKeyPress = { data -> sendKeyPress(data) },
                isSplitProvider = { coordinator.isSplit },
                isSpaceFlickAllowedProvider = { this::smartbarManager.isInitialized && !smartbarManager.hasOpenOverlay() },
                onSpaceFlick = ::switchInputModeForSpaceFlick,
            ),
        )

    private lateinit var candidateCoordinator: CandidateUpdateCoordinator

    /** Per-keystroke handler — owns DELETE / ENTER / SPACE / Taigi /
     *  numeric / TLD dispatch. Bare `composingManager` reads stay
     *  un-synchronized (write-side synchronization is on TIM). */
    private val keyHandler = TextInputKeyHandler(
        taigikeyboard = taigikeyboard,
        prefs = prefs,
        capsStateManager = capsStateManager,
        uiCoordinator = uiCoordinator,
        composingManagerProvider = { composingManagerState.value },
        candidateCoordinatorProvider = { candidateCoordinator },
        smartbarManagerProvider = { smartbarManager },
    )

    // --- Public delegation API (preserves original interface) ---

    val caps: Boolean get() = capsStateManager.caps
    val capsLock: Boolean get() = capsStateManager.capsLock

    fun getComposingManager(): ComposingManager? = synchronized(composingLock) { composingManagerState.value }

    /**
     * Trigger the standard Taigi candidate recompute pipeline.
     * Used by [com.siansiansu.taigikeyboard.ime.text.candidates.CandidateClickHandler]
     * after a Continuous mid-commit, where the engine emits
     * `RefreshCandidates` but `DefaultComposingDelegate` treats it as a
     * no-op — the candidate flow has historically been driven from the
     * keystroke pipeline, not from effect dispatch.
     */
    fun requestTaigiCandidateRefresh() {
        candidateCoordinator.updateTaigiCandidates()
    }

    /** The strip's candidates, brought up to the composition as it is now ([CandidateUpdateCoordinator.settleTaigiCandidates]). */
    internal fun settledSuggestions(): List<TaigiWord> {
        candidateCoordinator.settleTaigiCandidates()
        return smartbarManager.gridSuggestions()
    }

    companion object {
        private const val TAG = "TextInputManager"
    }

    private val logger get() = taigikeyboard.compositionRoot.logger

    override fun onCreate() {
        logger.i(TAG, "onCreate()")

        candidateCoordinator =
            CandidateUpdateCoordinator(
                scope = this,
                taigikeyboard = taigikeyboard,
                // Synchronized getter: the coordinator resolves the manager from
                // a worker thread while `composingManager` is swapped on Main.
                getComposingManager = ::getComposingManager,
                smartbarManager = smartbarManager,
            )
    }

    override fun onRegisterInputView(inputView: InputView) {
        logger.i(TAG, "onRegisterInputView(inputView)")

        // All Main-thread setup runs synchronously so `TaigiKeyboard.onWindowShown`
        // (which usually fires after this returns; a fresh service can run it before
        // the InputView attaches) sees `textViewGroup` already populated.
        // Without this, `setActiveInput(R.id.text_input)` would race the
        // background coroutine, find `textViewGroup == null`, and
        // `mainViewFlipper.indexOfChild(null) == -1` would wrap to the last
        // child (`media_input`) — visible as the emoji keyboard appearing on
        // first install. Pins
        // `INVARIANT_keyboard_register_input_view_main_thread_setup`.
        popupHost.attachHostView(inputView)
        popupHost.installPopupViewTreeOwnersIfNeeded()

        textViewGroup = inputView.findViewById(R.id.text_input)

        // Publish layout + appearance + active mode into KeyboardUiState BEFORE
        // mounting the ComposeView. `mountKeyboardComposeView` runs `setContent`
        // on the already-attached InputView, which makes Compose create the
        // keyboard body's FIRST composition synchronously — it must read a
        // populated state so `KeyboardImeRoot` renders a non-empty body at the
        // IME window's first measure. An empty body would let `wrap_content` pin
        // the input view to smartbar-only height on cold open (the prior async
        // publish landed too late). `onStartInputView` re-publishes the
        // editor-specific mode synchronously for the register-before-start order.
        val activeKeyboardMode = uiCoordinator.activeKeyboardMode
        uiCoordinator.ensureLayoutLoadedNow(activeKeyboardMode)
        pushAppearance()
        uiCoordinator.publishActiveMode(activeKeyboardMode)

        composeHost = uiCoordinator.mountKeyboardComposeView(
            inputView = inputView,
            coordinator = coordinator,
            popupHost = popupHost,
            onHeightFactorChanged = { factor ->
                smartbarManager.smartbarView?.setHeightFactor(factor)
            },
            prefs = prefs,
            onOneHandedModeSelected = { mode -> smartbarManager.selectOneHandedMode(mode) },
            verticalFoldFlow = taigikeyboard.verticalFold,
        )

        // Paint the theme surface now: the InputView attaches inside the host ComposeView, so
        // `onWindowShown` can fire before this registration (observed on a fresh service after
        // an IME switch) and its `refreshTheme` then finds no controller to apply.
        themeSurface = KeyboardThemeSurfaceController(inputView, scope = this).also { it.apply(appearanceResolver.resolvedColors()) }

        val overlayView =
            inputView.findViewById<com.siansiansu.taigikeyboard.ime.text.overlays.CandidateOverlayView>(
                R.id.candidate_overlay,
            )
        smartbarManager.registerCandidateOverlayView(overlayView)

        val layoutOverlay =
            inputView.findViewById<com.siansiansu.taigikeyboard.ime.text.overlays.LayoutSelectionOverlayView>(
                R.id.layout_selection_overlay,
            )
        smartbarManager.registerLayoutSelectionOverlayView(layoutOverlay)

        val symbolOverlay =
            inputView.findViewById<com.siansiansu.taigikeyboard.ime.text.overlays.SymbolSelectionOverlayView>(
                R.id.symbol_selection_overlay,
            )
        smartbarManager.registerSymbolSelectionOverlayView(symbolOverlay)

        val settingsOverlay =
            inputView.findViewById<com.siansiansu.taigikeyboard.ime.text.overlays.SettingsSelectionOverlayView>(
                R.id.settings_selection_overlay,
            )
        smartbarManager.registerSettingsSelectionOverlayView(settingsOverlay)

        val oneHandedMenuOverlay =
            inputView.findViewById<com.siansiansu.taigikeyboard.ime.text.overlays.OneHandedMenuOverlayView>(
                R.id.one_handed_menu_overlay,
            )
        smartbarManager.registerOneHandedMenuOverlayView(oneHandedMenuOverlay)

        // Read at each overlay show, not snapshotted: the keyboard body's navigation-bar padding
        // lands after the first layout.
        val contentView: android.view.View? = inputView.findViewById(R.id.text_input_content)
        smartbarManager.keyboardHeightProvider = { contentView?.height ?: 0 }
        val windowLocation = IntArray(2)

        fun canSplitForMode(mode: KeyboardMode): Boolean {
            val view = contentView ?: return false
            view.getLocationInWindow(windowLocation)
            val res = taigikeyboard.resources
            return SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = view.width,
                density = res.displayMetrics.density,
                smallestScreenWidthDp = res.configuration.smallestScreenWidthDp,
                verticalFold = taigikeyboard.verticalFold.value,
                isSplitEnabled = true,
                oneHandedMode = OneHandedMode.OFF,
                mode = mode,
                containerWindowLeftPx = windowLocation[0],
            ) != null
        }
        smartbarManager.canSplitWindowProvider = { canSplitForMode(KeyboardMode.CHARACTERS) }
        smartbarManager.canSplitCurrentModeProvider = { canSplitForMode(keyboardUi.value.activeMode) }
    }

    override fun onDestroy() {
        logger.i(TAG, "onDestroy()")

        candidateCoordinator.destroy()
        coordinator.reset()
        popupHost.dismissAllPopups()

        cancel()
        smartbarManager.onDestroy()
    }

    override fun onStartInputView(
        info: EditorInfo?,
        restarting: Boolean,
    ) {
        // Null EditorInfo keeps `keyVariation` as-is per legacy behaviour — a
        // prior PASSWORD session stays PASSWORD/non-composing when the host
        // editor drops its EditorInfo on a restart. Only `isComposingEnabled`
        // is recomputed from the (unchanged) variation.
        val keyboardMode: KeyboardMode
        if (info != null) {
            val classification = EditorInfoClassifier.classify(info)
            keyboardMode = classification.mode
            keyVariation = classification.keyVariation
            isComposingEnabled = classification.isComposingEnabled
        } else {
            keyboardMode = KeyboardMode.CHARACTERS
            isComposingEnabled = keyVariation != KeyVariation.PASSWORD
        }

        val isComposingEligible = isComposingEnabled && keyboardMode == KeyboardMode.CHARACTERS
        // Restart in the same editor (app `setText` / `restartInput`): keep the
        // live manager and reconcile it against the host instead of rebuilding
        // + wiping the host composing region. That wipe deleted the first key
        // typed before a late restart landed (USER report 2026-09-12). The
        // host may still have changed under us, so `reconcileWithHost` below
        // re-reads it and discards state when the preedit is gone.
        val isManagerKept =
            synchronized(composingLock) {
                if (restarting && isComposingEligible && composingManagerState.value != null) {
                    true
                } else {
                    composingManagerState.value = if (isComposingEligible) newComposingManager() else null
                    false
                }
            }

        capsStateManager.updateCapsState()
        if (!isManagerKept) keyHandler.resetComposingText()
        uiCoordinator.publishKeyVariation(keyVariation)
        // Publish the editor's target mode layout SYNCHRONOUSLY so a fresh
        // ComposeView (register-before-start lifecycle order) measures the
        // correct non-empty body instead of async-swapping NUMERIC/PHONE in
        // after the first measure. Makes the following `setActiveKeyboardMode` a
        // cache hit → synchronous `publishActiveMode`. Warm shows → no I/O.
        uiCoordinator.ensureLayoutLoadedNow(keyboardMode)
        uiCoordinator.setActiveKeyboardMode(keyboardMode)
        // imeOptions / confirm-key label / composing flag may all flip on a
        // new editor — refresh appearance so KeyContent re-derives ENTER /
        // SPACE label visuals against the new EditorInfo.
        pushAppearance()
        smartbarManager.onStartInputView(keyboardMode, isComposingEnabled)

        taigikeyboard.autoSpaceTracker.seedSelection(
            selStart = info?.initialSelStart ?: -1,
            selEnd = info?.initialSelEnd ?: -1,
        )
        val manager = getComposingManager()
        if (!isManagerKept) {
            // v3.5.4 lifecycle (plan §4.2): the block above reassigned
            // `composingManager` and the preceding `resetComposingText()`
            // wiped the host editor's composing region — both signals say
            // "platform-side state is fresh", so the process-singleton Rust
            // engine MUST drop its preedit too. Without this bump, a new
            // editor would leave the engine holding stale buffer text that
            // the next `deleteBackward` query would read as authoritative
            // (Codex post-impl PR #197 r3163335192).
            manager?.bumpGeneration()
        } else if (manager != null) {
            manager.disarmAutoSpace()
            manager.reconcileWithHost(taigikeyboard.currentInputConnection)
            // The in-flight fetch may have been cancelled and the strip
            // cleared meanwhile (`onFinishInputView`); a surviving composition
            // needs its candidates back.
            if (manager.isComposing()) candidateCoordinator.updateTaigiCandidates()
        }
    }

    private fun newComposingManager(): ComposingManager =
        ComposingManager(
            settingsProvider = taigikeyboard.prefs,
            // The composition's next-word decision (Continuous mid / final
            // commits, abort) runs on the SmartbarManager-owned
            // NextWordController, under its envelope.
            nextWordRouter = { decision -> smartbarManager.dispatchComposingNextWordDecision(decision) },
            nextWordContext = { smartbarManager.nextWordRequestContext() },
            isCompositionCaretArmed = { taigikeyboard.autoSpaceTracker.isCompositionCaretArmed },
            isCompositionCaretVerified = { taigikeyboard.autoSpaceTracker.isCompositionCaretVerified },
            onCompositionEnded = { taigikeyboard.clearCompositionAutoSpaceArm() },
            logger = taigikeyboard.compositionRoot.logger,
        )

    override fun onFinishInputView(finishingInput: Boolean) {
        taigikeyboard.clearSpaceMarks()
        getComposingManager()?.disarmAutoSpace()
        getComposingManager()?.onInputViewFinished()
        candidateCoordinator.cancelAll()
        smartbarManager.onFinishInputView()
    }

    override fun onWindowShown() {
        refreshTheme()
    }

    /**
     * Re-pushes the key appearance AND re-applies the View-layer theme (background
     * gradient on the common parent + smartbar chrome transparency). Called when the
     * keyboard becomes visible so a theme change made while it was hidden takes
     * effect. The input view may register after this runs; `onRegisterInputView`
     * applies the surface itself for that order.
     */
    fun refreshTheme() {
        pushAppearance()
        themeSurface?.apply(appearanceResolver.resolvedColors())
    }

    /** Per-key recomposition is driven by the appearance data class, so a
     *  full appearance push covers any subset of keys at no extra cost. */
    fun invalidateAllKeys() {
        pushAppearance()
    }

    /**
     * Recomputes the CHARACTERS layout on every window show. Settings the
     * layout reads with no observer of their own — the globe-key toggle
     * (`prefs.isGlobeKeyEnabled`, written by both settings surfaces) — only
     * reach the keys through this reload.
     */
    fun reloadCharacters() {
        uiCoordinator.reloadCharacters()
    }

    override fun onInputModeChanged(newInputMode: String) {
        if (logger.isDebugEnabled) logger.i(TAG, "onInputModeChanged($newInputMode)")

        // ComposingManager reads inputMode + pojMarkerOptions per dispatch
        // via EngineSettingsProvider.current (live read) — no direct
        // field mutation needed.

        // Drop any in-flight Continuous state BEFORE the layout reload kicks
        // off the autocomplete-service rebuild. TL/POJ/TPS each use distinct
        // `Phase::Continuous { raw }` byte conventions; leftover pending bytes
        // would mis-align consumed-span offsets when the next FetchAtPos lands
        // in the new mode. `bumpGeneration` then forces the engine to silently
        // drop residual state at the FFI boundary on the next request.
        val ic = taigikeyboard.currentInputConnection
        if (ic != null) {
            getComposingManager()?.reset(ic)
        }
        taigikeyboard.clearSpaceMarks()
        getComposingManager()?.disarmAutoSpace()
        getComposingManager()?.bumpGeneration()
        // The strip was made for the mode just left; the reset above leaves its candidates up
        // (`DefaultComposingDelegate` ignores the engine's `ClearCandidates`). Unconditional: a
        // next-word strip outlives its composition, and a tap on it would still write its word.
        // CROSS-PLATFORM INVARIANT — mirrors iOS `KeyboardViewController.syncSettings()`.
        smartbarManager.clearCandidates()

        uiCoordinator.reloadCharacters(overrideInputMode = newInputMode)
    }

    /**
     * Re-fetches the Taigi candidates for the composition as it stands. The
     * Candidate Display picker is not a pure cell-rendering switch: the engine
     * collapses same-roman rows under Romanization Only (§44), so the list itself
     * changes; repainting the cached suggestions would keep the duplicates
     * on screen until the next keystroke. No-op when nothing is composing —
     * the coordinator would otherwise clear a prediction strip.
     */
    fun refetchCandidatesForDisplayModeChange() {
        if (composingManagerState.value?.isComposing() == true) {
            candidateCoordinator.updateTaigiCandidates()
        }
    }

    override fun onKeyboardLayoutTypeChanged(newLayoutType: String) {
        if (logger.isDebugEnabled) logger.i(TAG, "onKeyboardLayoutTypeChanged($newLayoutType)")

        uiCoordinator.reloadCharacters()
    }

    fun reloadCurrentLayout() {
        logger.i(TAG, "reloadCurrentLayout()")
        uiCoordinator.reloadCurrentLayout()
    }

    fun reloadAllLayoutsInBackground() {
        logger.i(TAG, "reloadAllLayoutsInBackground()")
        uiCoordinator.reloadAllLayoutsInBackground()
    }

    override fun onUpdateCursorAnchorInfo(cursorAnchorInfo: CursorAnchorInfo?) {
        cursorAnchorInfo ?: return
        capsStateManager.updateCapsState()
    }

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        val ic = taigikeyboard.currentInputConnection
        val tracker = taigikeyboard.autoSpaceTracker
        val manager = composingManagerState.value
        val shouldDisarm =
            manager?.isComposing() != true &&
                manager?.selfCommitInProgress != true &&
                tracker.shouldDisarmOnSelectionUpdate(
                    oldSelStart = oldSelStart,
                    newSelStart = newSelStart,
                    newSelEnd = newSelEnd,
                    candidatesStart = candidatesStart,
                    candidatesEnd = candidatesEnd,
                    ic = ic,
                )
        tracker.recordHostSelection(newSelStart, newSelEnd, candidatesStart)
        if (shouldDisarm) {
            taigikeyboard.clearSpaceMarks()
            manager?.disarmAutoSpace()
        }
        // A host "no composing region" report (`-1/-1`) must not re-insert
        // stale preedit at the new cursor (`composing-state-boundary.md`
        // §11.10; `INVARIANT_composing_external_region_clear_
        // discards_state`), but it may also be older than our own last write
        // — the manager reconciles against the host before discarding.
        manager?.onHostSelectionUpdate(candidatesStart, candidatesEnd, ic)
    }

    /** Forwarder kept for external callers — [SmartbarManager],
     *  [com.siansiansu.taigikeyboard.ime.media.MediaInputManager], and the
     *  [ImeKeyEventDispatcher] `onDispatchKeyPress` lambda. */
    fun sendKeyPress(keyData: KeyData) {
        when (keyData.code) {
            KeyCode.VIEW_GOOD_TAIGI -> showLetters(if (prefs.inputMode == "english") prefs.lastTaigiInputMode else prefs.inputMode)
            KeyCode.VIEW_ENGLISH -> showLetters("english")
            else -> keyHandler.sendKeyPress(keyData)
        }
    }

    /**
     * Switches to [inputMode] and shows its letters, for the GoodTaigi grid and the keys between it, English and the symbols. The
     * composition is the old script's: it is committed first, or the mode change would drop it.
     */
    internal fun showLetters(inputMode: String) {
        if (inputMode != prefs.inputMode) {
            val manager = getComposingManager()
            taigikeyboard.currentInputConnection?.let { manager?.commitComposition(it) }
            manager?.disarmAutoSpace()
            taigikeyboard.clearSpaceMarks()
            prefs.inputMode = inputMode
            // Applied here, as for a space flick, not once the stored mode is observed: the symbols stay up until then.
            // The ordinary rows come with the layout reload the mode change starts, as from the toolbar. A push or a
            // page turn before it would show the old script's rows, so from the symbols the page turns with it.
            if (!showsGoodTaigiGrid(prefs.goodTaigi, KeyboardMode.CHARACTERS, inputMode, isSplit = false)) {
                uiCoordinator.showCharactersAfterReload()
                taigikeyboard.applyInputModeChange(inputMode)
                return
            }
            taigikeyboard.applyInputModeChange(inputMode)
            // The keys learn the mode with this push; without it the page turns to the old script first.
            invalidateAllKeys()
        }
        keyHandler.sendKeyPress(KeyData(KeyCode.VIEW_CHARACTERS))
    }

    private fun switchInputModeForSpaceFlick() {
        performSpaceFlickSwitch(
            isOverlayOpen = !this::smartbarManager.isInitialized || smartbarManager.hasOpenOverlay(),
            isComposing = getComposingManager()?.isComposing() == true,
            commitCompositionWithoutSpace = ::commitCompositionForSpaceFlick,
            clearCandidates = { smartbarManager.clearCandidates() },
            currentInputMode = prefs.inputMode,
            lastTaigiInputMode = prefs.lastTaigiInputMode,
            setInputMode = { newMode ->
                prefs.inputMode = newMode
                taigikeyboard.applyInputModeChange(newMode)
            },
        )
    }

    private fun commitCompositionForSpaceFlick() {
        val manager = getComposingManager() ?: return
        if (!manager.isComposing()) return
        val ic = taigikeyboard.currentInputConnection ?: return
        taigikeyboard.beginInputEvent()
        try {
            ic.beginBatchEdit()
            try {
                manager.commitComposition(ic)
            } finally {
                ic.endBatchEdit()
            }
            manager.disarmAutoSpace()
            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
        } finally {
            taigikeyboard.finalizeInputEvent(manager, wasComposingAtEventStart = true)
        }
    }

    /** Republishes the latest appearance snapshot. Equality on the
     *  [com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardAppearance]
     *  data class collapses no-op refreshes (e.g., back-to-back
     *  `onWindowShown` + `invalidateAllKeys`) into a single
     *  [KeyboardUiState] value via [KeyboardUiCoordinator.publishAppearance],
     *  so downstream Compose recomposition only fires when visuals actually
     *  change. */
    private fun pushAppearance() {
        uiCoordinator.publishAppearance(appearanceResolver.snapshot())
    }
}
