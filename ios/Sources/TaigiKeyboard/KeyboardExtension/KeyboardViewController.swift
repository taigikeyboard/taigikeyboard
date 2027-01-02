// Main view controller for the keyboard extension — owns the KeyboardKit
// lifecycle, input-field detection, and the KeyboardKit 10 auto-cap workaround.
// Other concerns live in the KeyboardViewController+*.swift extensions.

import Combine
import KeyboardKit
import SwiftUI

// Keyboard extension entry point — also acts as ComposingDelegate, dispatching
// effects to textDocumentProxy.
class KeyboardViewController: KeyboardInputViewController, ComposingDelegate {
    // MARK: - Properties

    let logger = DebugLogger(category: "KeyboardViewController")

    /// DI seam. Default retains existing process-wide singleton behavior;
    /// tests (and future composition roots) can substitute a stub.
    let keyboardSettings: any KeyboardEnvironment = SharedSettings.shared

    var emojiServiceStorage: EmojiService?
    weak var actionHandler: ActionHandler?
    var isCleanedUp = false

    private var cancellables = Set<AnyCancellable>()

    /// FIXME: Workaround for KeyboardKit 10–11 auto-capitalization override.
    /// These two properties are part of a 2-layer workaround:
    /// - Layer 1: textDidChangeAsync override (this file) — skips super when auto-cap off
    /// - Layer 2: setupKeyboardCaseProtection (this file) — Combine guard for internal path
    /// Also: tryChangeKeyboardCase override (ActionHandler.swift) — blocks non-shift case changes;
    /// setPreferredKeyboardCase override (this file) — replaces KK 10's removed autocap override
    /// 2026-08-28: the standard `setupKeyboardKit(for:)` path (KK 10.9.0) did NOT
    /// fix the symptom on device in this app (benchmark result not reproduced) —
    /// workaround restored. Do NOT remove again without a passing on-device
    /// dogfood of the standard path in THIS app.
    private var expectedKeyboardCase: Keyboard.KeyboardCase = .lowercased
    private var justSwitchedToAlphabetic = false

    /// Previous values for change detection in syncSettings()
    var lastInputMode: InputMode?
    var lastKeyboardLayoutType: KeyboardLayoutType?
    /// Previous active custom layout. Its keys are baked into the layout; a switch or an edit
    /// re-renders through the keyboard context in `syncSettings()`.
    var lastActiveCustomLayout: CustomLayout?
    var lastIsGoodTaigiGridOn: Bool?

    /// Previous resolved key-height scale. Row height lives in the layout, which
    /// is built once in `createKeyboardView`; when the active/edited theme changes
    /// it, `syncSettings()` rebuilds the keyboard view so the layout recomputes.
    /// Colors / font / corner already update in place via `TaigiKeyboardView`.
    var lastResolvedKeyHeightScale: Double?

    /// Previous Candidate Display mode. The 文/A key's presence is baked into the
    /// layout; a host-app change re-renders through the keyboard context in
    /// `syncSettings()` (the in-keyboard picker already goes through it).
    var lastCandidateDisplayMode: CandidateDisplayMode?

    /// Space-bar flick (English ↔ the Taigi mode used last): where the space bar is, written by
    /// the keyboard view, and the touch watcher, which exists only while the setting is on
    /// (`KeyboardViewController+SpaceFlick.swift`).
    let spaceFlickSurface = SpaceFlickSurface()
    var spaceFlick: SpaceFlickController?

    /// Split state the current layout was built with. The split is baked into the layout;
    /// `refreshSplitKeyboardIfNeeded()` re-renders when it changes
    /// (`KeyboardViewController+SplitKeyboard.swift`).
    var lastSplitKeyboardState: SplitKeyboardTrigger.State = .whole {
        didSet { SharedSettings.shared.isSplitKeyboardShown = lastSplitKeyboardState.geometry != nil }
    }

    /// A split forced from the callout on a screen that does not split by itself. Kept in memory
    /// only, for the screen size it was made on (`SplitKeyboardTrigger.ManualSplit`).
    var manualSplitKeyboard: SplitKeyboardTrigger.ManualSplit?

    /// Size and orientation the keyboard was last laid out for; `nil` after cleanup, so a
    /// re-shown controller lays out again (`KeyboardViewController+Geometry.swift`).
    var lastKeyboardGeometry: KeyboardGeometry?

    /// Set while `relayoutKeyboardIfGeometryChanged()` forces a layout pass, so the
    /// `viewDidLayoutSubviews()` that pass triggers does not start another one.
    var isRelayingOutKeyboard = false

    /// Identity of the most recent `UITextInput` seen by `textWillChange`.
    /// Pointer-equality detects field switches without touching the iOS 26
    /// SDK's broken `documentIdentifier` UUID bridge.
    private var lastTextInputID: ObjectIdentifier?

    /// Return key type of the field last seen by `textDidChange`. The Return icon
    /// follows it, but it is not a published `KeyboardContext` property, so a switch
    /// between two fields of one input type would otherwise keep the old icon.
    private var lastReturnKeyType: UIReturnKeyType?

    var emojiService: EmojiService {
        if emojiServiceStorage == nil {
            emojiServiceStorage = EmojiService()
            emojiServiceStorage?.delegate = self
        }
        return emojiServiceStorage!
    }

    // MARK: - Initialization

    deinit {
        performCleanup()
    }

    // MARK: - Lifecycle

    override func viewDidLoad() {
        super.viewDidLoad()

        // Install the shared-core logging backend so engine-layer code
        // routes logs through DebugLogger.
        LoggerFactory.install { DebugLogger(category: $0) }

        // Wire the Rust engine logger sink so Rust `log::warn!` lines reach
        // DebugLogger. Idempotent — main app also calls this in `init`.
        RustEngineBridge.install()

        // The user's data, which the engine owns (user-data-engine-roadmap
        // P7b): first after the bridge, so no pick reaches the engine before
        // its stores are in use. Without Full Access the keyboard cannot write
        // the App Group container; it then ranks without the user's data.
        if hasFullAccess {
            UserDataOpening.open(in: SharedSettings.sharedContainerURL)
        }

        // A look customized before themes existed becomes a user theme (once;
        // the app does the same at its launch).
        SharedSettings.shared.retireLegacyAppearance(themeName: DisplayLanguageStore().string(.themeEditorTitleNew))
        // The retired No Hyphens switch becomes the Syllable Separator (once; the app too).
        SharedSettings.shared.carryOverHyphenlessRoman()

        // Install the lexicon engine state (fst + dictionary.bin +
        // association.bin) once at extension launch. Idempotent — calling
        // again with the same paths is a no-op observation-wise. Bundle
        // assets are read-only and stable across the keyboard extension's
        // lifetime, so no reinstall is needed within a session.
        installLexiconEngine()

        // Register custom fonts from containing app bundle (extension only)
        FontRegistration.registerFontsIfNeeded()

        setupServices()
        setupKeyboardSession()
        observeKeyboardGeometryTraits()
    }

    /// The setup `performCleanup()` undoes: ActionHandler + autocomplete service, the settings
    /// observer and the keyboard-case guard (the emoji service is rebuilt lazily). Runs from
    /// `viewDidLoad` and again from `viewWillAppear` when a cleaned-up controller is re-shown.
    /// The space-bar flick watcher, also torn down by cleanup, is not rebuilt here: it comes
    /// back through `viewDidAppear` → `syncSettings()` → `refreshSpaceFlickIfNeeded()`.
    func setupKeyboardSession() {
        setupCoreServices()

        // Observe settings changes (live sync from main app)
        setupSettingsObserver()

        // Guard keyboardCase against KeyboardKit 10 internal path overriding state
        setupKeyboardCaseProtection()
    }

    override func viewWillAppear(_ animated: Bool) {
        // iOS can re-show the SAME controller after `viewWillDisappear` cleaned it up (a
        // rotation on a foldable's inner screen does). Rebuild the session before super, whose
        // `viewWillSetupKeyboardView()` would otherwise find no ActionHandler and install an
        // empty keyboard view until the host app restarts.
        if isCleanedUp {
            isCleanedUp = false
            setupKeyboardSession()
        }
        // Before KeyboardKit syncs its context, so the first frame already renders in the
        // theme's forced appearance.
        applyForcedInterfaceStyle()
        super.viewWillAppear(animated)
    }

    /// Renders a user theme in light mode whatever the system appearance
    /// (`ThemeId.forcedColorScheme`). The override flows into the controller's trait collection,
    /// which KeyboardKit syncs into `keyboardContext.colorScheme`, so SwiftUI, UIKit subviews
    /// (emoji keyboard, menus, toggles) and asset-catalog colors all resolve light.
    func applyForcedInterfaceStyle() {
        let style = ThemeId.forcedColorScheme(for: SharedSettings.shared.selectedThemeId)
            .map(UIUserInterfaceStyle.init) ?? .unspecified
        if overrideUserInterfaceStyle != style {
            overrideUserInterfaceStyle = style
        }
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)

        // Update full access status (read by main app's SetupGuide).
        // Guard to avoid unnecessary UserDefaults write → didChangeNotification → double syncSettings().
        let currentFullAccess = hasFullAccess
        if keyboardSettings.isFullAccessEnabled != currentFullAccess {
            keyboardSettings.isFullAccessEnabled = currentFullAccess
        }

        syncSettings()
    }

    override func viewWillSetupKeyboardView() {
        setupKeyboardView { [weak self] _ in
            guard let self, let handler = actionHandler else {
                return AnyView(EmptyView())
            }

            return AnyView(createKeyboardView(
                composingManager: handler.composingManager,
            ))
        }
    }

    private func createKeyboardView(
        composingManager: ComposingManager,
    ) -> some View {
        let layoutService = CustomLayoutService()
        // Read live, not from the last refresh: a one-handed pick re-renders through the context
        // before its settings sync arrives, and must not dock a split layout.
        let split = resolveSplitKeyboardState()
        lastSplitKeyboardState = split
        let layout = layoutService.keyboardLayout(
            for: state.keyboardContext,
            splitGapFraction: split.geometry?.gapFraction,
        )

        return TaigiKeyboardView(
            settings: keyboardSettings,
            services: services,
            layout: layout,
            emojiKeyboardView: { [weak self] in
                self?.emojiService.emojiKeyboardView ?? AnyView(EmptyView())
            },
            calloutStyle: .taigi(for: keyboardSettings.fontType),
            autocompleteContext: state.autocompleteContext,
            keyboardContext: state.keyboardContext,
            controllerContext: state.controllerContext,
            composingManager: composingManager,
            onSuggestionTap: { [weak self] suggestion in
                self?.services.actionHandler.handle(suggestion)
            },
            onTranslateToggle: { [weak self] in
                self?.state.keyboardContext.toggleTranslateSwapped()
            },
            onCandidateDisplayModeChange: { [weak self] mode in
                guard let self else { return }
                state.keyboardContext.candidateDisplayMode = mode
                // Not display-only: under Romanization Only the ENGINE collapses same-roman
                // rows (§44), so the open list is fetched again, not repainted.
                performAutocomplete()
            },
            spaceFlickSurface: spaceFlickSurface,
            isSplitEligible: split.isEligible,
            canOfferSplit: split.canOfferSplit,
            isSplit: split.geometry != nil,
            onToggleSplitKeyboard: { [weak self] in
                self?.toggleSplitKeyboard()
            },
            onNextKeyboard: { [weak self] in
                self?.advanceToNextInputMode()
            },
        )
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        performCleanup()
    }

    // MARK: - Size Changes

    /// Fold / unfold and rotation resize the keyboard; the split keyboard follows the new width.
    /// UIKit's rotation transition callback is skipped on some foldable inner-screen rotations,
    /// so every layout pass also checks the geometry (`KeyboardViewController+Geometry.swift`).
    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        refreshSplitKeyboardIfNeeded()
        relayoutKeyboardIfGeometryChanged()
    }

    // MARK: - Autocomplete

    /// Prefer rawInput over composingText for autocomplete:
    /// rawInput keeps tone digits ("Soo1") for Trie lookup;
    /// composingText is display-only ("Soo", tone 1/4 have no diacritics).
    override var autocompleteText: String? {
        if let handler = actionHandler, handler.composingManager.isComposing {
            let raw = handler.composingManager.rawInput
            return raw.isEmpty ? handler.composingManager.composingText : raw
        }
        return super.autocompleteText
    }

    // MARK: - Text Input Change

    override func textDidChange(_ textInput: UITextInput?) {
        // Ahead of the echo guard: a field switch inside the echo window
        // (same text around the cursor) must still refresh the Return icon.
        let returnKeyType = textDocumentProxy.returnKeyType
        if lastReturnKeyType != returnKeyType {
            lastReturnKeyType = returnKeyType
            state.keyboardContext.notifyDisplayChange()
        }
        // Our own commit's echo stays unseen — as before #352, when the commit
        // raised no callback — so neither KeyboardKit's autocomplete refresh
        // nor the reset below wipes the predictions the commit just set up.
        if actionHandler?.hostText.isEchoOfOwnCommit() == true {
            return
        }
        // Disarm auto-space on external edits or touch-caret moves (auto-space revamp §iOS).
        // Skip during our own writes, deferred Turn-2 swallow, active composing, or when the
        // live caret still matches the last armed anchor.
        if let handler = actionHandler,
           handler.hasAnyAutoSpaceArm,
           !handler.composingManager.selfCommitInProgress,
           !handler.hostText.isInEvent,
           !handler.hostText.hasDeferredWrite,
           !handler.composingManager.isComposing,
           !handler.hostText.matchesArmedCaretAnchor()
        {
            handler.disarmAutoSpace()
        }
        super.textDidChange(textInput)
        actionHandler?.nextWordController.resetAndClearUI()
    }

    /// v3.5.4 lifecycle (plan §4.2): bump the composing engine's
    /// input-context generation on a real field change.
    ///
    /// `selfCommitInProgress` skips the IME's own commits (candidate tap,
    /// self-driven write re-entry). The `ObjectIdentifier` compare detects
    /// genuine field switches via UITextInput class-instance identity —
    /// distinct fields are distinct instances. Same-field textWillChange
    /// fires (typing, selection change) keep the same identity and skip
    /// the bump, preserving an active composing buffer.
    override func textWillChange(_ textInput: UITextInput?) {
        super.textWillChange(textInput)
        guard let manager = actionHandler?.composingManager else { return }
        if manager.selfCommitInProgress {
            return
        }
        let id = textInput.map { ObjectIdentifier($0 as AnyObject) }
        if lastTextInputID == id {
            return
        }
        lastTextInputID = id
        // Real input-field switch — hard-abort the continuous composition
        // (Model B: nailed segments were never in the document, so the
        // generation bump cleanly discards them; `continuous-input-
        // ranking.md` §10.6 external-region-clear = hard abort).
        manager.bumpGeneration()
        // Mirror the composing-slice IME-session bump for the NextWord
        // engine handle so cross-field state (lastSelectedWord / predictions_visible /
        // current_generation) drops on real input-context changes — Codex
        // post-impl P2-2. Android does the equivalent in
        // `NextWordController.resetContext()` invoked from `onStartInputView`.
        actionHandler?.nextWordController.bumpEnvelopeGeneration()
        // A space written in the old field is no auto space or double-space half here.
        actionHandler?.clearSpaceMarks()
    }

    /// FIXME: Workaround layer 1/2 for KeyboardKit 10 auto-capitalization override.
    /// Skips super's setKeyboardCase(preferredKeyboardCase) when auto-cap is off.
    override func textDidChangeAsync(_ textInput: UITextInput?) {
        let isAutoCap = state.keyboardContext.settings.isAutocapitalizationEnabled
        logger.debug("[CASE][textDidChangeAsync] isAutoCap=\(isAutoCap) keyboardCase=\(String(describing: state.keyboardContext.keyboardCase))")

        if isAutoCap {
            super.textDidChangeAsync(textInput)
        } else {
            performAutocomplete()
        }
    }

    /// FIXME: Stands in for KeyboardKit 10's `autocapitalizationTypeOverride = .none`, removed in
    /// KeyboardKit 11. Auto-cap off → the preferred case is lowercase; caps lock is kept.
    override func setPreferredKeyboardCase() {
        guard !state.keyboardContext.settings.isAutocapitalizationEnabled else {
            super.setPreferredKeyboardCase()
            return
        }
        if state.keyboardContext.keyboardCase != .capsLocked,
           state.keyboardContext.keyboardCase != .lowercased
        {
            state.keyboardContext.keyboardCase = .lowercased
        }
    }

    // MARK: - KeyboardCase Protection

    /// FIXME: Workaround layer 2/2 — Combine-based guard against KeyboardKit 10
    /// internally setting keyboardCase = preferredKeyboardCase via a code path that
    /// bypasses our setKeyboardCase/tryChangeKeyboardCase overrides.
    ///
    /// KeyboardKit 10 sets keyboardCase = preferredKeyboardCase via an internal path
    /// when keyboardType switches to alphabetic, bypassing our tryChangeKeyboardCase
    /// and setKeyboardCase overrides. This guard observes keyboardCase changes and
    /// restores the expected state when auto-capitalization is off.
    private func setupKeyboardCaseProtection() {
        // Initialize expected value
        expectedKeyboardCase = state.keyboardContext.keyboardCase

        // Observe keyboardType changes and set the flag
        state.keyboardContext.$keyboardType
            .removeDuplicates()
            .dropFirst()
            .sink { [weak self] newType in
                guard let self else { return }
                if newType == .alphabetic {
                    justSwitchedToAlphabetic = true
                    logger.debug("[CASE][PROTECT] keyboardType → alphabetic, flag set")
                }
            }
            .store(in: &cancellables)

        // Observe keyboardCase changes and block unexpected mutations
        state.keyboardContext.$keyboardCase
            .removeDuplicates()
            .dropFirst()
            .sink { [weak self] newCase in
                guard let self else { return }
                let isAutoCap = state.keyboardContext.settings.isAutocapitalizationEnabled

                logger.debug("[CASE][PROTECT] newCase=\(String(describing: newCase)) expected=\(String(describing: expectedKeyboardCase)) isAutoCap=\(isAutoCap) justSwitched=\(justSwitchedToAlphabetic)")

                // Block unexpected uppercased when auto-cap is off and just switched to alphabetic
                if !isAutoCap,
                   justSwitchedToAlphabetic,
                   newCase == .uppercased,
                   expectedKeyboardCase != .uppercased,
                   expectedKeyboardCase != .capsLocked
                {
                    logger.debug("[CASE][PROTECT] ⚠️ BLOCKING uppercased, restoring to \(String(describing: expectedKeyboardCase))")
                    // Restore asynchronously to ensure KeyboardKit internal processing completes first
                    let targetCase = expectedKeyboardCase
                    DispatchQueue.main.async { [weak self] in
                        guard let self else { return }
                        logger.debug("[CASE][PROTECT] async restoring to \(String(describing: targetCase))")
                        state.keyboardContext.keyboardCase = targetCase
                    }
                } else {
                    // Update expected value (legitimate change)
                    expectedKeyboardCase = newCase
                }

                // Clear the flag regardless of whether we blocked
                justSwitchedToAlphabetic = false
            }
            .store(in: &cancellables)
    }

    // MARK: - UIResponder Text Input Overrides

    // Route UIResponder text-input calls (e.g. external/hardware keyboard, system
    // voice input) through the text document proxy so they land in the host doc.
    // ComposingDelegate.execute(_:) operates on the proxy independently — these
    // overrides are for UIResponder-chain callers, not for the composing engine.

    override func insertText(_ text: String) {
        textDocumentProxy.insertText(text)
    }

    override func deleteBackward() {
        textDocumentProxy.deleteBackward()
    }

    // MARK: - Settings Observer

    /// Settings changes in the App Group UserDefaults → syncSettings()
    private func setupSettingsObserver() {
        let defaults = keyboardSettings.settingsUserDefaults
        NotificationCenter.default.publisher(
            for: UserDefaults.didChangeNotification,
            object: defaults,
        )
        .receive(on: DispatchQueue.main)
        .sink { [weak self] _ in
            self?.syncSettings()
        }
        .store(in: &cancellables)

        // That notification covers this process's writes only. A layout picked in the main app while the
        // keyboard is up is relayed as one, for the sink above and `TaigiKeyboardView`. A pick writes several
        // keys: the debounce syncs once, after the last.
        let layoutObserver = UserDefaultsKeyObserver(defaults: defaults, keys: SharedSettings.layoutKeys)
        layoutObserver.changes
            .debounce(for: .milliseconds(50), scheduler: DispatchQueue.main)
            .sink { NotificationCenter.default.post(name: UserDefaults.didChangeNotification, object: defaults) }
            .store(in: &cancellables)
        AnyCancellable(layoutObserver).store(in: &cancellables)
    }

    /// Settings observer + keyboard-case guards stop with the keyboard (`performCleanup()`).
    func cancelSubscriptions() {
        cancellables.removeAll()
    }
}
