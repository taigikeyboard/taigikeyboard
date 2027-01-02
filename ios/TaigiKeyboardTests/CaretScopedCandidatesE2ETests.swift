import KeyboardKit
import SwiftUI
@testable import TaigiKeyboard
import UIKit
import XCTest

/// End-to-end iOS Simulator tests (and optional screenshot generator) for caret-scoped
/// candidates (#1687 / PR #1688), backed by the real `RustTaigi.xcframework` and production
/// dictionaries.
///
/// Ordinary test runs execute every assertion without writing any PNGs. Set
/// `TEST_RUNNER_CARET_E2E_SCREENSHOT_DIR` on `xcodebuild` to also render the 7 verification
/// screenshots showing the live editor text/caret strip above `TaigiKeyboardView` (GoodTaigi).
@MainActor
final class CaretScopedCandidatesE2ETests: XCTestCase {
    private static let screenshotDirectoryEnvironmentKey = "CARET_E2E_SCREENSHOT_DIR"
    private static let renderScale: CGFloat = 3
    private static let initialWindowHeight: CGFloat = 760
    private static let bottomInset: CGFloat = 4.5
    private static let lightBackdrop = UIColor(red: 0xCA / 255, green: 0xD2 / 255, blue: 0xDF / 255, alpha: 1)

    private static var didInstallDictionaries = false

    private var savedSettingsDomain: [String: Any]?
    private var didSnapshotSettings = false
    private var manager: ComposingManager!
    private var service: TaigiAutocompleteService!
    private var editor: HostEditorSpy!
    private var autocompleteContext: AutocompleteContext!

    private final class HostEditorSpy: ComposingDelegate {
        var committed = ""
        var preedit = ""
        var preeditCaretUtf16 = 0
        var effects: [RustEngineBridge.ComposingTransition.Effect] = []

        var displayWithCaret: String {
            let utf16Units = Array(preedit.utf16)
            let clamped = max(0, min(preeditCaretUtf16, utf16Units.count))
            let before = String(decoding: utf16Units.prefix(clamped), as: UTF16.self)
            let after = String(decoding: utf16Units.dropFirst(clamped), as: UTF16.self)
            return "\(committed)\(before)|\(after)"
        }

        func splitPreedit() -> (before: String, after: String) {
            let utf16Units = Array(preedit.utf16)
            let clamped = max(0, min(preeditCaretUtf16, utf16Units.count))
            return (
                String(decoding: utf16Units.prefix(clamped), as: UTF16.self),
                String(decoding: utf16Units.dropFirst(clamped), as: UTF16.self),
            )
        }

        func execute(_ effect: RustEngineBridge.ComposingTransition.Effect) {
            effects.append(effect)
            switch effect {
            case let .updatePreedit(text, caret):
                preedit = text
                preeditCaretUtf16 = caret ?? text.utf16.count
            case .clearPreeditWithoutCommit:
                preedit = ""
                preeditCaretUtf16 = 0
            case let .commitTextReplacingPreedit(text):
                committed += text
                preedit = ""
                preeditCaretUtf16 = 0
            case .clearCandidates, .refreshCandidates, .resetCandidateContext, .nextWordDecided:
                break
            }
        }
    }

    override func setUp() async throws {
        try await super.setUp()
        try Self.installProductionDictionaries()

        let defaults = SharedSettings.sharedUserDefaults
        savedSettingsDomain = defaults.persistentDomain(forName: SharedSettings.appGroupId)
        didSnapshotSettings = true
        defaults.removePersistentDomain(forName: SharedSettings.appGroupId)
        SharedSettings.shared.inputMode = .tl
        SharedSettings.shared.selectGoodTaigi(.tl)

        XCTAssertTrue(SharedSettings.shared.isHanjiFirst, "factory default is Hanji-first")
        XCTAssertEqual(SharedSettings.shared.candidateDisplayMode, .sideBySide)
        XCTAssertEqual(SharedSettings.shared.inputMode, .tl)

        manager = ComposingManager()
        service = TaigiAutocompleteService()
        editor = HostEditorSpy()
        autocompleteContext = KeyboardState().autocompleteContext
        autocompleteContext.settings.suggestionsDisplayCount = 100
        manager.delegate = editor
        service.setComposingManager(manager)
        manager.reset()
        editor.effects.removeAll()
    }

    override func tearDown() async throws {
        manager?.reset()
        if didSnapshotSettings {
            let defaults = SharedSettings.sharedUserDefaults
            if let savedSettingsDomain {
                defaults.setPersistentDomain(savedSettingsDomain, forName: SharedSettings.appGroupId)
            } else {
                defaults.removePersistentDomain(forName: SharedSettings.appGroupId)
            }
            savedSettingsDomain = nil
            didSnapshotSettings = false
        }
        manager = nil
        service = nil
        editor = nil
        autocompleteContext = nil
        try await super.tearDown()
    }

    // MARK: - Full interactive flow & screenshots

    func testCaretScopedCandidatesFullFlowAndScreenshots() async throws {
        let screenshotDir = ProcessInfo.processInfo.environment[Self.screenshotDirectoryEnvironmentKey]
            .flatMap { $0.isEmpty ? nil : URL(fileURLWithPath: $0, isDirectory: true) }

        if screenshotDir != nil {
            guard UIDevice.current.userInterfaceIdiom == .phone else {
                return XCTFail("run screenshot capture on an iPhone simulator")
            }
        }

        // 1. Full tail: guabeh|
        manager.startComposing(with: "guabeh")
        var suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "guabeh|")
        XCTAssertEqual(manager.rawInput, "guabeh")
        XCTAssertEqual(manager.rawCaretBytes, 6)
        XCTAssertFalse(suggestions.isEmpty, "expected full-tail candidates for guabeh")
        try captureIfEnabled("ios-1-full-tail.png", title: "1 · Full tail", suggestions: suggestions, to: screenshotDir)

        // 2. Caret prefix: gua|beh
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "gua|beh")
        XCTAssertEqual(manager.rawCaretBytes, 3)
        XCTAssertTrue(
            containsHanji("我", in: suggestions) || containsHanji("外", in: suggestions),
            "expected gua candidates to include 我 or 外, got \(describe(suggestions))",
        )
        XCTAssertFalse(
            containsHanji("欲", in: suggestions),
            "gua-scoped candidates must not include beh candidate 欲: \(describe(suggestions))",
        )
        try captureIfEnabled("ios-2-caret-prefix.png", title: "2 · Caret prefix", suggestions: suggestions, to: screenshotDir)

        // 3. Caret zero with nothing nailed: |guabeh
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "|guabeh")
        XCTAssertEqual(manager.rawCaretBytes, 0)
        XCTAssertTrue(
            suggestions.isEmpty,
            "caret at 0 with nothing nailed must yield empty candidates, got \(describe(suggestions))",
        )
        try captureIfEnabled("ios-3-caret-zero.png", title: "3 · Caret at 0 (empty)", suggestions: suggestions, to: screenshotDir)

        // 4. Move back to gua|beh, pick 我 -> 我beh|
        XCTAssertTrue(manager.moveCaret(.right, steps: 3))
        suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "gua|beh")
        let guaSelfPick = try pick(hanji: "我", from: suggestions)
        XCTAssertEqual(manager.commitContinuous(guaSelfPick), .nailed)
        suggestions = try await refreshCandidates()
        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "beh")
        XCTAssertEqual(manager.composingText, "我beh")
        XCTAssertEqual(manager.rawCaretBytes, 3)
        XCTAssertEqual(editor.displayWithCaret, "我beh|")
        XCTAssertTrue(
            containsHanji("欲", in: suggestions),
            "expected beh-scoped candidates to include 欲, got \(describe(suggestions))",
        )
        try captureIfEnabled("ios-4-nailed-tail.png", title: "4 · Nailed tail", suggestions: suggestions, to: screenshotDir)

        // 5. Move caret to 0 with 我 nailed: 我|beh (LastNailedSegment = gua)
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        suggestions = try await refreshCandidates()
        XCTAssertEqual(manager.rawInput, "beh")
        XCTAssertEqual(manager.rawCaretBytes, 0)
        XCTAssertEqual(editor.displayWithCaret, "我|beh")
        XCTAssertTrue(
            containsHanji("外", in: suggestions),
            "expected reselection candidates for nailed gua to include 外, got \(describe(suggestions))",
        )
        try captureIfEnabled("ios-5-nailed-reselect.png", title: "5 · Nailed reselect", suggestions: suggestions, to: screenshotDir)

        // 6. All-nailed empty tail: move to 我beh|, delete beh -> 我| (rawInput == "", isComposing == true)
        XCTAssertTrue(manager.moveCaret(.right, steps: 3))
        for _ in 0 ..< 3 {
            manager.deleteBackward()
        }
        suggestions = try await refreshCandidates()
        XCTAssertTrue(manager.isComposing, "deleting pending tail must stay composing with 我 nailed")
        XCTAssertEqual(manager.rawInput, "")
        XCTAssertEqual(manager.composingText, "我")
        XCTAssertEqual(manager.rawCaretBytes, 0)
        XCTAssertEqual(editor.displayWithCaret, "我|")
        XCTAssertTrue(
            containsHanji("外", in: suggestions),
            "all-nailed state must still list reselection candidates (expected 外), got \(describe(suggestions))",
        )

        let idleSpaceLabels = try XCTUnwrap(RustEngineBridge.goodTaigi(goodTaigiStroke(key: -1, raw: "", composing: false))).labels
        let allNailedLabels = try XCTUnwrap(RustEngineBridge.goodTaigi(goodTaigiStroke(key: -1, raw: "", composing: true))).labels
        XCTAssertEqual(idleSpaceLabels[14 * 9], "␣")
        XCTAssertEqual(allNailedLabels[14 * 9], "⇥", "GoodTaigi space key must stay in candidate mode when all-nailed")
        XCTAssertEqual(
            RustEngineBridge.goodTaigi(goodTaigiStroke(key: 14, raw: "", composing: true, path: [0, 0, 0, 0, 0, 80]))?.action,
            "next",
        )
        XCTAssertEqual(
            RustEngineBridge.goodTaigi(goodTaigiStroke(key: 14, raw: "", composing: true, path: [0, 0, 0, 0, 0, 350]))?.action,
            "choose",
        )
        XCTAssertEqual(
            RustEngineBridge.goodTaigi(goodTaigiStroke(key: 14, raw: "", composing: true, path: [0, 0, 0, 30, 0, 80]))?.action,
            "cursor",
        )
        try captureIfEnabled(
            "ios-6-all-nailed-goodtaigi.png",
            title: "6 · All-nailed GoodTaigi (⇥)",
            suggestions: suggestions,
            to: screenshotDir,
        )

        // 7. Return to 我|beh, reselect 外 -> 外beh|, pick 欲 -> finalized 外欲
        for char in ["b", "e", "h"] {
            manager.appendCharacter(char)
        }
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "我|beh")
        let guaOuterPick = try pick(hanji: "外", from: suggestions)
        XCTAssertEqual(manager.commitContinuous(guaOuterPick), .nailed)
        suggestions = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "外beh|")

        let behWantPick = try pick(hanji: "欲", from: suggestions)
        let finalOutcome = manager.commitContinuous(behWantPick)
        guard case .finalized = finalOutcome else {
            return XCTFail("expected .finalized when picking 欲 on 外beh|, got \(finalOutcome)")
        }
        suggestions = try await refreshCandidates()
        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "")
        XCTAssertEqual(editor.committed, "外欲")
        XCTAssertEqual(editor.preedit, "")
        XCTAssertEqual(editor.displayWithCaret, "外欲|")
        XCTAssertTrue(suggestions.isEmpty)
        XCTAssertTrue(autocompleteContext.suggestions.isEmpty)
        try captureIfEnabled("ios-7-finalized.png", title: "7 · Finalized", suggestions: suggestions, to: screenshotDir)
    }

    // MARK: - Un-nail paths

    func testUnnailViaMoveCaretLeftAndDeleteBackward() async throws {
        // Path A: moveCaret(.left) at 我|beh -> gua|beh
        try await setupNailedSelfBeforeBeh()
        XCTAssertTrue(manager.moveCaret(.left))
        let moveLeftCandidates = try await refreshCandidates()
        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "guabeh")
        XCTAssertEqual(manager.composingText, "guabeh")
        XCTAssertEqual(manager.rawCaretBytes, 3)
        XCTAssertEqual(editor.displayWithCaret, "gua|beh")
        XCTAssertTrue(containsHanji("我", in: moveLeftCandidates) || containsHanji("外", in: moveLeftCandidates))
        XCTAssertFalse(containsHanji("欲", in: moveLeftCandidates))

        // Path B: deleteBackward() at 我|beh -> gua|beh
        manager.reset()
        editor.committed = ""
        editor.preedit = ""
        editor.preeditCaretUtf16 = 0
        editor.effects.removeAll()

        try await setupNailedSelfBeforeBeh()
        manager.deleteBackward()
        let deleteCandidates = try await refreshCandidates()
        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "guabeh")
        XCTAssertEqual(manager.composingText, "guabeh")
        XCTAssertEqual(manager.rawCaretBytes, 3)
        XCTAssertEqual(editor.displayWithCaret, "gua|beh")
        XCTAssertTrue(containsHanji("我", in: deleteCandidates) || containsHanji("外", in: deleteCandidates))
        XCTAssertFalse(containsHanji("欲", in: deleteCandidates))
    }

    // MARK: - Hidden tone digit disambiguation

    func testHiddenToneDigitDisambiguation() async throws {
        manager.startComposing(with: "ka2")
        let endCandidates = try await refreshCandidates()
        let endCaret = manager.rawCaretBytes
        let endToken = try XCTUnwrap(endCandidates.first?.additionalInfo["listingToken"].flatMap(UInt64.init))
        XCTAssertEqual(endCaret, 3)

        XCTAssertTrue(manager.moveCaret(.left))
        let beforeToneCandidates = try await refreshCandidates()
        let beforeToneCaret = manager.rawCaretBytes
        let beforeToneToken = try XCTUnwrap(beforeToneCandidates.first?.additionalInfo["listingToken"].flatMap(UInt64.init))
        XCTAssertEqual(beforeToneCaret, 2)

        XCTAssertNotEqual(endCaret, beforeToneCaret)
        XCTAssertNotEqual(endToken, beforeToneToken, "ka2| and ka|2 must produce distinct listing tokens")
        let endSet = Set(endCandidates.compactMap { $0.additionalInfo["canonicalTl"] })
        let beforeToneSet = Set(beforeToneCandidates.compactMap { $0.additionalInfo["canonicalTl"] })
        XCTAssertNotEqual(
            endSet,
            beforeToneSet,
            "ka2| and ka|2 must scope to different candidate sets (end=\(endSet), beforeTone=\(beforeToneSet))",
        )
    }

    // MARK: - Stale listing token rejection

    func testStaleListingTokenRejectedWithoutMutation() async throws {
        manager.startComposing(with: "guabeh")
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        let guaCandidates = try await refreshCandidates()
        let guaSelfPick = try pick(hanji: "我", from: guaCandidates)
        XCTAssertEqual(manager.commitContinuous(guaSelfPick), .nailed)

        // Fetch beh / 欲 at 我beh|
        let tailCandidates = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "我beh|")
        let staleWantPick = try pick(hanji: "欲", from: tailCandidates)
        XCTAssertNotNil(staleWantPick.listingToken, "fresh tail pick must carry a listing token")

        // Move caret to 我|beh so staleWantPick is now stale
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        _ = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "我|beh")

        let beforeIsComposing = manager.isComposing
        let beforeRaw = manager.rawInput
        let beforeComposing = manager.composingText
        let beforeCaret = manager.rawCaretBytes
        let beforeDisplay = editor.displayWithCaret
        editor.effects.removeAll()

        let outcome = manager.commitContinuous(staleWantPick)
        XCTAssertEqual(outcome, .ignored)
        XCTAssertTrue(editor.effects.isEmpty, "stale pick must emit zero effects, got \(editor.effects)")
        XCTAssertEqual(manager.isComposing, beforeIsComposing)
        XCTAssertEqual(manager.rawInput, beforeRaw)
        XCTAssertEqual(manager.composingText, beforeComposing)
        XCTAssertEqual(manager.rawCaretBytes, beforeCaret)
        XCTAssertEqual(editor.displayWithCaret, beforeDisplay)
    }

    // MARK: - Atomic editBoundaryBeforeSuffix

    func testEditBoundaryBeforeSuffixAtomicInsertAndRemove() {
        manager.startComposing(with: "tho2ang5")
        XCTAssertEqual(manager.rawInput, "tho2ang5")
        XCTAssertEqual(manager.rawCaretBytes, "tho2ang5".utf8.count)
        XCTAssertTrue(manager.isCaretAtEnd)

        XCTAssertTrue(manager.editBoundaryBeforeSuffix("ang5", remove: false))
        XCTAssertEqual(manager.rawInput, "tho2-ang5")
        XCTAssertEqual(manager.rawCaretBytes, "tho2-ang5".utf8.count)
        XCTAssertTrue(manager.isCaretAtEnd)

        XCTAssertTrue(manager.editBoundaryBeforeSuffix("ang5", remove: true))
        XCTAssertEqual(manager.rawInput, "tho2ang5")
        XCTAssertEqual(manager.rawCaretBytes, "tho2ang5".utf8.count)
        XCTAssertTrue(manager.isCaretAtEnd)
    }

    // MARK: - Helpers

    private static func installProductionDictionaries() throws {
        RustEngineBridge.install()
        guard !didInstallDictionaries else { return }

        let bundle = ResourceBundleResolver.dictionaryBundle
        let fstURL = try XCTUnwrap(bundle.url(forResource: "dictionary", withExtension: "fst"), "dictionary.fst missing in \(bundle.bundlePath)")
        let dictBinURL = try XCTUnwrap(bundle.url(forResource: "dictionary", withExtension: "bin"), "dictionary.bin missing in \(bundle.bundlePath)")
        let assocBinURL = try XCTUnwrap(bundle.url(forResource: "association", withExtension: "bin"), "association.bin missing in \(bundle.bundlePath)")
        let syllablesURL = try XCTUnwrap(bundle.url(forResource: "syllables", withExtension: "fst"), "syllables.fst missing in \(bundle.bundlePath)")

        let stats = try XCTUnwrap(
            RustEngineBridge.lexiconInstall(
                triePath: fstURL.path,
                dictionaryBinPath: dictBinURL.path,
                associationBinPath: assocBinURL.path,
                dictionaryVersion: 1,
                syllableInventoryPath: syllablesURL.path,
            ),
            "lexiconInstall returned nil for \(bundle.bundlePath)",
        )
        XCTAssertGreaterThan(stats.dictionaryRecordCount, 0)
        XCTAssertGreaterThan(stats.prefixIndexEntryCount, 0)
        didInstallDictionaries = true
    }

    private func setupNailedSelfBeforeBeh() async throws {
        manager.startComposing(with: "guabeh")
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        let suggestions = try await refreshCandidates()
        let selfPick = try pick(hanji: "我", from: suggestions)
        XCTAssertEqual(manager.commitContinuous(selfPick), .nailed)
        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        _ = try await refreshCandidates()
        XCTAssertEqual(editor.displayWithCaret, "我|beh")
    }

    private func refreshCandidates() async throws -> [AutocompleteSuggestion] {
        guard manager.isComposing else {
            autocompleteContext.suggestionsFromService = []
            return []
        }
        let queryText = manager.rawInput.isEmpty ? manager.composingText : manager.rawInput
        let result = try await service.autocomplete(text: queryText, in: .current)
        autocompleteContext.suggestionsFromService = result.suggestions
        XCTAssertEqual(
            autocompleteContext.suggestions.count,
            min(result.suggestions.count, autocompleteContext.settings.suggestionsDisplayCount),
        )
        return result.suggestions
    }

    private func containsHanji(_ hanji: String, in suggestions: [AutocompleteSuggestion]) -> Bool {
        suggestions.contains { $0.additionalInfo["hanji"] == hanji }
    }

    private func pick(hanji: String, from suggestions: [AutocompleteSuggestion]) throws -> RustEngineBridge.ContinuousPick {
        let suggestion = try XCTUnwrap(
            suggestions.first { $0.additionalInfo["hanji"] == hanji },
            "missing candidate hanji=\(hanji) in \(describe(suggestions))",
        )
        return try XCTUnwrap(
            ActionHandler.continuousPick(for: suggestion),
            "failed to build ContinuousPick from \(suggestion.additionalInfo)",
        )
    }

    private func describe(_ suggestions: [AutocompleteSuggestion]) -> String {
        suggestions.prefix(12).map { item in
            let hanji = item.additionalInfo["hanji"] ?? "-"
            let roman = item.additionalInfo["roman"] ?? item.text
            return "\(hanji)/\(roman)"
        }.joined(separator: ", ")
    }

    private func goodTaigiStroke(
        key: Int32,
        raw: String,
        composing: Bool,
        path: [Int32] = [],
    ) -> Taigi_Engine_GoodTaigiStroke {
        var stroke = Taigi_Engine_GoodTaigiStroke()
        stroke.key = key
        stroke.mode = InputMode.tl.rawValue
        stroke.raw = raw
        stroke.composing = composing
        stroke.path = path
        return stroke
    }

    // MARK: - Screenshot Rendering

    private struct HostHeaderStrip: View {
        let title: String
        let detail: String
        let committed: String
        let preeditBefore: String
        let preeditAfter: String

        var body: some View {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    Text(title)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.primary)
                    Spacer(minLength: 8)
                    Text(detail)
                        .font(.system(.caption2, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.75)
                }

                editorText
                    .font(.system(size: 24, weight: .regular))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(Color(.systemBackground), in: RoundedRectangle(cornerRadius: 10))
                    .overlay(
                        RoundedRectangle(cornerRadius: 10)
                            .strokeBorder(Color(.separator), lineWidth: 0.75),
                    )
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Color(.systemGroupedBackground))
            .overlay(alignment: .bottom) {
                Divider()
            }
        }

        private var editorText: some View {
            HStack(spacing: 0) {
                Text(committed)
                    .foregroundStyle(.primary)
                Text(preeditBefore)
                    .foregroundStyle(.primary)
                    .underline(true, color: .accentColor)
                Text(verbatim: "|")
                    .fontWeight(.bold)
                    .foregroundStyle(.blue)
                Text(preeditAfter)
                    .foregroundStyle(.primary)
                    .underline(true, color: .accentColor)
            }
        }
    }

    private func captureIfEnabled(
        _ filename: String,
        title: String,
        suggestions: [AutocompleteSuggestion],
        to directory: URL?,
    ) throws {
        guard let directory else { return }
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)

        let screenSize = UIScreen.main.bounds.size
        let portraitSize = CGSize(width: min(screenSize.width, screenSize.height), height: max(screenSize.width, screenSize.height))
        let renderWidth = portraitSize.width

        let state = KeyboardState()
        let ctx = state.keyboardContext
        if ctx.isLiquidGlassAvailable {
            ctx.isLiquidGlassEnabled = true
        }
        ctx.screenSize = portraitSize
        ctx.interfaceOrientation = .portrait
        ctx.colorScheme = .light
        state.autocompleteContext.settings.suggestionsDisplayCount = 100
        state.autocompleteContext.suggestionsFromService = suggestions

        let appearance = ThemeResolver.resolved(themeId: ThemeId.default, colorScheme: .light, userThemes: [])
        let services = KeyboardServices(state: state)
        let layout = CustomLayoutService().keyboardLayout(for: ctx, appearance: appearance)
        let env = ThemePreviewEnvironment(appearance: appearance, appliesThemeShadow: false)
        let preeditParts = editor.splitPreedit()
        let detail = "raw=\"\(manager.rawInput)\" caret=\(manager.rawCaretBytes) composing=\(manager.isComposing) cands=\(suggestions.count)"

        let rootView = VStack(spacing: 0) {
            HostHeaderStrip(
                title: title,
                detail: detail,
                committed: editor.committed,
                preeditBefore: preeditParts.before,
                preeditAfter: preeditParts.after,
            )

            TaigiKeyboardView(
                settings: env,
                services: services,
                layout: layout,
                emojiKeyboardView: { AnyView(EmptyView()) },
                calloutStyle: .taigi(for: env.fontType),
                autocompleteContext: state.autocompleteContext,
                keyboardContext: ctx,
                controllerContext: state.controllerContext,
                composingManager: manager,
                onSuggestionTap: { _ in },
                onTranslateToggle: {},
                onCandidateDisplayModeChange: { _ in },
                initialInputMode: .tl,
                showsGoodTaigi: true,
            )
            .keyboardState(state)
            .background(Color(Self.lightBackdrop))
        }
        .environment(\.colorScheme, .light)

        let host = UIHostingController(rootView: rootView)
        host.view.backgroundColor = Self.lightBackdrop
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: renderWidth, height: Self.initialWindowHeight))
        window.overrideUserInterfaceStyle = .light
        window.rootViewController = host
        window.isHidden = false
        defer { window.isHidden = true }

        RunLoop.main.run(until: Date().addingTimeInterval(0.8))
        let fittingSize = host.sizeThatFits(in: CGSize(width: renderWidth, height: .greatestFiniteMagnitude))
        window.frame = CGRect(x: 0, y: 0, width: renderWidth, height: fittingSize.height + Self.bottomInset)
        host.view.frame = window.bounds
        RunLoop.main.run(until: Date().addingTimeInterval(0.25))
        host.view.layoutIfNeeded()

        let bounds = host.view.bounds
        let format = UIGraphicsImageRendererFormat()
        format.scale = Self.renderScale
        format.preferredRange = .standard
        format.opaque = true
        var isCaptured = false
        let image = UIGraphicsImageRenderer(bounds: bounds, format: format).image { _ in
            isCaptured = host.view.drawHierarchy(in: bounds, afterScreenUpdates: true)
        }
        guard isCaptured else {
            return XCTFail("drawHierarchy captured no image for \(filename)")
        }

        let outputURL = directory.appendingPathComponent(filename)
        try XCTUnwrap(image.pngData()).write(to: outputURL)
        print("caret_e2e.screenshot path=\(outputURL.path) px=\(Int(image.size.width * image.scale))x\(Int(image.size.height * image.scale))")
    }
}
