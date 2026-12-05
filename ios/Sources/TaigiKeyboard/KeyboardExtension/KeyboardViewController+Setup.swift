// Keyboard-extension setup: installs the lexicon engine, wires ActionHandler / AutocompleteService,
// and re-syncs services when settings change.

import KeyboardKit
import SwiftUI
import UIKit

// MARK: - Setup & Configuration

private let setupLogger = DebugLogger(category: "KeyboardViewController+Setup")

extension KeyboardViewController {
    func setupServices() {
        // Must be called before any KeyboardSettings access. Legacy setup path
        // kept on purpose: the standard setupKeyboardKit(for:) migration did
        // NOT fix the auto-cap symptom on device (2026-08-28) — see the
        // FIXME: layers in KeyboardViewController.
        KeyboardSettings.setupStore(for: .taigiKeyboard)

        state.keyboardContext.settings.spacebarLongPressBehavior = .moveInputCursor
        // KeyboardKit 11 turned its undo manager on by default; keep the KK 10 behavior.
        state.keyboardContext.settings.isUndoManagerEnabled = false

        setupLiquidGlass()
        setupCoreServices()
    }

    /// Install the Rust shared-core lexicon engine state once at extension
    /// launch. Resolves bundle paths via `ResourceBundleResolver`; bundle
    /// assets are read-only + stable across the extension's lifetime so a
    /// single install is sufficient. Failures are logged and left to graceful
    /// degradation at first search call (engine returns
    /// `LexiconError::NotInitialized` → bridge returns `[]`).
    func installLexiconEngine() {
        let bundle = ResourceBundleResolver.dictionaryBundle
        guard
            let fstURL = bundle.url(forResource: "dictionary", withExtension: "fst"),
            let dictBinURL = bundle.url(forResource: "dictionary", withExtension: "bin"),
            let assocBinURL = bundle.url(forResource: "association", withExtension: "bin")
        else {
            setupLogger.warning("[LEXICON] missing bundle resource(s); engine not installed")
            return
        }
        // v3.5.8 Phase 6 — syllables.fst powers continuous-input candidate
        // fetch. Missing → empty path → engine skips inventory load →
        // FetchAtPos returns empty candidates (graceful degrade). Logged
        // explicitly so dogfood notices a missing pbxproj file ref early.
        let syllablesURL = bundle.url(forResource: "syllables", withExtension: "fst")
        if syllablesURL == nil {
            setupLogger.warning(
                "[LEXICON] syllables.fst not found in bundle; "
                    + "continuous-input candidate fetch will return empty",
            )
        }
        let stamp = (Bundle.main.infoDictionary?["CFBundleVersion"] as? String).flatMap(UInt32.init) ?? 1
        if let stats = RustEngineBridge.lexiconInstall(
            triePath: fstURL.path,
            dictionaryBinPath: dictBinURL.path,
            associationBinPath: assocBinURL.path,
            dictionaryVersion: stamp,
            syllableInventoryPath: syllablesURL?.path ?? "",
        ) {
            setupLogger.info(
                "[LEXICON] installed: dict=\(stats.dictionaryRecordCount) "
                    + "fst_entries=\(stats.prefixIndexEntryCount) version=\(stamp) "
                    + "syllables=\(syllablesURL == nil ? "absent" : "present")",
            )
        } else {
            setupLogger.warning("[LEXICON] install returned nil; engine not installed")
        }
    }

    func setupLiquidGlass() {
        let context = state.keyboardContext
        if context.isLiquidGlassAvailable {
            context.isLiquidGlassEnabled = true
        }
    }

    /// Order matters: AutocompleteService → ActionHandler → link them together.
    func setupCoreServices() {
        // 1. Configure AutocompleteContext
        state.autocompleteContext.settings.suggestionsDisplayCount = 100

        // 2. Create the correct AutocompleteService (must be before ActionHandler,
        //    otherwise ActionHandler internally holds a reference to KeyboardKit's default service)
        setupAutocompleteServiceForCurrentMode()

        // 3. Core ActionHandler — receives the correct autocompleteService
        let handler = ActionHandler(
            controller: self,
            controllerContext: state.controllerContext,
            keyboardContext: state.keyboardContext,
            keyboardBehavior: services.keyboardBehavior,
            autocompleteContext: state.autocompleteContext,
            autocompleteService: services.autocompleteService,
            emojiContext: state.emojiContext,
            feedbackContext: state.feedbackContext,
            feedbackService: services.feedbackService,
            keyboardAppContext: state.appContext,
            spacebarDragGestureHandler: services.spacebarDragGestureHandler,
        )

        services.actionHandler = handler
        actionHandler = handler

        handler.composingManager.setContextSink(state.keyboardContext)
        handler.composingManager.delegate = self
        handler.nextWordController.contextUpdater = handler
        // Captures the controller, not the handler, so it forms no cycle
        // (`cleanupServices` releases the handler by dropping it).
        let nextWordController = handler.nextWordController
        handler.composingManager.nextWordContext = { nextWordController.requestContext() }

        // 4. Connect TaigiAutocompleteService with handler (requires handler already created)
        wireTaigiAutocompleteProviders(from: services.autocompleteService, to: handler)

        // 5. Initialize tracking vars so syncSettings() doesn't false-trigger on first call
        lastInputMode = keyboardSettings.inputMode
        lastKeyboardLayoutType = keyboardSettings.keyboardLayoutType
        lastActiveCustomLayout = keyboardSettings.activeCustomLayout
        lastResolvedKeyHeightScale = keyboardSettings
            .resolvedAppearance(for: state.keyboardContext.colorScheme).keyHeightScale
        lastCandidateDisplayMode = state.keyboardContext.candidateDisplayMode
        lastSplitGapFraction = currentSplitGapFraction
    }

    /// Called at initial setup and from syncSettings() when input mode changes.
    func setupAutocompleteServiceForCurrentMode() {
        if keyboardSettings.inputMode == .english {
            let autocompleteService = EnglishAutocompleteService()
            let settings = keyboardSettings
            autocompleteService.isNextWordEnabled = { settings.isEnglishNextWordEnabled }
            services.autocompleteService = autocompleteService
            loadUserLexicon(into: autocompleteService)
            // Settings-change path, as for the Taigi service below.
            if let handler = actionHandler {
                wireTaigiAutocompleteProviders(from: autocompleteService, to: handler)
            }
            setupLogger.debug("[AUTOCOMPLETE] Using EnglishAutocompleteService")
        } else {
            let autocompleteService = TaigiAutocompleteService()
            services.autocompleteService = autocompleteService

            // Settings-change path: the handler already exists, so wire the provider now.
            // Initial-build path: setupCoreServices() wires it once the handler is built.
            if let handler = actionHandler {
                wireTaigiAutocompleteProviders(from: autocompleteService, to: handler)
            }
            setupLogger.debug("[AUTOCOMPLETE] Using TaigiAutocompleteService for mode: \(keyboardSettings.inputMode.rawValue)")
        }
        // Note: KeyboardKit's services.autocompleteService didSet automatically
        // syncs handler.autocompleteService — no manual sync needed.
    }

    /// Hands the system's supplementary lexicon (contact names, Text Replacement shortcuts) to
    /// the English service, which leaves those words uncorrected and offers their expansions.
    /// The system answers later and on a queue of its choosing; a service replaced meanwhile
    /// is gone and takes nothing.
    private func loadUserLexicon(into service: EnglishAutocompleteService) {
        requestSupplementaryLexicon { [weak service] lexicon in
            let entries = lexicon.entries.map { entry in
                EnglishUserLexicon.Entry(userInput: entry.userInput, documentText: entry.documentText)
            }
            DispatchQueue.main.async {
                service?.setUserLexicon(EnglishUserLexicon(entries: entries))
            }
        }
    }

    /// Connects the Taigi composing provider to `TaigiAutocompleteService`. Called from
    /// `setupCoreServices()` once the handler exists, and again from
    /// `setupAutocompleteServiceForCurrentMode()` when a settings change rebuilds the service.
    /// The English service gets no composing provider; the handler takes it as the one that
    /// answers auto-corrections on Space, and drops it when a Taigi service comes in.
    func wireTaigiAutocompleteProviders(
        from service: any KeyboardKit.AutocompleteService,
        to handler: ActionHandler,
    ) {
        let englishService = service as? EnglishAutocompleteService
        handler.englishAutocorrector = englishService
        englishService?.swipeAlternatives = handler.swipeAlternatives
        guard let taigiService = service as? TaigiAutocompleteService else { return }
        taigiService.setComposingManager(handler.composingManager)
        taigiService.swipeAlternatives = handler.swipeAlternatives
    }

    /// Re-read settings from App Group UserDefaults.
    /// @AppStorage didSet doesn't fire for changes from an external process,
    /// so this is triggered via UserDefaults.didChangeNotification.
    func syncSettings() {
        // A theme switch can flip the forced appearance; apply it before anything re-renders.
        applyForcedInterfaceStyle()
        var needsAutocompleteReset = false

        // Check if input mode changed; if so, recreate AutocompleteService
        let currentInputMode = keyboardSettings.inputMode
        if lastInputMode != currentInputMode {
            let previousMode = lastInputMode?.rawValue ?? "nil"
            setupLogger.debug("[SETTINGS] InputMode changed: \(previousMode) -> \(currentInputMode.rawValue)")
            // v3.5.8 Phase 7B (Codex Fork F) — clear stale Continuous-input
            // state before swapping the AutocompleteService. POJ↔TL↔TPS uses
            // distinct Phase::Continuous { raw } byte conventions, so leftover
            // pending bytes would mis-align consumed-span offsets returned by
            // the new mode's FetchAtPos calls. `bumpGeneration` then causes
            // any in-flight engine call to be silently dropped at the FFI
            // boundary (`engine/composing/src/handle.rs:61-65`).
            actionHandler?.composingManager.reset()
            actionHandler?.clearCompositionAutoSpaceArm()
            actionHandler?.composingManager.bumpGeneration()
            lastInputMode = currentInputMode
            setupAutocompleteServiceForCurrentMode()
            needsAutocompleteReset = true
        }

        // Check if keyboard layout type changed
        let currentLayoutType = keyboardSettings.keyboardLayoutType
        if lastKeyboardLayoutType != currentLayoutType {
            let previousLayout = lastKeyboardLayoutType.map { String(describing: $0) } ?? "nil"
            setupLogger.debug("[SETTINGS] LayoutType changed: \(previousLayout) -> \(String(describing: currentLayoutType))")
            lastKeyboardLayoutType = currentLayoutType
            needsAutocompleteReset = true
        }

        if needsAutocompleteReset {
            state.autocompleteContext.reset()
        }

        // Rebuild the keyboard view when the active/edited theme changes row height.
        // Row height is baked into the layout (built once in createKeyboardView);
        // colors / font / corner update in place via TaigiKeyboardView, but height
        // needs a fresh layout. Gate on the RESOLVED key-height so switching between
        // two same-height themes (or any non-height change) never rebuilds.
        let currentKeyHeightScale = keyboardSettings
            .resolvedAppearance(for: state.keyboardContext.colorScheme).keyHeightScale
        if lastResolvedKeyHeightScale != currentKeyHeightScale {
            setupLogger.debug("[SETTINGS] Key height changed: \(lastResolvedKeyHeightScale.map { String($0) } ?? "nil") -> \(currentKeyHeightScale) — rebuilding keyboard view")
            lastResolvedKeyHeightScale = currentKeyHeightScale
            viewWillSetupKeyboardView()
        }

        // Candidate Display decides whether the 文/A key is in the layout (dropped under
        // Hanji with Romanization / Romanization Only). The in-keyboard picker already re-renders through
        // `KeyboardContext.candidateDisplayMode`; a host-app change only lands
        // here, so nudge the same context path — NOT a view rebuild, which would
        // tear down an open overlay when this fires for an in-process write.
        let currentCandidateDisplayMode = state.keyboardContext.candidateDisplayMode
        if lastCandidateDisplayMode != currentCandidateDisplayMode {
            setupLogger.debug("[SETTINGS] CandidateDisplayMode changed: \(lastCandidateDisplayMode?.rawValue ?? "nil") -> \(currentCandidateDisplayMode.rawValue)")
            lastCandidateDisplayMode = currentCandidateDisplayMode
            state.keyboardContext.notifyDisplayChange()
        }

        // A custom layout's keys are baked into the layout too: picking one, editing the active
        // one, or TPS suspending it re-renders through the same context path (no composition reset).
        let currentCustomLayout = keyboardSettings.activeCustomLayout
        if lastActiveCustomLayout != currentCustomLayout {
            setupLogger.debug("[SETTINGS] Custom layout changed: \(currentCustomLayout?.id.uuidString ?? "nil")")
            lastActiveCustomLayout = currentCustomLayout
            state.keyboardContext.notifyDisplayChange()
        }

        // A change of the Split Keyboard setting, from the host app or the in-keyboard settings
        // panel; size changes come through `viewDidLayoutSubviews` instead. Same context path, no composition reset.
        refreshSplitKeyboardIfNeeded()
        // The space-bar flick switch (off by default), set in the host app.
        refreshSpaceFlickIfNeeded()

        // The experimental Swipe Typing switch, from the host app or the in-keyboard settings panel.
        refreshSwipeTypingIfNeeded()

        // Auto-cap off → drop a pending uppercase. The case KeyboardKit sets itself is guarded
        // by the FIXME: layers in KeyboardViewController and ActionHandler.tryChangeKeyboardCase.
        let isAutoCap = state.keyboardContext.settings.isAutocapitalizationEnabled

        setupLogger.debug("[AUTOCAP][SYNC] isAutoCap=\(isAutoCap) keyboardCase=\(String(describing: state.keyboardContext.keyboardCase))")

        if !isAutoCap {
            setPreferredKeyboardCase()
        }
    }
}
