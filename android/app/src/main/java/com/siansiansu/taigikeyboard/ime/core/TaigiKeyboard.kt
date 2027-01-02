// IME service entry point — owns the IME-scoped managers and routes key events to TextInputManager.

package com.siansiansu.taigikeyboard.ime.core

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.content.res.Resources
import android.media.AudioManager
import android.os.*
import android.view.ContextThemeWrapper
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.CursorAnchorInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.compose.runtime.Recomposer
import androidx.compose.ui.platform.AndroidUiDispatcher
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.ViewCompositionStrategy
import androidx.compose.ui.viewinterop.AndroidView
import com.siansiansu.taigikeyboard.BuildConfig
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.TaigiKeyboardApplication
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.i18n.DisplayLanguage
import com.siansiansu.taigikeyboard.i18n.StringResolver
import com.siansiansu.taigikeyboard.i18n.buildStringResolver
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.media.MediaInputManager
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.TextInputManager
import com.siansiansu.taigikeyboard.ime.text.candidates.spacesCandidateCommits
import com.siansiansu.taigikeyboard.ime.text.composing.AutoSpaceHostTracker
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.keyboard.VerticalFoldBounds
import com.siansiansu.taigikeyboard.ime.text.keyboard.observeVerticalFold
import com.siansiansu.taigikeyboard.ime.text.smartbar.SmartbarManager
import com.siansiansu.taigikeyboard.ime.theme.ThemeId
import com.siansiansu.taigikeyboard.ime.theme.ThemeSurface
import com.siansiansu.taigikeyboard.ime.theme.isKeyboardNightMode
import com.siansiansu.taigikeyboard.ime.theme.withNightModeOff
import com.siansiansu.taigikeyboard.settings.SettingsMainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

class TaigiKeyboard : LifecycleInputMethodService() {
    lateinit var prefs: PrefHelper
        private set

    lateinit var compositionRoot: CompositionRoot
        private set

    val context: Context
        get() = inputView?.context ?: this
    private var inputView: InputView? = null

    private var audioManager: AudioManager? = null
    private var keyPressVibrator: KeyPressVibrator? = null
    private val osHandler = Handler(Looper.getMainLooper())

    /**
     * IME-lifecycle coroutine scope cancelled in [onDestroy]. Exposed so
     * engine wrappers (e.g. [com.siansiansu.taigikeyboard.ime.text.nextword.NextWordController])
     * can launch work that must NOT outlive the input-method service.
     * Marked `internal` to keep the visibility narrow — do not leak the
     * scope outside the app module.
     */
    internal val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /**
     * Service-scoped Compose [Recomposer] that drives popup `ComposeView`
     * compositions hosted inside [android.widget.PopupWindow]. Set as the
     * `parentCompositionContext` on every popup ComposeView via
     * [com.siansiansu.taigikeyboard.ime.popup.KeyPopupManager], bypassing
     * Compose's default `WindowRecomposerFactory.LifecycleAware` lookup —
     * which fails on PopupWindow because `PopupDecorView` has no
     * `ViewTreeLifecycleOwner` tag set on it.
     *
     * Uses [AndroidUiDispatcher.CurrentThread] so the recomposer ships with
     * a [androidx.compose.runtime.MonotonicFrameClock] for animation /
     * frame-aware Compose APIs. Cancelled in [onDestroy] before the
     * service scope itself.
     */
    internal lateinit var popupRecomposer: Recomposer
        private set
    private var popupRecomposerJob: Job? = null

    /**
     * Tracks the engine's idle auto-space arm mirror, English-mode auto-space
     * arm (D13), and the expected post-write UTF-16 caret offset for
     * `onUpdateSelection` disarming (auto-space revamp D9–D10).
     */
    internal val autoSpaceTracker = AutoSpaceHostTracker()

    /**
     * Uptime of the plain space the previous event wrote, or null. Event-scoped
     * like the arm: any other key or candidate tap in between clears it, so
     * `Space → Backspace → Space` never reads as a double space.
     */
    private var plainSpaceUptimeMs: Long? = null
    private var plainSpaceUptimeAtEventStart: Long? = null
    private var plainSpaceWasOwnNbsp: Boolean = false
    private var plainSpaceWasOwnNbspAtEventStart: Boolean = false

    private var appliedInputMode: String? = null

    /** Consumes the auto-space arm and the plain-space mark for one user event — a key, or a candidate tap. */
    internal fun beginInputEvent() {
        autoSpaceTracker.beginInputEvent()
        plainSpaceUptimeAtEventStart = plainSpaceUptimeMs
        plainSpaceUptimeMs = null
        plainSpaceWasOwnNbspAtEventStart = plainSpaceWasOwnNbsp
        plainSpaceWasOwnNbsp = false
    }

    /**
     * Marks this event as a plain space press — either writing a literal space
     * or swallowing the first idle Space against an armed auto-space, so a
     * rapid second Space stays eligible for double-space-to-period.
     */
    internal fun notePlainSpace(wasOwnNbsp: Boolean = false) {
        plainSpaceUptimeMs = SystemClock.uptimeMillis()
        plainSpaceWasOwnNbsp = wasOwnNbsp
    }

    internal val wasPlainSpaceOwnNbsp: Boolean
        get() = plainSpaceWasOwnNbspAtEventStart

    /**
     * Milliseconds since the plain space press the event before this one wrote,
     * or null when that event wrote none. The engine owns the double-space window.
     *
     * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.millisSincePlainSpace`.
     */
    internal val millisSincePlainSpace: Long?
        get() = plainSpaceUptimeAtEventStart?.let { SystemClock.uptimeMillis() - it }

    internal fun applyEngineArm(
        nextArm: AutoSpaceArmKind,
        armedCaretOffset: Int? = null,
        sentinelIndex: Int? = null,
    ) {
        autoSpaceTracker.applyEngineArm(nextArm, armedCaretOffset, sentinelIndex)
    }

    internal fun armEnglishAutoSpace(
        armedCaretOffset: Int? = null,
        sentinelIndex: Int? = null,
    ) {
        autoSpaceTracker.armEnglishAutoSpace(armedCaretOffset, sentinelIndex)
    }

    /**
     * Hands the arm this event consumed on to the next, for a key that writes
     * nothing (`keepsAutoSpaceArm`): `Tâi-gí ` + ?123 + `…` → `Tâi-gí…`.
     * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.retainAutoSpaceArm`.
     */
    internal fun retainAutoSpaceArm() {
        autoSpaceTracker.retainAutoSpaceArm()
    }

    /**
     * Whether a candidate or prediction commit takes the engine's earned space:
     * Auto-Space or EFFECTIVE Annotate in Brackets, read live
     * ([spacesCandidateCommits]).
     */
    internal val isCandidateSpacingOn: Boolean
        get() = spacesCandidateCommits(prefs.isAutoSpaceEnabled, prefs.isOutputBothScripts)

    internal fun promoteAutoSpaceArmToComposition(
        caretMatchesArm: Boolean = true,
        caretVerified: Boolean = false,
    ) {
        autoSpaceTracker.promoteToComposition(caretMatchesArm, caretVerified)
    }

    /** Mirrors iOS `ActionHandler.performInputEvent`'s `defer` disarm check. */
    internal fun finalizeInputEvent(
        composingManager: ComposingManager?,
        wasComposingAtEventStart: Boolean = false,
    ) {
        val tracker = autoSpaceTracker
        if (composingManager?.isComposing() != true) {
            tracker.clearCompositionArm()
            if (wasComposingAtEventStart && !tracker.didUpdateEngineAutoSpaceInEvent) {
                // Composition exited without an explicit commit verdict (e.g. Backspace-abort
                // to Idle). Engine `abort_to_idle` clears space arms and preserves BareHanji.
                if (!tracker.engineBareHanjiArmed) {
                    tracker.clearEngineBareHanjiAndAnchor()
                }
            } else if ((tracker.wasEngineSpaceArmedAtEventStart || tracker.engineBareHanjiArmed) &&
                !tracker.engineSpaceArmed &&
                !tracker.didUpdateEngineAutoSpaceInEvent
            ) {
                composingManager?.disarmAutoSpace()
                tracker.clearEngineBareHanjiAndAnchor()
            }
        }
    }

    internal fun clearCompositionAutoSpaceArm() {
        autoSpaceTracker.clearCompositionArm()
    }

    /** Forgets any armed space and plain-space mark — a new editor's document is not ours to rewrite. */
    internal fun clearSpaceMarks() {
        autoSpaceTracker.clearAll()
        plainSpaceUptimeMs = null
        plainSpaceWasOwnNbsp = false
    }

    lateinit var textInputManager: TextInputManager
        private set
    lateinit var smartbarManager: SmartbarManager
        private set
    lateinit var mediaInputManager: MediaInputManager
        private set

    private val navbarManager = NavigationBarManager()

    private val _verticalFold = MutableStateFlow<VerticalFoldBounds?>(null)
    val verticalFold: StateFlow<VerticalFoldBounds?> = _verticalFold.asStateFlow()
    private var foldObserverJob: Job? = null
    private var lastGeometryConfig: Configuration? = null

    companion object {
        private const val TAG = "TaigiKeyboard"
        private const val IME_ID: String = "com.siansiansu.taigikeyboard/.ime.core.TaigiKeyboard"

        fun checkIfImeIsEnabled(context: Context): Boolean {
            val logger = CompositionRoot.shared(context).logger
            // Use InputMethodManager API instead of Settings.Secure for Android 14+ compatibility
            val inputMethodManager = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            if (inputMethodManager == null) {
                logger.e(TAG, "InputMethodManager is null")
                return false
            }

            val enabledInputMethods = inputMethodManager.enabledInputMethodList
            val isEnabled = enabledInputMethods.any { it.id == IME_ID }

            if (logger.isDebugEnabled) {
                val imeIds = enabledInputMethods.joinToString(":") { it.id }
                logger.i(TAG, "List of enabled IMEs: $imeIds")
                logger.i(TAG, "Is $IME_ID enabled: $isEnabled")
            }

            return isEnabled
        }
    }

    override fun onCreate() {
        if (BuildConfig.DEBUG) {
            StrictMode.setThreadPolicy(
                StrictMode.ThreadPolicy
                    .Builder()
                    .detectDiskReads()
                    .detectDiskWrites()
                    .detectNetwork() // or .detectAll() for all detectable problems
                    .penaltyLog()
                    .build(),
            )
            StrictMode.setVmPolicy(
                StrictMode.VmPolicy
                    .Builder()
                    .detectLeakedSqlLiteObjects()
                    .detectLeakedClosableObjects()
                    .penaltyLog()
                    .penaltyDeath()
                    .build(),
            )
        }

        audioManager = getSystemService(Context.AUDIO_SERVICE) as AudioManager

        // Read prefs + service graph from the Application. Warmup + DataStore
        // migration + custom-dict seed have already been launched by
        // `TaigiKeyboardApplication.onCreate` (per audit §A7 warmup relocation).
        // Prefs migration stays fire-and-forget async — same race profile as
        // the prior `serviceScope.launch { migrateFromSharedPreferences }`,
        // so no observable-behavior change on first-launch reads below.
        val app = application as TaigiKeyboardApplication
        prefs = app.prefs
        compositionRoot = app.compositionRoot
        keyPressVibrator = KeyPressVibrator(this, prefs)

        compositionRoot.logger.i(TAG, "onCreate()")

        // Construct the IME manager graph directly (A7: no more `getInstance()`
        // cycle). Order matters — SmartbarManager ctor needs TextInputManager;
        // TextInputManager reaches SmartbarManager lazily via a `lateinit` set
        // right after SmartbarManager is built.
        textInputManager = TextInputManager(this, prefs)
        smartbarManager = SmartbarManager(this, prefs, compositionRoot, textInputManager)
        textInputManager.smartbarManager = smartbarManager
        mediaInputManager = MediaInputManager(this)

        // Observe inputMode changes and reload keyboard layout
        serviceScope.launch {
            prefs.observeInputMode().collect { newInputMode ->
                if (prefs.isInputModePending && newInputMode != prefs.inputMode) return@collect
                compositionRoot.logger.debug(TAG) { "InputMode changed to: $newInputMode" }
                applyInputModeChange(newInputMode)
            }
        }

        // Observe the stored layout and the custom layout on it (whose keys are baked into the letter
        // layout: picking one, editing the active one, a TPS suspend / resume or a delete) and reload
        // the keyboard layout once per change (no composition reset).
        serviceScope.launch {
            prefs.observeLetterLayout().collect { (newLayoutType, customLayout) ->
                compositionRoot.logger.debug(TAG) { "KeyboardLayoutType changed to: $newLayoutType (custom=${customLayout?.id})" }
                onKeyboardLayoutTypeChanged(newLayoutType)
            }
        }

        // Observe Candidate Display changes from either writer (host picker / in-keyboard
        // overlay): re-render the strip + overlay, reload the cached layouts (the
        // 文/A key is dropped under Hanji with Romanization / Romanization Only) and re-fetch the open list.
        serviceScope.launch {
            prefs.observeCandidateDisplayMode().collect {
                smartbarManager.onCandidateDisplayModeChanged()
            }
        }

        // Observe display-language changes and refresh the legacy View smartbar /
        // media-input a11y labels. Compose overlays follow the picker via
        // ProvideDisplayLanguage; the non-Compose buttons need this imperative
        // push because the input view is reused across show() (a one-time
        // inflation set would go stale on live-switch). Build the resolver from
        // the flow tag so it reflects the just-selected language.
        serviceScope.launch {
            prefs.observeDisplayLanguage().collect { tag ->
                val resolver = displayLanguageResolver(tag)
                inputView?.applyAccessibilityStrings(resolver)
                smartbarManager.refreshKeyboardButton(resolver)
            }
        }

        // A theme switch while the input view exists (e.g. the keyboard is up during a pick):
        // flip between the forced-light and system render modes right away. Before the first
        // input view, onCreateInputView syncs instead.
        serviceScope.launch {
            prefs.observeSelectedThemeId().collect {
                if (inputView != null && syncForcedLight()) rebuildInputView()
            }
        }

        setTheme(R.style.KeyboardTheme)

        super.onCreate()
        lastGeometryConfig = Configuration(super.getResources().configuration)

        // Bootstrap the popup Recomposer before any popup ComposeView is
        // created. KeyPopupManager is constructed eagerly inside
        // [TextInputManager], so this must be ready before the manager
        // installs popup view-tree owners on first show().
        val popupRecomposerContext = AndroidUiDispatcher.CurrentThread
        popupRecomposer = Recomposer(popupRecomposerContext)
        popupRecomposerJob = serviceScope.launch(
            popupRecomposerContext,
            start = CoroutineStart.UNDISPATCHED,
        ) {
            popupRecomposer.runRecomposeAndApplyChanges()
        }

        textInputManager.onCreate()
        mediaInputManager.onCreate()
    }

    /**
     * Light-configured resources + theme while a user theme is active, else null (system
     * appearance). A user theme is a light theme (USER 2026-09-26): no keyboard color may follow
     * night mode, so every `?attr`, night-qualified resource, `getColorFromAttr(ime|view.context)`
     * and [isKeyboardNightMode] read resolves the light values through [getResources] / [getTheme].
     */
    private var forcedLightContext: Context? = null

    override fun getResources(): Resources = forcedLightContext?.resources ?: super.getResources()

    override fun getTheme(): Resources.Theme = forcedLightContext?.theme ?: super.getTheme()

    private fun lightContext(config: Configuration): Context = ContextThemeWrapper(createConfigurationContext(config.withNightModeOff()), R.style.KeyboardTheme)

    /** Syncs [forcedLightContext] with the selected theme; true when the render mode flipped. */
    private fun syncForcedLight(): Boolean {
        val wantsLight = ThemeId.isUserTheme(prefs.selectedThemeId)
        if (wantsLight == (forcedLightContext != null)) return false
        forcedLightContext = if (wantsLight) lightContext(super.getResources().configuration) else null
        return true
    }

    // Last applied theme surface, so an input-view rebuild re-tints the navigation bar with it
    // instead of flashing the night-mode tint until the next theme apply.
    private var navigationBarSurface: ThemeSurface? = null

    /** Re-tints the navigation-bar icons for the applied theme surface (null = follow night mode). */
    fun updateNavigationBar(surface: ThemeSurface?) {
        navigationBarSurface = surface
        getWindow().getWindow()?.let { navbarManager.updateNavigationBar(it, this, surface) }
    }

    /** Rebuilds the input view for the current render mode (night flip or forced-light flip). */
    private fun rebuildInputView() {
        // Navigation bar color must update before the input view is rebuilt.
        getWindow().getWindow()?.let { navbarManager.updateNavigationBar(it, this, navigationBarSurface) }
        onCreateInputView()?.let { setInputView(it) }
    }

    /**
     * Never fullscreen. The framework's landscape extract mode put a transparent, unthemed
     * extract editor over the status bar and the app (the keyboard window paints no extract
     * area). The keyboard docks below the app's own field in every orientation, as AOSP
     * LatinIME (`config_use_fullscreen_mode` false) and Trime (`references/trime`) do.
     */
    override fun onEvaluateFullscreenMode(): Boolean = false

    @SuppressLint("InflateParams")
    override fun onCreateInputView(): View? {
        compositionRoot.logger.i(TAG, "onCreateInputView()")

        syncForcedLight()
        baseContext.setTheme(R.style.KeyboardTheme)

        // Assign before manager.onCreateInputView() — managers read `inputView` directly.
        val view = layoutInflater.inflate(R.layout.taigikeyboard, null) as InputView
        inputView = view

        // Bottom inset padding for the keyboard body now lives declaratively
        // inside `KeyboardImeRoot` via `WindowInsets.navigationBars` (Phase D
        // §1b parity-correction); media_input still owns its own padding via
        // `InputView.onApplyWindowInsets`.
        installViewTreeOwners()

        textInputManager.onCreateInputView()
        mediaInputManager.onCreateInputView()

        // InputMethodService needs getWindow().getWindow() to reach the real Window.
        getWindow().getWindow()?.let { navbarManager.updateNavigationBar(it, this, navigationBarSurface) }

        // Compose host shell — inner subtrees migrate to native Compose
        // incrementally while the legacy InputView remains the keyboard body.
        return ComposeView(this).apply {
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )
            // `onConfigurationChanged` calls `setInputView` again, detaching this
            // host. Dispose on detach (not on lifecycle destroy) so an old
            // composition does not linger until the IME service ends.
            setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnDetachedFromWindow)
            setContent {
                AndroidView(factory = { view })
            }
        }
    }

    fun registerInputView(inputView: InputView) {
        compositionRoot.logger.i(TAG, "registerInputView(inputView)")

        this.inputView = inputView

        // Apply a11y labels for the current display language on attach. The
        // observeDisplayLanguage collector emits the current tag on collection
        // start, but that first emission can land while inputView is still null,
        // and the Flow is not a replayed StateFlow — a freshly-inflated smartbar
        // (first show / config change) is never re-served, so it needs this seed.
        inputView.applyAccessibilityStrings(displayLanguageResolver())

        textInputManager.onRegisterInputView(inputView)
        mediaInputManager.onRegisterInputView(inputView)

        foldObserverJob?.cancel()
        foldObserverJob =
            serviceScope.launch {
                observeVerticalFold(this@TaigiKeyboard, compositionRoot.logger).collect { fold ->
                    val changed = _verticalFold.value != fold
                    _verticalFold.value = fold
                    if (changed) smartbarManager.onSplitEligibilityMaybeChanged()
                }
            }
    }

    /** Builds a [StringResolver] for the display-language [tag] (defaults to the persisted selection). */
    private fun displayLanguageResolver(tag: String = prefs.displayLanguageTag): StringResolver = buildStringResolver(this, DisplayLanguage.fromTag(tag))

    override fun onDestroy() {
        compositionRoot.logger.i(TAG, "onDestroy()")

        if (::popupRecomposer.isInitialized) {
            popupRecomposer.cancel()
        }
        popupRecomposerJob?.cancel()
        serviceScope.cancel()
        osHandler.removeCallbacksAndMessages(null)

        super.onDestroy()
        textInputManager.onDestroy()
        mediaInputManager.onDestroy()
    }

    override fun onStartInputView(
        info: EditorInfo?,
        restarting: Boolean,
    ) {
        currentInputConnection?.requestCursorUpdates(InputConnection.CURSOR_UPDATE_MONITOR)

        // A theme picked in settings while the IME was alive: switch between the forced-light
        // and system render modes before this input shows.
        if (syncForcedLight()) rebuildInputView()

        super.onStartInputView(info, restarting)
        clearSpaceMarks()
        textInputManager.onStartInputView(info, restarting)
        mediaInputManager.onStartInputView(info, restarting)
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        currentInputConnection?.requestCursorUpdates(0)

        super.onFinishInputView(finishingInput)
        textInputManager.onFinishInputView(finishingInput)
        mediaInputManager.onFinishInputView(finishingInput)
    }

    override fun onWindowShown() {
        compositionRoot.logger.i(TAG, "onWindowShown()")

        textInputManager.reloadCharacters()
        setActiveInput(R.id.text_input)

        super.onWindowShown()
        textInputManager.onWindowShown()
        mediaInputManager.onWindowShown()
    }

    override fun onWindowHidden() {
        compositionRoot.logger.i(TAG, "onWindowHidden()")

        super.onWindowHidden()
        textInputManager.onWindowHidden()
        mediaInputManager.onWindowHidden()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        // Compare against the real configuration: the forced-light resources never change uiMode.
        val uiModeChanged = (newConfig.diff(super.getResources().configuration) and Configuration.UI_MODE_NIGHT_MASK) != 0
        val prevGeometry = lastGeometryConfig
        val geometryChanged =
            prevGeometry != null &&
                (
                    prevGeometry.screenWidthDp != newConfig.screenWidthDp ||
                        prevGeometry.screenHeightDp != newConfig.screenHeightDp ||
                        prevGeometry.smallestScreenWidthDp != newConfig.smallestScreenWidthDp ||
                        prevGeometry.orientation != newConfig.orientation
                )
        lastGeometryConfig = Configuration(newConfig)
        // Keep the forced-light resources in step with every other config axis (density, locale, …).
        if (forcedLightContext != null) forcedLightContext = lightContext(newConfig)
        // Handle theme change when system dark mode changes. Under a user theme the rebuild is
        // visually a no-op but re-seeds every Compose LocalConfiguration from the light resources
        // (the window's config dispatch pushes the real night uiMode into existing ComposeViews).
        if (uiModeChanged) rebuildInputView()

        super.onConfigurationChanged(newConfig)
        if (geometryChanged && ::smartbarManager.isInitialized) {
            smartbarManager.onSplitEligibilityMaybeChanged()
        }
        textInputManager.onConfigurationChanged(newConfig)
        mediaInputManager.onConfigurationChanged(newConfig)
    }

    override fun onUpdateCursorAnchorInfo(cursorAnchorInfo: CursorAnchorInfo?) {
        super.onUpdateCursorAnchorInfo(cursorAnchorInfo)
        textInputManager.onUpdateCursorAnchorInfo(cursorAnchorInfo)
        mediaInputManager.onUpdateCursorAnchorInfo(cursorAnchorInfo)
    }

    override fun onUpdateSelection(
        oldSelStart: Int,
        oldSelEnd: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
    ) {
        super.onUpdateSelection(
            oldSelStart,
            oldSelEnd,
            newSelStart,
            newSelEnd,
            candidatesStart,
            candidatesEnd,
        )
        textInputManager.onUpdateSelection(
            oldSelStart,
            oldSelEnd,
            newSelStart,
            newSelEnd,
            candidatesStart,
            candidatesEnd,
        )
        mediaInputManager.onUpdateSelection(
            oldSelStart,
            oldSelEnd,
            newSelStart,
            newSelEnd,
            candidatesStart,
            candidatesEnd,
        )
    }

    /**
     * Makes a key press vibration via [KeyPressVibrator] (direct Vibrator, so
     * the app toggle — not the OS touch-haptic setting — decides). Shared by
     * the text-input keyboard body (through
     * [com.siansiansu.taigikeyboard.ime.text.keyboard.ImeKeyEventDispatcher])
     * and the view-based media input (`MediaInputManager` bottom buttons).
     */
    fun keyPressVibrate() {
        keyPressVibrator?.vibrate()
    }

    /**
     * Makes a key press sound.
     * Uses playSoundEffect which automatically respects system settings.
     */
    fun keyPressSound(
        keyData: KeyData? = null,
        grid: Boolean = false,
    ) {
        if (!prefs.isSoundFeedbackEnabled) return
        val effect =
            when (keyData?.code) {
                KeyCode.SPACE -> AudioManager.FX_KEYPRESS_SPACEBAR
                KeyCode.DELETE -> AudioManager.FX_KEYPRESS_DELETE
                KeyCode.ENTER -> AudioManager.FX_KEYPRESS_RETURN
                else -> AudioManager.FX_KEYPRESS_STANDARD
            }
        if (grid &&
            android.provider.Settings.System
                .getInt(contentResolver, android.provider.Settings.System.SOUND_EFFECTS_ENABLED, 1) != 0
        ) {
            audioManager?.playSoundEffect(effect, 0.7f)
        } else {
            audioManager?.playSoundEffect(effect)
        }
    }

    /**
     * Hides the IME and launches [SettingsMainActivity].
     */
    fun launchSettings() {
        requestHideSelf(0)
        val intent = Intent(this, SettingsMainActivity::class.java)
        intent.flags = Intent.FLAG_ACTIVITY_NEW_TASK or
            Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED or
            Intent.FLAG_ACTIVITY_CLEAR_TOP
        startActivity(intent)
    }

    fun switchToNextInputMethod() {
        try {
            // false = also switch to other apps' input methods, not only this app's.
            switchToNextInputMethod(false)
        } catch (e: Exception) {
            compositionRoot.logger.e(TAG, "Failed to switch to next input method", e)
        }
    }

    internal fun applyInputModeChange(newInputMode: String) {
        if (appliedInputMode == newInputMode) return
        appliedInputMode = newInputMode
        // Refresh smartbar caches and mode buttons before TextInputManager reloads characters.
        smartbarManager.onInputModeChanged(newInputMode)
        textInputManager.onInputModeChanged(newInputMode)
        mediaInputManager.onInputModeChanged(newInputMode)
    }

    private fun onKeyboardLayoutTypeChanged(newLayoutType: String) {
        textInputManager.onKeyboardLayoutTypeChanged(newLayoutType)
        mediaInputManager.onKeyboardLayoutTypeChanged(newLayoutType)
    }

    fun setActiveInput(type: Int) {
        val flipper = inputView?.mainViewFlipper ?: return
        val target = when (type) {
            R.id.text_input -> textInputManager.textViewGroup
            R.id.media_input -> mediaInputManager.mediaViewGroup
            else -> return
        }
        // `indexOfChild` returns -1 when the lookup view is null or not in
        // the flipper. Without this clamp, `ViewAnimator.setDisplayedChild(-1)`
        // wraps to `childCount - 1` and silently flips to the wrong tab —
        // the historical "emoji keyboard on first install" symptom.
        val index = (target?.let { flipper.indexOfChild(it) } ?: -1).coerceAtLeast(0)
        flipper.displayedChild = index
    }

    interface EventListener {
        fun onCreate() {}

        fun onCreateInputView() {}

        fun onRegisterInputView(inputView: InputView) {}

        fun onDestroy() {}

        fun onStartInputView(
            info: EditorInfo?,
            restarting: Boolean,
        ) {}

        fun onFinishInputView(finishingInput: Boolean) {}

        fun onWindowShown() {}

        fun onWindowHidden() {}

        fun onConfigurationChanged(newConfig: Configuration) {}

        fun onUpdateCursorAnchorInfo(cursorAnchorInfo: CursorAnchorInfo?) {}

        fun onUpdateSelection(
            oldSelStart: Int,
            oldSelEnd: Int,
            newSelStart: Int,
            newSelEnd: Int,
            candidatesStart: Int,
            candidatesEnd: Int,
        ) {}

        fun onInputModeChanged(newInputMode: String) {}

        fun onKeyboardLayoutTypeChanged(newLayoutType: String) {}
    }
}
