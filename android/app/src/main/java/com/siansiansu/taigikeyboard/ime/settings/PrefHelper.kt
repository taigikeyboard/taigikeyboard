// PrefHelper — single live-read entry for IME settings; implements both EngineSettings and
// EngineSettingsProvider over androidx.datastore.preferences. Cache + collector are process-wide companion
// state: after Application.onCreate calls warmUp(), later ctors share the warmed cache and never hit the
// Main-thread runBlocking fallback. Engine side always live-reads, never snapshots (mirrors iOS SharedSettings).

package com.siansiansu.taigikeyboard.ime.settings

import android.content.Context
import android.content.SharedPreferences
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.preference.PreferenceManager
import com.siansiansu.taigikeyboard.i18n.DisplayLanguage
import com.siansiansu.taigikeyboard.i18n.buildStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.ime.core.CompositionRoot
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.theme.LegacyAppearance
import com.siansiansu.taigikeyboard.ime.theme.ThemeAppearance
import com.siansiansu.taigikeyboard.ime.theme.ThemeId
import com.siansiansu.taigikeyboard.ime.theme.ThemeResolver
import com.siansiansu.taigikeyboard.ime.theme.UserTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.retryWhen
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlin.properties.ReadWriteProperty
import kotlin.reflect.KProperty

class PrefHelper(
    private val context: Context,
) : EngineSettings,
    EngineSettingsProvider {
    companion object {
        private const val TAG = "PrefHelper"

        // The DataStore backend at `Context.preferencesDataStore` is already a
        // process-wide singleton, so multiple `PrefHelper(ctx)` instances all
        // read the same persistent store. We mirror that by hoisting the
        // in-memory cache + pending-write overlay + collector launch into the
        // companion. Result: Application.onCreate calls `prefs.warmUp()` once,
        // and every later ctor (Settings activities, dictionary ViewModels)
        // sees the already-populated cache — the `cached()` runBlocking
        // fallback never fires on the Main thread in production.

        @Volatile
        private var cachedPrefs: Preferences? = null

        // Pending-keys guard: tracks keys written to cache but not yet confirmed by DataStore.
        // Prevents the collector from reverting local writes with stale DataStore snapshots.
        private val lock = Any()
        private val pendingKeys = mutableMapOf<Preferences.Key<*>, Any?>()

        // Guards warmUp() — synchronous monitor (not AtomicBoolean) so the
        // initial DataStore read completes before any other caller observes
        // `collectorStarted = true`. Without this gate, a second caller could
        // see "warmed" while `cachedPrefs` is still null and fall through to
        // the Main-thread runBlocking fallback.
        private val warmUpLock = Any()
        private var collectorStarted = false

        // SupervisorJob: one child failure (e.g. an unexpected DataStore I/O
        // error in the collector) does not cancel the whole scope, so write
        // launches keep working even if the read collector dies.
        private val scope = CoroutineScope(Dispatchers.IO + SupervisorJob())

        // Collector retry budget: surface DataStore I/O failures via the
        // injected `LoggerBackend.e` on each attempt, give up after this many
        // consecutive failures so the log does not spam forever on a
        // permanently-broken DataStore.
        private const val MAX_COLLECTOR_RETRIES = 3L
        private const val COLLECTOR_RETRY_DELAY_MS = 1_000L

        const val DEFAULT_FONT_TYPE = "openHuninn"

        // Theme defaults (v3.6.2) — "default" = the factory appearance; empty user-theme list
        const val DEFAULT_SELECTED_THEME_ID = ThemeId.DEFAULT
        const val DEFAULT_USER_THEMES = "[]"
        const val DEFAULT_USER_LAYOUTS = "[]"
        private const val DEFAULT_KEYBOARD_LAYOUT_TYPE = "phahTaigi"
    }

    // Always resolve via the application context: `Context.preferencesDataStore`
    // returns the same process-wide singleton DataStore regardless of receiver,
    // but using `applicationContext` here removes any risk of a non-Application
    // first-warm-up path capturing an Activity context indirectly.
    private val dataStore = context.applicationContext.preferencesDataStore

    /**
     * Property delegate: a `var foo: T by preference(KEY, default)` desugars to
     * a `get()` that calls [cached] (so the live-read contract holds — each
     * access re-reads the cached snapshot) and a `set()` that calls
     * [updateCacheAndPersist]. Replaces ~5 lines of boilerplate per property
     * with a 1-line declaration.
     *
     * Pattern-C properties ([inputMode], [keyboardLayoutType]) keep
     * hand-written setters because they cascade across keys (TPS state
     * machine).
     */
    private inner class PreferenceProperty<T>(
        private val key: Preferences.Key<T>,
        private val default: T,
    ) : ReadWriteProperty<PrefHelper, T> {
        override fun getValue(
            thisRef: PrefHelper,
            property: KProperty<*>,
        ): T = cached(key, default)

        override fun setValue(
            thisRef: PrefHelper,
            property: KProperty<*>,
            value: T,
        ) {
            updateCacheAndPersist(key, value)
        }
    }

    private fun <T> preference(
        key: Preferences.Key<T>,
        default: T,
    ): PreferenceProperty<T> = PreferenceProperty(key, default)

    /**
     * Load all preferences into the process-wide cache with a single DataStore read,
     * and start the collector that keeps the cache in sync.
     *
     * Idempotent: only the first caller does the synchronous read + launches the
     * collector; subsequent callers return immediately AFTER the cache is populated
     * (the synchronized block makes the initial load happen-before any other thread
     * observes `collectorStarted = true`).
     *
     * Called by `TaigiKeyboardApplication.onCreate()` once at process start.
     */
    fun warmUp() {
        synchronized(warmUpLock) {
            if (collectorStarted) return
            // Localize the DataStore reference into the launched lambda so the
            // process-lifetime collector does not retain `this` (the PrefHelper
            // instance) beyond the warm-up call. The logger is captured the
            // same way — the backend is process-wide and stateless, so this
            // does NOT re-leak `this` via `context`.
            val ds = dataStore
            val logger = CompositionRoot.shared(context).logger
            cachedPrefs = runBlocking { ds.data.first() }
            scope.launch {
                ds.data
                    .retryWhen { cause, attempt ->
                        // Process-wide collector: surface the failure, then retry
                        // with backoff. After MAX_COLLECTOR_RETRIES exhausted,
                        // give up and clear `collectorStarted` so a future
                        // `warmUp()` can re-arm. Cache stays populated with the
                        // last-good snapshot until then.
                        logger.e(TAG, "DataStore collector failed (attempt=${attempt + 1})", cause)
                        if (attempt >= MAX_COLLECTOR_RETRIES) {
                            synchronized(warmUpLock) { collectorStarted = false }
                            false
                        } else {
                            delay(COLLECTOR_RETRY_DELAY_MS)
                            true
                        }
                    }.collect { prefs ->
                        synchronized(lock) {
                            if (pendingKeys.isEmpty()) {
                                // Fast path: no pending writes, accept DataStore snapshot as-is
                                cachedPrefs = prefs
                            } else {
                                // Merge: start from DataStore snapshot, overlay pending values
                                val mutable = prefs.toMutablePreferences()
                                for ((key, value) in pendingKeys) {
                                    @Suppress("UNCHECKED_CAST")
                                    if (value != null) {
                                        (mutable as MutablePreferences)[key as Preferences.Key<Any>] = value
                                    }
                                }
                                // Prune pending keys that DataStore has caught up to
                                val iter = pendingKeys.iterator()
                                while (iter.hasNext()) {
                                    val (key, pendingValue) = iter.next()
                                    if (prefs[key] == pendingValue) {
                                        iter.remove()
                                    }
                                }
                                cachedPrefs = mutable.toPreferences()
                            }
                        }
                    }
            }
            collectorStarted = true
        }
    }

    private fun <T> updateCacheAndPersist(
        key: Preferences.Key<T>,
        value: T,
    ) {
        synchronized(lock) {
            pendingKeys[key] = value
            cachedPrefs?.toMutablePreferences()?.let { mutable ->
                mutable[key] = value
                cachedPrefs = mutable.toPreferences()
            }
        }
        scope.launch {
            dataStore.edit { prefs ->
                prefs[key] = value
            }
        }
    }

    /**
     * Atomically applies a multi-key write plan: updates the cache + pending
     * overlay synchronously, then persists the entire batch in a single
     * DataStore transaction.
     *
     * Used by Pattern-C state-machine methods ([applyInputMode] /
     * [applyKeyboardLayoutType]) that need to commit cascade writes
     * atomically — pre-refactor each cascade fired 2-3 separate
     * `dataStore.edit { }` calls, allowing partial-write race windows.
     */
    private fun updateCacheBatchAndPersist(
        updates: Map<Preferences.Key<*>, Any>,
        afterPersist: (suspend () -> Unit)? = null,
    ) {
        synchronized(lock) {
            for ((key, value) in updates) {
                pendingKeys[key] = value
            }
            cachedPrefs?.toMutablePreferences()?.let { mutable ->
                for ((key, value) in updates) {
                    @Suppress("UNCHECKED_CAST")
                    (mutable as MutablePreferences)[key as Preferences.Key<Any>] = value
                }
                cachedPrefs = mutable.toPreferences()
            }
        }
        scope.launch {
            dataStore.edit { prefs ->
                for ((key, value) in updates) {
                    @Suppress("UNCHECKED_CAST")
                    prefs[key as Preferences.Key<Any>] = value
                }
            }
            afterPersist?.invoke()
        }
    }

    // Drop every entry in the per-key overlay; intended for callers that wrote
    // DataStore directly (bypassing `updateCacheAndPersist`) and now need the
    // collector's next snapshot to install cleanly without stale per-key
    // masking. See [migrateFromSharedPreferences] / [resetToDefaults].
    private fun clearPendingOverlay() {
        synchronized(lock) { pendingKeys.clear() }
    }

    private fun <T> cached(
        key: Preferences.Key<T>,
        default: T,
    ): T {
        val snapshot = cachedPrefs
        return if (snapshot != null) {
            snapshot[key] ?: default
        } else {
            CompositionRoot.shared(context).logger.w(
                TAG,
                "cached() reached pre-warm fallback for key=${key.name}; check Application.onCreate ordering",
            )
            runBlocking { dataStore.data.map { it[key] ?: default }.first() }
        }
    }

    // Internal settings
    var launcherAliasRestored: Boolean by preference(PreferenceKeys.LAUNCHER_ALIAS_RESTORED, false)

    // Language settings
    //
    // Pattern-C: cross-key TPS state machine. Setter forwards to
    // [applyInputMode] which delegates the cascade plan to [TpsCascade] and
    // commits it in a single DataStore transaction. Cannot use the
    // `preference` delegate.
    override var inputMode: String
        get() = cached(PreferenceKeys.INPUT_MODE, "tl")
        set(value) = applyInputMode(value)

    // STORED script flags — the only read-write API (settings UI, 文/A toggle,
    // reset). Engine / commit readers use the EFFECTIVE derived overrides
    // `isHanjiFirst` / `isOutputBothScripts` below, which read `false`
    // under CandidateDisplayMode.ROMAN_ONLY (and `true` for the swap under
    // COMBINED) without touching storage, so leaving either mode restores the
    // user's choice; layout readers use `isFullWidthPunctuation`.
    // Hanji-first out of the box (USER 2026-09-18): hanji title, romanization
    // subtitle, commit writes the hanji. Same default on iOS, macOS, Windows.
    var storedIsHanjiFirst: Boolean by preference(PreferenceKeys.IS_HANJI_FIRST, true)

    var storedOutputBothScripts: Boolean by preference(PreferenceKeys.OUTPUT_BOTH_SCRIPTS, false)

    // Candidate cell rendering mode (Hanji–Romanization Pairing / Romanization Only / Hanji with Romanization). String-backed like
    // `inputMode`; unknown stored values coerce to SIDE_BY_SIDE.
    override var candidateDisplayMode: CandidateDisplayMode
        get() =
            CandidateDisplayMode.fromStorage(
                cached(PreferenceKeys.CANDIDATE_DISPLAY_MODE, CandidateDisplayMode.SIDE_BY_SIDE.storageValue),
            )
        set(value) = updateCacheAndPersist(PreferenceKeys.CANDIDATE_DISPLAY_MODE, value.storageValue)

    // One-handed mode: key area docked to one edge (OFF = full width). No reset entry needed —
    // `resetToDefaults` clears the store and an absent value reads OFF / DISMISS.
    var oneHandedMode: OneHandedMode
        get() = OneHandedMode.fromStorage(cached(PreferenceKeys.ONE_HANDED_MODE, OneHandedMode.OFF.storageValue))
        set(value) = updateCacheAndPersist(PreferenceKeys.ONE_HANDED_MODE, value.storageValue)

    // Most recent pick of the toolbar keyboard button's long-press callout; drives its icon + tap.
    var keyboardToolbarAction: KeyboardToolbarAction
        get() =
            KeyboardToolbarAction.fromStorage(
                cached(PreferenceKeys.KEYBOARD_TOOLBAR_ACTION, KeyboardToolbarAction.DISMISS.storageValue),
            )
        set(value) = updateCacheAndPersist(PreferenceKeys.KEYBOARD_TOOLBAR_ACTION, value.storageValue)

    // Split keyboard on unfolded foldables, tablets, and wide screens (>= 600dp); default on.
    var isSplitKeyboardEnabled: Boolean by preference(PreferenceKeys.SPLIT_KEYBOARD_ENABLED, true)

    // The GoodTaigi switches ([GridSettings]): enabled, hints, regional vowels, convert en, letter flicks, then
    // the later ones. The flick slots belong to the custom layouts below.
    var goodTaigi: String by preference(PreferenceKeys.GOOD_TAIGI, GoodTaigiLayoutSelection.DEFAULT_CONFIG)

    // Selects the built-in grid; its switches stay when changing between grid and linear layouts.
    fun selectGoodTaigi(script: String) {
        require(script in setOf("tl", "poj", "tps"))
        updateCacheBatchAndPersist(goodTaigiWrites(script, layoutId = ""))
    }

    private fun goodTaigiWrites(
        inputMode: String,
        layoutId: String,
    ): Map<Preferences.Key<*>, Any> =
        inputModeWrites(inputMode) +
            mapOf(Pair(PreferenceKeys.GOOD_TAIGI, "1" + goodTaigi.drop(1)), Pair(GoodTaigiLayoutSelection.idKey(inputMode), layoutId))

    private fun withoutGrid(writes: Map<Preferences.Key<*>, Any>): Map<Preferences.Key<*>, Any> {
        if (!GoodTaigiLayoutSelection.isGridOn(goodTaigi)) return writes
        return writes + Pair(PreferenceKeys.GOOD_TAIGI, "0" + goodTaigi.drop(1))
    }

    fun observeGoodTaigi(): Flow<String> =
        dataStore.data
            .map { it[PreferenceKeys.GOOD_TAIGI] ?: GoodTaigiLayoutSelection.DEFAULT_CONFIG }
            .distinctUntilChanged()

    // GoodTaigi custom layouts: a JSON list (iOS `user_goodtaigi_layouts.json`) and the selected ones' ids (""
    // while the built-in grid is selected). Mirrors iOS SharedSettings § GoodTaigi custom layouts.

    fun loadGoodTaigiLayouts(): List<GoodTaigiCustomLayout> = GoodTaigiCustomLayout.decodeList(cached(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiLayoutSelection.DEFAULT_LAYOUTS))

    fun observeGoodTaigiLayouts(): Flow<List<GoodTaigiCustomLayout>> =
        dataStore.data
            .map { it[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: GoodTaigiLayoutSelection.DEFAULT_LAYOUTS }
            .distinctUntilChanged()
            .map(GoodTaigiCustomLayout::decodeList)
            .flowOn(Dispatchers.Default)

    /** The custom layout the grid shows; null while it is the built-in one or another layout is selected. */
    val activeGoodTaigiLayout: GoodTaigiCustomLayout?
        get() = goodTaigiSource.active()

    private val goodTaigiSource: GoodTaigiLayoutSelection.Source
        get() =
            GoodTaigiLayoutSelection.Source(
                config = goodTaigi,
                layoutsJson = cached(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiLayoutSelection.DEFAULT_LAYOUTS),
                romanizationId = cached(PreferenceKeys.GOOD_TAIGI_LAYOUT_ID, ""),
                tpsId = cached(PreferenceKeys.TPS_GOOD_TAIGI_LAYOUT_ID, ""),
                inputMode = inputMode,
                lastTaigiInputMode = lastTaigiInputMode,
            )

    private fun observeGoodTaigiSource(): Flow<GoodTaigiLayoutSelection.Source> =
        dataStore.data
            .map { prefs ->
                GoodTaigiLayoutSelection.Source(
                    config = prefs[PreferenceKeys.GOOD_TAIGI] ?: GoodTaigiLayoutSelection.DEFAULT_CONFIG,
                    layoutsJson = prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: GoodTaigiLayoutSelection.DEFAULT_LAYOUTS,
                    romanizationId = prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID] ?: "",
                    tpsId = prefs[PreferenceKeys.TPS_GOOD_TAIGI_LAYOUT_ID] ?: "",
                    inputMode = prefs[PreferenceKeys.INPUT_MODE] ?: "tl",
                    lastTaigiInputMode = prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: "tl",
                )
            }.distinctUntilChanged()

    fun observeActiveGoodTaigiLayout(): Flow<GoodTaigiCustomLayout?> =
        observeGoodTaigiSource()
            .map { it.active() }
            .distinctUntilChanged()
            .flowOn(Dispatchers.Default)

    /** [GoodTaigiLayoutSelection.Source.gridConfig] now. */
    val goodTaigiGridConfig: String
        get() = goodTaigiSource.gridConfig()

    fun observeGoodTaigiGridConfig(): Flow<String> =
        observeGoodTaigiSource()
            .map { it.gridConfig() }
            .distinctUntilChanged()
            .flowOn(Dispatchers.Default)

    fun applyGoodTaigiLayout(layout: GoodTaigiCustomLayout) {
        updateCacheBatchAndPersist(applyWrites(layout))
    }

    private fun applyWrites(layout: GoodTaigiCustomLayout): Map<Preferences.Key<*>, Any> {
        val mode = GoodTaigiLayoutSelection.modeToApply(layout, inputMode, cached(PreferenceKeys.LAYOUT_SCRIPT_OWNER, ""), romanizationInputMode)
        return goodTaigiWrites(mode, layout.id)
    }

    /** Saves [layout] and applies it. False, writing nothing, when a new layout would pass the cap. */
    fun saveGoodTaigiLayout(layout: GoodTaigiCustomLayout): Boolean {
        val saved = GoodTaigiCustomLayout.upserted(loadGoodTaigiLayouts(), layout) ?: return false
        updateCacheBatchAndPersist(applyWrites(layout) + Pair(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiCustomLayout.encodeList(saved)))
        return true
    }

    /** Adds [layout] read from a shared link at the end, leaving the selection alone; false, writing nothing, at the cap. */
    fun importGoodTaigiLayout(layout: GoodTaigiCustomLayout): Boolean {
        val saved = GoodTaigiCustomLayout.upserted(loadGoodTaigiLayouts(), layout) ?: return false
        updateCacheAndPersist(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiCustomLayout.encodeList(saved))
        return true
    }

    /** Saves a copy of [layout] named [name] right after it, leaving the selection alone; no-op at the cap. */
    fun duplicateGoodTaigiLayout(
        layout: GoodTaigiCustomLayout,
        name: String,
    ) {
        val saved = GoodTaigiCustomLayout.upserted(loadGoodTaigiLayouts(), layout.duplicated(name), anchorId = layout.id) ?: return
        updateCacheAndPersist(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiCustomLayout.encodeList(saved))
    }

    /** Deletes the layout with [id]; deleting the selected one leaves the built-in grid selected. */
    fun deleteGoodTaigiLayout(id: String) {
        val writes =
            buildMap<Preferences.Key<*>, Any> {
                put(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS, GoodTaigiCustomLayout.encodeList(loadGoodTaigiLayouts().filterNot { it.id == id }))
                for (key in listOf(PreferenceKeys.GOOD_TAIGI_LAYOUT_ID, PreferenceKeys.TPS_GOOD_TAIGI_LAYOUT_ID)) {
                    if (cached(key, "") == id) put(key, "")
                }
            }
        updateCacheBatchAndPersist(writes)
    }

    // App UI display language tag (i18n). Default = system (Automatic) — fresh install follows device OS locale.
    var displayLanguageTag: String by preference(PreferenceKeys.DISPLAY_LANGUAGE, DisplayLanguage.DEFAULT_TAG)

    // §34/S22 — Show Typed Text First toggle. Default false (off; USER 2026-10-02).
    var literalRomanCandidateEnabled: Boolean by preference(PreferenceKeys.LITERAL_ROMAN_CANDIDATE, false)

    // Syllable Separator (§49), sent to the engine as stored: the engine exempts
    // the TPS layout itself (`AppConfig::rendered_syllable_joiner`). Unknown stored
    // values coerce to HYPHEN.
    override var syllableSeparator: SyllableSeparator
        get() =
            SyllableSeparator.fromStorage(
                cached(PreferenceKeys.SYLLABLE_SEPARATOR, SyllableSeparator.HYPHEN.storageValue),
            )
        set(value) = updateCacheAndPersist(PreferenceKeys.SYLLABLE_SEPARATOR, value.storageValue)

    override var isKhinsiannInHanjiEnabled: Boolean by preference(PreferenceKeys.KHINSIANN_IN_HANJI, false)

    override var isHanLoMixedEnabled: Boolean by preference(PreferenceKeys.HAN_LO_MIXED, false)

    // Taigi-specific settings
    var enableDoubleTapOO: Boolean by preference(PreferenceKeys.ENABLE_DOUBLE_TAP_OO, true)

    var enableDoubleTapNN: Boolean by preference(PreferenceKeys.ENABLE_DOUBLE_TAP_NN, true)

    // Nasal mark in POJ capitals (§53): the POJ nasal marker follows the case of the letters before
    // it (`SIÂᴺ`); off, always `ⁿ`. Reaches the engine through `pojMarkerOptions`
    // (inverted as `AppConfig.force_lowercase_nasal_marker`) and the case ops.
    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/SharedSettings.swift:isNasalMarkerUppercaseEnabled (ON).
    // Drift causes silent divergence (one platform writes ᴺ after a capital, the other ⁿ).
    var isNasalMarkerUppercaseEnabled: Boolean by preference(PreferenceKeys.NASAL_MARKER_UPPERCASE, true)

    var autoCapitalizationEnabled: Boolean by preference(PreferenceKeys.AUTO_CAPITALIZATION_ENABLED, true)

    override var isAutoSpaceEnabled: Boolean by preference(PreferenceKeys.AUTO_SPACE_ENABLED, false)

    override var isHanLoAutoSpaceEnabled: Boolean by preference(PreferenceKeys.HAN_LO_AUTO_SPACE_ENABLED, false)

    override var isHanLoInWordHyphenEnabled: Boolean by preference(PreferenceKeys.HAN_LO_IN_WORD_HYPHEN_ENABLED, false)

    var isToolbarAutoCollapse: Boolean by preference(PreferenceKeys.TOOLBAR_AUTO_COLLAPSE, true)

    var isGlobeKeyEnabled: Boolean by preference(PreferenceKeys.GLOBE_KEY_ENABLED, false)

    var isSoundFeedbackEnabled: Boolean by preference(PreferenceKeys.SOUND_FEEDBACK_ENABLED, true)

    var isVibrationFeedbackEnabled: Boolean by preference(PreferenceKeys.VIBRATION_FEEDBACK_ENABLED, true)

    var fontType: String by preference(PreferenceKeys.FONT_TYPE, DEFAULT_FONT_TYPE)

    // Layout id: phahTaigi, qwerty, moe1, moe2, tps.
    //
    // Pattern-C: cross-key TPS state machine. Setter forwards to
    // [applyKeyboardLayoutType]. See [TpsCascade] for asymmetry vs
    // [applyInputMode]. Cannot use the `preference` delegate.
    var keyboardLayoutType: String
        get() = cached(PreferenceKeys.KEYBOARD_LAYOUT_TYPE, DEFAULT_KEYBOARD_LAYOUT_TYPE)
        set(value) = applyKeyboardLayoutType(value)

    // Single definition of "TPS is active" — [TpsCascade] keeps the two prefs
    // in sync, but any transient divergence should read as TPS everywhere
    // (popup, candidate strip) instead of per-site copies of this OR.
    val isTpsLayout: Boolean
        get() = inputMode == "tps" || keyboardLayoutType == "tps"

    /** Whether 文/A could flip anything: not under Romanization Only (always half-width) or TPS (always full-width). */
    val isScriptToggleAvailable: Boolean
        get() = candidateDisplayMode.allowsSwapToggle && !isTpsLayout

    // Stores the inputMode before switching to TPS, so it can be restored when leaving TPS.
    //
    // Intentionally NOT a `var by preference(...)` delegate: writes route through the unified
    // batch in [updateCacheBatchAndPersist] (so the save + cascade + main value land in a single
    // DataStore transaction). Exposing a delegate setter would invite cascade-bypassing direct
    // writes that desync the in-memory cache from the persisted store.
    private val inputModeBeforeTps: String
        get() = cached(PreferenceKeys.INPUT_MODE_BEFORE_TPS, "tl")

    // The Taigi mode ("tl", "poj" or "tps") in use before English was entered, "tl" when it never was:
    // what the GoodTaigi grid's 台 key returns to. Written with the mode itself ([TpsCascade]).
    // CROSS-PLATFORM INVARIANT — mirrors iOS SharedSettings.lastTaigiInputMode.
    val lastTaigiInputMode: String
        get() = cached(PreferenceKeys.LAST_TAIGI_INPUT_MODE, "tl")

    // The input mode after selecting a non-TPS layout: the live mode, or — while the layout is
    // TPS — the mode [applyKeyboardLayoutType] restores on leaving it. Any mode, English included.
    // Mirrors iOS SharedSettings.romanizationInputMode.
    val romanizationInputMode: String
        get() = TpsCascade.inputModeAfterRomanizationLayout(keyboardLayoutType, inputMode, inputModeBeforeTps)

    // Stores the layout before switching to TPS, so it can be restored when leaving TPS.
    // Same delegate-free rationale as [inputModeBeforeTps] — written only via the unified batch.
    private val layoutBeforeTps: String
        get() = cached(PreferenceKeys.LAYOUT_BEFORE_TPS, "phahTaigi")

    /**
     * Writes [value] to `INPUT_MODE` and applies the TPS ↔ layout 1:1
     * cascade. Cascade plan computed by [TpsCascade.forInputMode]; the entire
     * plan is committed in a single DataStore transaction via
     * [updateCacheBatchAndPersist].
     *
     * - Entering `.tps`: saves the current `keyboardLayoutType` into
     *   `LAYOUT_BEFORE_TPS` (skipped if the layout is already `.tps`) and
     *   flips the layout to `.tps`.
     * - Leaving `.tps`: restores the layout from `LAYOUT_BEFORE_TPS`, but only
     *   when the live layout is still `.tps` — a manual layout change
     *   earlier in the same flow is preserved (GUARDED restore).
     * - Entering Tâi-lô or Pe̍h-ōe-jī from the other script swaps in that script's remembered
     *   layout ([LayoutScriptMemory]), after the TPS restore.
     *
     * Mirrors iOS `SharedSettings.setInputMode(_:)` (PR #319 / 1cd6cbfd).
     */
    private fun applyInputMode(value: String) {
        updateCacheBatchAndPersist(inputModeWrites(value))
    }

    // [applyInputMode]'s write plan: the TPS cascade, then the per-script layout memory against the
    // layout the cascade leaves showing.
    private fun inputModeWrites(value: String): Map<Preferences.Key<*>, Any> {
        val cascade =
            TpsCascade.forInputMode(
                newValue = value,
                oldValue = inputMode,
                currentLayout = keyboardLayoutType,
                layoutBeforeTps = layoutBeforeTps,
            )
        return cascade +
            LayoutScriptMemory.forInputMode(
                newMode = value,
                oldMode = inputMode,
                owner = cached(PreferenceKeys.LAYOUT_SCRIPT_OWNER, ""),
                liveLayout = cascade[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] as? String ?: keyboardLayoutType,
                liveCustomId = selectedCustomLayoutId,
                remembered = { cached(LayoutScriptMemory.selectionKey(it), "") },
                layouts = ::loadCustomLayouts,
            )
    }

    /**
     * Writes [value] to `KEYBOARD_LAYOUT_TYPE` and applies the TPS ↔ inputMode 1:1
     * cascade. Cascade plan computed by [TpsCascade.forKeyboardLayoutType];
     * committed in a single DataStore transaction.
     *
     * **Deliberate asymmetry vs [applyInputMode]:** leaving `.tps` on the
     * layout side **unconditionally** restores `INPUT_MODE` from
     * `INPUT_MODE_BEFORE_TPS` (no guard), whereas the input-side exit guards
     * on `keyboardLayoutType == "tps"` before restoring layout. Mirrors
     * HEAD~1 + iOS PR-1 byte-for-byte. Any future symmetrization belongs in
     * a separate slice — do NOT collapse the two sides during incidental
     * cleanup.
     */
    private fun applyKeyboardLayoutType(value: String) {
        // Choosing a layout (a built-in card, the keyboard picker) ends a custom selection.
        val writes =
            CustomLayoutSelection.forBuiltIn(
                TpsCascade.forKeyboardLayoutType(
                    newValue = value,
                    oldValue = keyboardLayoutType,
                    currentInputMode = inputMode,
                    inputModeBeforeTps = inputModeBeforeTps,
                ),
                oldLayout = keyboardLayoutType,
            )
        // Logger fires on the IO coroutine after the batch commits.
        // HEAD~1 fired the same log inside the `dataStore.edit { }` transform
        // (during persist); the new placement fires immediately after the
        // edit completes — observationally indistinguishable for a debug log.
        updateCacheBatchAndPersist(withoutGrid(writes)) {
            CompositionRoot.shared(context).logger.debug(TAG) { "[PREF] KeyboardLayoutType set to: $value" }
        }
    }

    /**
     * Writes [inputMode] and then [layout] (cascades included) in a single DataStore transaction
     * ([CustomLayoutSelection.forLayoutAfterMode]) — two setters would launch two commits in no
     * fixed order.
     */
    fun setKeyboardLayoutAndInputMode(
        layout: String,
        inputMode: String,
    ) {
        val writes =
            CustomLayoutSelection.forLayoutAfterMode(
                layout,
                inputModeWrites(inputMode),
                keyboardLayoutType,
                this.inputMode,
                inputModeBeforeTps,
            )
        updateCacheBatchAndPersist(withoutGrid(CustomLayoutSelection.forBuiltIn(writes, oldLayout = keyboardLayoutType)))
    }

    // Custom layouts: a JSON list (iOS `user_layouts.json`), the selected romanization one's id (""
    // while a built-in layout is selected) and the selected TPS one's. Selection =
    // `keyboardLayoutType` (the base) + the id of its slot; the input-mode TPS cascade keeps both, so
    // leaving TPS resumes the romanization layout. Mirrors iOS SharedSettings § Custom layouts.

    private val userLayouts: String
        get() = cached(PreferenceKeys.USER_LAYOUTS, DEFAULT_USER_LAYOUTS)

    private val selectedCustomLayoutId: String
        get() = cached(PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID, "")

    private val tpsCustomLayoutId: String
        get() = cached(PreferenceKeys.TPS_CUSTOM_LAYOUT_ID, "")

    // The last decoded list and the JSON it came from, so a layout compute never re-parses.
    @Volatile
    private var customLayoutsMemo: Pair<String, List<CustomLayout>>? = null

    /** The saved custom layouts the keyboard can show ([CustomLayout.decodeList]). */
    fun loadCustomLayouts(): List<CustomLayout> = decodeCustomLayouts(userLayouts)

    /** The custom layout the keyboard shows ([CustomLayout.active]); null while a built-in one is selected. */
    val activeCustomLayout: CustomLayout?
        get() = activeCustomLayoutIn(userLayouts, selectedCustomLayoutId, tpsCustomLayoutId, keyboardLayoutType)

    /**
     * Board labels of the keys the custom layout shown in [inputMode] ([CustomLayout.shown]) gives their
     * own long-press list ([CustomLayoutTables.customCalloutLabels]): their built-in hints hide and their
     * list shows as stored. Memoized per shown layout: read on every key-down and appearance push.
     */
    fun customCalloutLabels(inputMode: String): Set<String> {
        val layout = CustomLayout.shown(activeCustomLayout, inputMode, keyboardLayoutType) ?: return emptySet()
        calloutLabelsMemo?.let { (memoLayout, labels) -> if (memoLayout === layout) return labels }
        val labels = CompositionRoot.shared(context).customLayoutTables.customCalloutLabels(layout)
        calloutLabelsMemo = layout to labels
        return labels
    }

    // The last [customCalloutLabels] result and the decoded layout it came from (decodes are memoized, so identity holds).
    @Volatile
    private var calloutLabelsMemo: Pair<CustomLayout, Set<String>>? = null

    /** Selects [layout] ([CustomLayoutSelection.forApply]). */
    fun applyCustomLayout(layout: CustomLayout) {
        updateCacheBatchAndPersist(
            withoutGrid(CustomLayoutSelection.forApply(layout, modeWrites(layout), keyboardLayoutType, inputMode, inputModeBeforeTps)),
        )
    }

    /**
     * Saves [layout] and applies it ([CustomLayoutSelection.forSave]). False, writing nothing, when a
     * new layout would pass [CustomLayout.MAX_CUSTOM_LAYOUTS].
     */
    fun saveCustomLayout(layout: CustomLayout): Boolean {
        val writes =
            CustomLayoutSelection.forSave(
                loadCustomLayouts(),
                layout,
                modeWrites(layout),
                keyboardLayoutType,
                inputMode,
                inputModeBeforeTps,
            ) ?: return false
        updateCacheBatchAndPersist(withoutGrid(writes))
        return true
    }

    // Applying a custom layout enters its mode first ([CustomLayoutSelection.inputModeToApply]): TPS
    // for a TPS one, its script like a Tâi-lô / Pe̍h-ōe-jī card; a universal layout keeps the mode.
    private fun modeWrites(layout: CustomLayout): Map<Preferences.Key<*>, Any> = CustomLayoutSelection.inputModeToApply(layout)?.let(::inputModeWrites).orEmpty()

    /** Saves a copy of [layout] named [name] ([CustomLayoutSelection.forDuplicate]); no-op at the cap. */
    fun duplicateCustomLayout(
        layout: CustomLayout,
        name: String,
    ) {
        CustomLayoutSelection.forDuplicate(loadCustomLayouts(), layout, name)?.let(::updateCacheBatchAndPersist)
    }

    /** Adds [layout] read from a shared link ([CustomLayoutSelection.forImport]); false, writing nothing, at the cap. */
    fun importCustomLayout(layout: CustomLayout): Boolean {
        updateCacheBatchAndPersist(CustomLayoutSelection.forImport(loadCustomLayouts(), layout) ?: return false)
        return true
    }

    /** Deletes the layout with [id] ([CustomLayoutSelection.forDelete]). */
    fun deleteCustomLayout(id: String) {
        updateCacheBatchAndPersist(CustomLayoutSelection.forDelete(loadCustomLayouts(), id, selectedCustomLayoutId, tpsCustomLayoutId))
    }

    // No selection reads no list, so a user without custom layouts never parses the layout tables.
    private fun activeCustomLayoutIn(
        json: String,
        selectedId: String,
        tpsId: String,
        layoutType: String,
    ): CustomLayout? {
        if (selectedId.isEmpty() && tpsId.isEmpty()) return null
        return CustomLayout.active(decodeCustomLayouts(json), romanizationId = selectedId, tpsId = tpsId, layoutType = layoutType)
    }

    private fun decodeCustomLayouts(json: String): List<CustomLayout> {
        if (json == DEFAULT_USER_LAYOUTS) return emptyList()
        customLayoutsMemo?.let { (memoJson, layouts) -> if (memoJson == json) return layouts }
        val layouts = CustomLayout.decodeList(json, CompositionRoot.shared(context).customLayoutTables)
        customLayoutsMemo = json to layouts
        return layouts
    }

    // TPS settings
    var tpsOrMapsToER: Boolean by preference(PreferenceKeys.TPS_OR_MAPS_TO_ER, true)

    var customDictEnabled: Boolean by preference(PreferenceKeys.CUSTOM_DICT_ENABLED, true)

    // 教育部臺灣台語常用詞辭典 (kautian)
    var moeDictEnabled: Boolean by preference(PreferenceKeys.MOE_DICT_ENABLED, true)

    // 台語新詞辭庫 (taigitv)
    var newwordDictEnabled: Boolean by preference(PreferenceKeys.NEWWORD_DICT_ENABLED, true)

    // iTaigi 華台對照典 (itaigi)
    var itaigiDictEnabled: Boolean by preference(PreferenceKeys.ITAIGI_DICT_ENABLED, false)

    // 台灣植物名彙 (sitbut)
    var taiwanPlantDictEnabled: Boolean by preference(PreferenceKeys.SITBUT_DICT_ENABLED, false)

    // 台華線頂對照典 (taihoa)
    var taiHuaDictEnabled: Boolean by preference(PreferenceKeys.TAIHOA_DICT_ENABLED, false)

    // 台日大辭典 (taijit)
    var taiwanJapanDictEnabled: Boolean by preference(PreferenceKeys.TAIJIT_DICT_ENABLED, false)

    // 台語工藝詞庫 (kungge)
    var kunggeDictEnabled: Boolean by preference(PreferenceKeys.KUNGGE_DICT_ENABLED, true)

    // 學科術語辭典 (stti)
    var sttiDictEnabled: Boolean by preference(PreferenceKeys.STTI_DICT_ENABLED, true)

    // 腔口補充資料 (khpoo)
    var khpooDictEnabled: Boolean by preference(PreferenceKeys.KHPOO_DICT_ENABLED, true)

    // LKK漢羅合用建議用字
    var lkkDictEnabled: Boolean by preference(PreferenceKeys.LKK_DICT_ENABLED, true)

    // 開發者補充辭典 (developer supplement file)
    var devDictEnabled: Boolean by preference(PreferenceKeys.DEV_DICT_ENABLED, true)

    // MOE dictionary subsets (accents + name appendix), nested under the MOE master toggle; all default on
    // (DD5 opt-out). Accent order follows config.yaml dialect_columns; bit layout lives in Rust dictionary_filter_bitmask.
    var kautianAccentLukangEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_LUKANG_ENABLED, true)

    var kautianAccentSansiaEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_SANSIA_ENABLED, true)

    var kautianAccentTaipakEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_TAIPAK_ENABLED, true)

    var kautianAccentGilanEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_GILAN_ENABLED, true)

    var kautianAccentTainanEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_TAINAN_ENABLED, true)

    var kautianAccentKaohsiungEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_KAOHSIUNG_ENABLED, true)

    var kautianAccentKinmenEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_KINMEN_ENABLED, true)

    var kautianAccentMakungEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_MAKUNG_ENABLED, true)

    var kautianAccentSintikEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_SINTIK_ENABLED, true)

    var kautianAccentTaichungEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ACCENT_TAICHUNG_ENABLED, true)

    // Name appendix defaults on (opt-out; CROSS-PLATFORM mirrors iOS SharedSettings.swift isKautianNameAppendixEnabledKey)
    var kautianNameAppendixEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_NAME_APPENDIX_ENABLED, true)

    // Alternative Readings (又唸作) defaults on (CROSS-PLATFORM mirrors iOS SharedSettings.swift isKautianAltReadingEnabledKey)
    var kautianAltReadingEnabled: Boolean by preference(PreferenceKeys.KAUTIAN_ALT_READING_ENABLED, true)

    // Theme settings (v3.6.2)
    var selectedThemeId: String by preference(PreferenceKeys.SELECTED_THEME_ID, DEFAULT_SELECTED_THEME_ID)

    var userThemes: String by preference(PreferenceKeys.USER_THEMES, DEFAULT_USER_THEMES)

    /** Loads the persisted user themes. */
    fun loadUserThemes(): List<UserTheme> = UserTheme.decodeList(userThemes)

    /**
     * Resolves the active theme into the appearance the renderer consumes.
     *
     * Convenience form — re-parses the colorSettings + userThemes JSON on every
     * call. NOT for the per-keystroke render path: P2 routes that through
     * KeyboardAppearanceResolver's string-equality parse cache instead.
     */
    fun resolvedAppearance(isDark: Boolean): ThemeAppearance = ThemeResolver.resolved(selectedThemeId, isDark, loadUserThemes())

    var variantEnabled: Boolean by preference(PreferenceKeys.VARIANT_DICT_ENABLED, false)

    // Conventional Characters (Khiin) dictionary toggle
    var khiin: Boolean by preference(PreferenceKeys.KHIIN_ENABLED, false)

    // ------------------------------------------------------------------ //
    // EngineSettings / EngineSettingsProvider conformance
    //
    // Bridge properties that rename Android-side preferences to the
    // iOS-aligned `is*` naming expected by engine-facing code. Each getter
    // delegates to the existing Android property so live-read semantics
    // (re-read `cachedPrefs` per access) are inherited without duplicate
    // logic. See `ime/settings/EngineSettings.kt` for the contract.
    // ------------------------------------------------------------------ //

    // EFFECTIVE script pair — the mode projects the stored flags (rules on
    // CandidateDisplayMode). Every engine / commit / layout / auto-space
    // reader goes through these two; only the settings UI and the 文/A
    // toggle touch the `stored*` vars.
    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/SharedSettings.swift isHanjiFirst / isOutputBothScripts.
    // Drift causes silent divergence (hanji-first commits or spurious spaces under roman-only).
    override val isHanjiFirst: Boolean
        get() = candidateDisplayMode.effectiveHanjiFirst(storedIsHanjiFirst)

    override val isOutputBothScripts: Boolean
        get() = candidateDisplayMode.effectiveOutputBothScripts(storedOutputBothScripts)

    // EFFECTIVE punctuation width — the stored swap under SIDE_BY_SIDE /
    // COMBINED, never under ROMAN_ONLY, always under TPS (Chinese on every
    // page; the key is hidden there). Read by the layout (`LayoutManager`),
    // the 文/A active state and the `、` slot; never by the engine.
    // CROSS-PLATFORM INVARIANT — mirrors ios SharedSettings.isFullWidthPunctuation (tps || …).
    val isFullWidthPunctuation: Boolean
        get() = isTpsLayout || candidateDisplayMode.effectiveFullWidthPunctuation(storedIsHanjiFirst)

    // §34/S22: engine-facing alias for the Android `literalRomanCandidateEnabled`
    // pref (kept un-renamed because the settings UI reads it directly).
    // `ComposingManager` inverts it into `FetchAtPos.literalRomanCandidateDisabled`.
    override val isLiteralRomanCandidateEnabled: Boolean
        get() = literalRomanCandidateEnabled

    override val pojMarkerOptions: PojMarkerOptions
        get() = PojMarkerOptions(enableDoubleTapOO, enableDoubleTapNN, isNasalMarkerUppercaseEnabled)

    override val isCustomDictEnabled: Boolean
        get() = customDictEnabled

    override val isTpsOrMappedToER: Boolean
        get() = tpsOrMapsToER

    override val isMoeDictEnabled: Boolean
        get() = moeDictEnabled

    override val isNewwordDictEnabled: Boolean
        get() = newwordDictEnabled

    override val isKunggeDictEnabled: Boolean
        get() = kunggeDictEnabled

    override val isITaigiDictEnabled: Boolean
        get() = itaigiDictEnabled

    override val isTaiwanJapanDictEnabled: Boolean
        get() = taiwanJapanDictEnabled

    override val isTaiHuaDictEnabled: Boolean
        get() = taiHuaDictEnabled

    override val isTaiwanPlantDictEnabled: Boolean
        get() = taiwanPlantDictEnabled

    override val isSttiDictEnabled: Boolean
        get() = sttiDictEnabled

    override val isKhpooDictEnabled: Boolean
        get() = khpooDictEnabled

    override val isVariantEnabled: Boolean
        get() = variantEnabled

    override val isKhiinEnabled: Boolean
        get() = khiin

    override val isLkkDictEnabled: Boolean
        get() = lkkDictEnabled

    override val isDevDictEnabled: Boolean
        get() = devDictEnabled

    // kautian subcollections (nested under the MOE master, default all on per DD5)
    override val isKautianAccentLukangEnabled: Boolean
        get() = kautianAccentLukangEnabled

    override val isKautianAccentSansiaEnabled: Boolean
        get() = kautianAccentSansiaEnabled

    override val isKautianAccentTaipakEnabled: Boolean
        get() = kautianAccentTaipakEnabled

    override val isKautianAccentGilanEnabled: Boolean
        get() = kautianAccentGilanEnabled

    override val isKautianAccentTainanEnabled: Boolean
        get() = kautianAccentTainanEnabled

    override val isKautianAccentKaohsiungEnabled: Boolean
        get() = kautianAccentKaohsiungEnabled

    override val isKautianAccentKinmenEnabled: Boolean
        get() = kautianAccentKinmenEnabled

    override val isKautianAccentMakungEnabled: Boolean
        get() = kautianAccentMakungEnabled

    override val isKautianAccentSintikEnabled: Boolean
        get() = kautianAccentSintikEnabled

    override val isKautianAccentTaichungEnabled: Boolean
        get() = kautianAccentTaichungEnabled

    override val isKautianNameAppendixEnabled: Boolean
        get() = kautianNameAppendixEnabled

    override val isKautianAltReadingEnabled: Boolean
        get() = kautianAltReadingEnabled

    /**
     * Returns `this` as [EngineSettings]. Each property access on the
     * returned value re-reads the DataStore cache, so the engine always
     * sees the most recent values — critical for settings-screen changes
     * to propagate without rebuilding the composition root.
     */
    override val current: EngineSettings
        get() = this

    // Flow-based API for reactive observations

    /**
     * Observes input mode changes as a Flow.
     * Emits "tl" or "poj" whenever the value changes in DataStore.
     */
    fun observeInputMode(): Flow<String> =
        dataStore.data
            .map { prefs ->
                prefs[PreferenceKeys.INPUT_MODE] ?: "tl"
            }.distinctUntilChanged()

    /**
     * Observes keyboardLayoutType changes as a Flow.
     * Emits the layout type string whenever the value changes in DataStore.
     */
    fun observeKeyboardLayoutType(): Flow<String> =
        dataStore.data
            .map { prefs ->
                prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] ?: "phahTaigi"
            }.distinctUntilChanged()

    /**
     * Observes Candidate Display as a Flow — any writer (host picker or in-keyboard overlay). The IME
     * re-renders its live surfaces and re-fetches the open list on each change; the layout
     * drops the 文/A key under Hanji with Romanization / Romanization Only, so cached layouts must not outlive the mode.
     */
    fun observeCandidateDisplayMode(): Flow<CandidateDisplayMode> =
        dataStore.data
            .map { prefs -> CandidateDisplayMode.fromStorage(prefs[PreferenceKeys.CANDIDATE_DISPLAY_MODE]) }
            .distinctUntilChanged()

    /** Observes the one-handed mode as a Flow; the keyboard body narrows / docks on each change. */
    fun observeOneHandedMode(): Flow<OneHandedMode> =
        dataStore.data
            .map { prefs -> OneHandedMode.fromStorage(prefs[PreferenceKeys.ONE_HANDED_MODE]) }
            .distinctUntilChanged()

    /** Observes whether split keyboard is enabled on foldables / wide screens. */
    fun observeSplitKeyboardEnabled(): Flow<Boolean> =
        dataStore.data
            .map { prefs -> prefs[PreferenceKeys.SPLIT_KEYBOARD_ENABLED] ?: true }
            .distinctUntilChanged()

    /**
     * Observes the app UI display-language tag as a Flow, so the host app + keyboard IME Compose
     * surfaces recompose live whenever it changes (any writer: host picker or in-keyboard overlay).
     */
    fun observeDisplayLanguage(): Flow<String> =
        dataStore.data
            .map { prefs ->
                prefs[PreferenceKeys.DISPLAY_LANGUAGE] ?: DisplayLanguage.DEFAULT_TAG
            }.distinctUntilChanged()

    /**
     * Observes selectedThemeId changes as a Flow.
     * Emits the active theme id whenever it changes in DataStore (the theme picker
     * writes it). Lets the picker reflect selection without rebuilding the screen.
     */
    fun observeSelectedThemeId(): Flow<String> =
        dataStore.data
            .map { prefs ->
                prefs[PreferenceKeys.SELECTED_THEME_ID] ?: ThemeId.DEFAULT
            }.distinctUntilChanged()

    /**
     * Observes the user-theme list as a Flow, so the theme picker's custom shelf
     * refreshes whenever a theme is added / edited / deleted — including writes
     * from the editor Activity (DataStore is process-wide). Dedupes on the raw
     * JSON string BEFORE decoding so an unrelated preference emission never
     * triggers a re-parse.
     */
    fun observeUserThemes(): Flow<List<UserTheme>> =
        dataStore.data
            .map { prefs ->
                prefs[PreferenceKeys.USER_THEMES] ?: DEFAULT_USER_THEMES
            }.distinctUntilChanged()
            .map { UserTheme.decodeList(it) }

    /** Observes the saved custom layouts; dedupes on the raw JSON before decoding. */
    fun observeCustomLayouts(): Flow<List<CustomLayout>> =
        dataStore.data
            .map { prefs -> prefs[PreferenceKeys.USER_LAYOUTS] ?: DEFAULT_USER_LAYOUTS }
            .distinctUntilChanged()
            .map(::decodeCustomLayouts)
            .flowOn(Dispatchers.Default)

    /**
     * Observes what the letter layout is built from: the stored layout and the custom layout on it
     * (whole record), from one emission. A layout switch, a custom switch, an edit of the active
     * layout, a TPS suspend / resume or a delete emits once.
     */
    fun observeLetterLayout(): Flow<Pair<String, CustomLayout?>> =
        dataStore.data
            .map { prefs ->
                LetterLayoutSource(
                    prefs[PreferenceKeys.USER_LAYOUTS] ?: DEFAULT_USER_LAYOUTS,
                    prefs[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] ?: "",
                    prefs[PreferenceKeys.TPS_CUSTOM_LAYOUT_ID] ?: "",
                    prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] ?: DEFAULT_KEYBOARD_LAYOUT_TYPE,
                )
            }.distinctUntilChanged()
            .map { source -> source.layoutType to activeCustomLayoutIn(source.json, source.selectedId, source.tpsId, source.layoutType) }
            .distinctUntilChanged()
            // The first decode parses the layout assets (CustomLayoutTables): off the main thread.
            .flowOn(Dispatchers.Default)

    // The prefs the letter layout is built from, compared as one value.
    private data class LetterLayoutSource(
        val json: String,
        val selectedId: String,
        val tpsId: String,
        val layoutType: String,
    )

    /** Observes the custom layout the keyboard shows ([observeLetterLayout]). */
    fun observeActiveCustomLayout(): Flow<CustomLayout?> = observeLetterLayout().map { it.second }.distinctUntilChanged()

    /**
     * Migrates data from SharedPreferences to DataStore — the copy runs only
     * while DataStore is empty — and, on every start, removes the retired keys
     * ([PreferenceKeys.RETIRED]) in the same transaction. Called from every
     * `Application.onCreate`.
     *
     * Writes DataStore directly (bypassing `updateCacheAndPersist`), so finishes
     * by calling [clearPendingOverlay] — see that helper for rationale.
     */
    suspend fun migrateFromSharedPreferences() {
        val sharedPrefs: SharedPreferences = PreferenceManager.getDefaultSharedPreferences(context)
        val logger = CompositionRoot.shared(context).logger
        // Resolved before the transaction: a read inside it must not wait on the store.
        val legacyThemeName = legacyThemeName()
        val goodTaigiName = buildStringResolver(context, DisplayLanguage.fromTag(displayLanguageTag)).resolve(StringKey.LAYOUT_GOOD_TAIGI)

        dataStore.edit { prefs ->
            // Only migrate if DataStore is empty
            if (prefs.asMap().isEmpty()) {
                logger.debug(TAG) { "Migrating from SharedPreferences to DataStore" }

                // Keyboard settings
                prefs[PreferenceKeys.INPUT_MODE] =
                    sharedPrefs.getString("keyboard__input_mode", "tl") ?: "tl"

                // Taigi-specific settings
                prefs[PreferenceKeys.ENABLE_DOUBLE_TAP_OO] =
                    sharedPrefs.getBoolean("taigi__enable_double_tap_oo", true)
                prefs[PreferenceKeys.ENABLE_DOUBLE_TAP_NN] =
                    sharedPrefs.getBoolean("taigi__enable_double_tap_nn", true)
                prefs[PreferenceKeys.AUTO_CAPITALIZATION_ENABLED] =
                    sharedPrefs.getBoolean("taigi__auto_capitalization_enabled", true)
                prefs[PreferenceKeys.AUTO_SPACE_ENABLED] =
                    sharedPrefs.getBoolean("taigi__auto_space_enabled", false)
                prefs[PreferenceKeys.FONT_TYPE] = DEFAULT_FONT_TYPE

                logger.debug(TAG) { "Migration completed successfully" }
            } else {
                logger.debug(TAG) { "DataStore already has data, skipping migration" }
            }
            // Retired keys (dates in [PreferenceKeys.RETIRED]): a stale value may still
            // be stored; removing an absent key is free, so every start.
            PreferenceKeys.RETIRED.forEach { prefs.remove(it) }
            carryOverHyphenlessRoman(prefs)
            GoodTaigiLayoutSelection.carryOverSlots(prefs, name = goodTaigiName)
            GoodTaigiLayoutSelection.clearTypedText(prefs)
            // A look customized before themes existed becomes a user theme (once).
            LegacyAppearance.retire(prefs, themeName = legacyThemeName, now = System.currentTimeMillis())
        }
        clearPendingOverlay()
    }

    /** The name a carried-over look is saved under: the editor's own fallback name. */
    private fun legacyThemeName(): String = buildStringResolver(context, DisplayLanguage.fromTag(displayLanguageTag)).resolve(StringKey.THEME_EDITOR_TITLE_NEW)

    /**
     * Resets every preference to its default, keeping user themes and custom layouts.
     *
     * Direct-write counterpart to [migrateFromSharedPreferences]; finishes
     * by calling [clearPendingOverlay] for the same reason.
     */
    suspend fun resetToDefaults() {
        dataStore.edit { prefs ->
            // User-created themes are user content (like the SQLite user DBs) — preserved across a full settings reset.
            val userThemes = prefs[PreferenceKeys.USER_THEMES]
            // So are custom layouts; the selection goes with the rest.
            val userLayouts = prefs[PreferenceKeys.USER_LAYOUTS]
            val userGoodTaigiLayouts = prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS]

            prefs.clear()

            userThemes?.let { prefs[PreferenceKeys.USER_THEMES] = it }
            userLayouts?.let { prefs[PreferenceKeys.USER_LAYOUTS] = it }
            userGoodTaigiLayouts?.let { prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = it }

            prefs[PreferenceKeys.INPUT_MODE] = "tl"
            prefs[PreferenceKeys.IS_HANJI_FIRST] = true
            prefs[PreferenceKeys.OUTPUT_BOTH_SCRIPTS] = false
            prefs[PreferenceKeys.KHINSIANN_IN_HANJI] = false
            prefs[PreferenceKeys.HAN_LO_MIXED] = false
            prefs[PreferenceKeys.CANDIDATE_DISPLAY_MODE] = CandidateDisplayMode.SIDE_BY_SIDE.storageValue
            prefs[PreferenceKeys.ENABLE_DOUBLE_TAP_OO] = true
            prefs[PreferenceKeys.ENABLE_DOUBLE_TAP_NN] = true
            prefs[PreferenceKeys.AUTO_CAPITALIZATION_ENABLED] = true
            prefs[PreferenceKeys.AUTO_SPACE_ENABLED] = false
            prefs[PreferenceKeys.HAN_LO_AUTO_SPACE_ENABLED] = false
            prefs[PreferenceKeys.HAN_LO_IN_WORD_HYPHEN_ENABLED] = false
            prefs[PreferenceKeys.FONT_TYPE] = DEFAULT_FONT_TYPE
            prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = "phahTaigi"
            prefs[PreferenceKeys.TPS_OR_MAPS_TO_ER] = true
            prefs[PreferenceKeys.TOOLBAR_AUTO_COLLAPSE] = true
            prefs[PreferenceKeys.SPLIT_KEYBOARD_ENABLED] = true
            prefs[PreferenceKeys.SOUND_FEEDBACK_ENABLED] = true
            prefs[PreferenceKeys.VIBRATION_FEEDBACK_ENABLED] = true
            prefs[PreferenceKeys.CUSTOM_DICT_ENABLED] = true
            prefs[PreferenceKeys.SELECTED_THEME_ID] = DEFAULT_SELECTED_THEME_ID

            CompositionRoot.shared(context).logger.debug(TAG) { "All preferences reset to defaults" }
        }
        clearPendingOverlay()
    }
}

/**
 * The No Hyphens switch the Syllable Separator replaced (2026-10-06): a stored `true` becomes
 * [SyllableSeparator.NONE] unless a separator is already stored, then the switch goes. Runs
 * inside [PrefHelper.migrateFromSharedPreferences]'s transaction every start; once the switch
 * is gone it does nothing. Mirrors iOS `SharedSettings.carryOverHyphenlessRoman`.
 */
internal fun carryOverHyphenlessRoman(prefs: MutablePreferences) {
    val isNoHyphens = prefs[PreferenceKeys.RETIRED_HYPHENLESS_ROMAN] ?: return
    if (isNoHyphens && PreferenceKeys.SYLLABLE_SEPARATOR !in prefs) {
        prefs[PreferenceKeys.SYLLABLE_SEPARATOR] = SyllableSeparator.NONE.storageValue
    }
    prefs.remove(PreferenceKeys.RETIRED_HYPHENLESS_ROMAN)
}
