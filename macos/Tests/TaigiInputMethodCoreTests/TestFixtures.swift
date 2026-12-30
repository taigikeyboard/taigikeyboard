// Shared test support: repository paths, generation isolation, one lexicon
// install, and the doubles and factories every composing suite needs.

import AppKit
import CoreText
@testable import TaigiInputMethodCore
import XCTest

/// `#filePath` is confined to this file. Production code resolves its data
/// relative to the running bundle; only the tests, which run outside any bundle,
/// need to know where the repository keeps its copies.
enum TestFixtures {
    /// `<repo>/assets/dictionaries` — the shared artifact directory `bundle-app.sh`
    /// copies into the assembled `.app`.
    static let dictionaryDirectory = repositoryRoot
        .appendingPathComponent("assets/dictionaries")

    /// The candidate-window metrics a fresh install renders at — what any
    /// suite exercising a cell or its measurement should use, unless the case
    /// is specifically about a non-default size.
    static let defaultCandidateMetrics = CandidateMetrics(
        appearance: .native,
        fontSelection: .builtIn(SettingsStore.Keys.fontType.defaultValue),
    )

    /// One panel of each layout, at the default metrics — what a suite
    /// asserting a property EVERY layout must hold walks over.
    @MainActor
    static func candidatePanels(style: CandidateWindowStyle = .sequoia) -> [CandidateBasePanel] {
        [
            HorizontalCandidatePanel(style: style, metrics: defaultCandidateMetrics),
            VerticalCandidatePanel(style: style, metrics: defaultCandidateMetrics),
            ExpandableCandidatePanel(style: style, metrics: defaultCandidateMetrics),
            ExpandableCandidatePanel(style: style, metrics: defaultCandidateMetrics, axis: .column),
        ]
    }

    /// A panel's laid-out cells, in reading order: left to right, top to
    /// bottom. The panels keep their own cell arrays private, so a suite that
    /// asserts about what is DRAWN walks the view tree.
    ///
    /// Read in each cell's own superview, whose flippedness says which way its
    /// rows run — the row containers are flipped (row 0 at `y == 0`) while the
    /// window's content view is not.
    @MainActor
    static func candidateCells(in panel: CandidateBasePanel) -> [CandidateItemView] {
        func topDownY(_ item: CandidateItemView) -> CGFloat {
            item.superview?.isFlipped == false ? -item.frame.origin.y : item.frame.origin.y
        }
        return descendants(of: panel, as: CandidateItemView.self)
            .filter { !$0.isHidden }
            .sorted {
                topDownY($0) == topDownY($1)
                    ? $0.frame.origin.x < $1.frame.origin.x
                    : topDownY($0) < topDownY($1)
            }
    }

    /// Every view of type `T` in `panel`'s view tree, in tree order — the
    /// walk every suite that asserts about what a panel DRAWS starts from.
    @MainActor
    static func descendants<T: NSView>(of panel: CandidateBasePanel, as type: T.Type) -> [T] {
        guard let root = panel.contentView else { return [] }
        return descendants(of: root, as: type)
    }

    /// Every view of type `T` under `root`, in tree order.
    @MainActor
    static func descendants<T: NSView>(of root: NSView, as _: T.Type) -> [T] {
        if let match = root as? T {
            return [match]
        }
        return root.subviews.flatMap { descendants(of: $0, as: T.self) }
    }

    /// `<repo>/assets/fonts/font` — the shared typeface directory every platform
    /// packages from, and the one `bundle-app.sh` copies into the assembled
    /// `.app`'s `ATSApplicationFontsPath`.
    static let fontDirectory = repositoryRoot.appendingPathComponent("assets/fonts/font")

    /// A family the running Mac has installed — the premise of every installed-
    /// typeface case, taken from the live list because no family is guaranteed
    /// on every Mac.
    static func anyInstalledFamily() throws -> String {
        try XCTUnwrap(RegisteredFace.installedFamilies(excluding: []).first, "this Mac reports no installed families")
    }

    /// An installed family with more than one weight, and its weights — taken
    /// from the live list for the same reason.
    static func anyFamilyWithWeights() throws -> (family: String, faces: [RegisteredFace.Face]) {
        let found = RegisteredFace.installedFamilies(excluding: []).lazy
            .map { (family: $0, faces: RegisteredFace.faces(ofFamily: $0)) }
            .first { $0.faces.count > 1 }
        return try XCTUnwrap(found, "this Mac reports no installed family with more than one weight")
    }

    /// Activates the bundled typefaces for this process, and answers which
    /// files failed to.
    ///
    /// The tests run outside any bundle, so Info.plist's
    /// `ATSApplicationFontsPath` — how the shipped app activates these — does
    /// nothing here. Without this, every `NSFont(name:)` for a bundled face
    /// returns nil and every font assertion would pass vacuously against the
    /// system-font fallback.
    ///
    /// Registers the whole directory, which is what `bundle-app.sh` copies —
    /// so a case whose file stopped shipping fails as an unresolvable
    /// PostScript name, in the suite that is about names.
    ///
    /// Registered once for the whole process: Core Text reports a second
    /// registration of the same file as an error, and a suite that ran after
    /// another would see it.
    static let unregisterableFontFiles: [String] = {
        let files = (try? FileManager.default.contentsOfDirectory(
            at: fontDirectory, includingPropertiesForKeys: nil,
        )) ?? []
        return files
            .filter { ["ttf", "otf"].contains($0.pathExtension) }
            .filter { !CTFontManagerRegisterFontsForURL($0 as CFURL, .process, nil) }
            .map(\.lastPathComponent)
    }()

    /// The width of `text` at `size` in the face a fresh install renders in —
    /// what every candidate-measurement expectation is traced against, and
    /// resolved through the same default `defaultCandidateMetrics` uses so the
    /// oracle follows the default rather than pinning today's value of it.
    @MainActor
    static func defaultFontWidth(of text: String, size: CGFloat) -> CGFloat {
        let font = SettingsStore.Keys.fontType.defaultValue.font(ofSize: size)
        return (text as NSString).size(withAttributes: [.font: font]).width
    }

    /// A key-down event carrying `characters`. The ten-argument AppKit
    /// initializer lives here once; every suite that needs a key event is
    /// otherwise a copy of it.
    ///
    /// `charactersIgnoringModifiers` defaults to `characters` because the two
    /// only differ for a chord — which is exactly what a case passing it
    /// separately is testing: Control rewrites the digits it is held with, so
    /// `⌃3` really does arrive as an Escape in `characters`.
    ///
    /// `keyCode` is the hardware key (`KeyEventSnapshot.keyCode`), read only
    /// by the recorder's refusal of a shifted number-row key; `0` — the `a`
    /// key — for everything else, since a chord is identified by the
    /// character its key types.
    static func keyDownEvent(
        characters: String,
        modifiers: NSEvent.ModifierFlags = [],
        charactersIgnoringModifiers: String? = nil,
        keyCode: UInt16 = 0,
        isARepeat: Bool = false,
        windowNumber: Int = 0,
    ) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown,
            location: .zero,
            modifierFlags: modifiers,
            timestamp: 0,
            windowNumber: windowNumber,
            context: nil,
            characters: characters,
            charactersIgnoringModifiers: charactersIgnoringModifiers ?? characters,
            isARepeat: isARepeat,
            keyCode: keyCode,
        ))
    }

    static func flagsChangedEvent(
        keyCode: UInt16,
        modifiers: NSEvent.ModifierFlags,
        timestamp: TimeInterval = 0,
        windowNumber: Int = 0,
    ) throws -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .flagsChanged,
            location: .zero,
            modifierFlags: modifiers,
            timestamp: timestamp,
            windowNumber: windowNumber,
            context: nil,
            characters: "",
            charactersIgnoringModifiers: "",
            isARepeat: false,
            keyCode: keyCode,
        ))
    }

    /// A key-down for one of the six navigation keys: the function-key scalar
    /// under the `.function` flag, which is what AppKit names as the arrow.
    static func arrowKeyDownEvent(
        _ key: NavigationKey,
        modifiers: NSEvent.ModifierFlags = [],
    ) throws -> NSEvent {
        let functionKey: Int = switch key {
        case .leftArrow: NSLeftArrowFunctionKey
        case .rightArrow: NSRightArrowFunctionKey
        case .upArrow: NSUpArrowFunctionKey
        case .downArrow: NSDownArrowFunctionKey
        case .pageUp: NSPageUpFunctionKey
        case .pageDown: NSPageDownFunctionKey
        }
        return try keyDownEvent(
            characters: String(UnicodeScalar(functionKey)!),
            modifiers: modifiers.union(.function),
        )
    }

    /// `<repo>/assets/symbols/desktop-symbols.json` — the symbol picker's table,
    /// which desktop-core compiles in (`symbols.rs`). Read here on its own, so
    /// a controller case also catches a library linked from a stale table.
    static let symbolTableURL = repositoryRoot
        .appendingPathComponent("assets/symbols/desktop-symbols.json")

    /// `<repo>/macos/crates/taigi-macos-ffi/fixtures/chord_rules.tsv` — the
    /// chord-rule table the Swift Shortcuts pane and desktop-core are both
    /// held to (`ChordRulesCrossCheckTests`).
    static let chordRulesURL = repositoryRoot
        .appendingPathComponent("macos/crates/taigi-macos-ffi/fixtures/chord_rules.tsv")

    /// The keystrokes every platform's typing latency check types.
    static let typingLatencyKeysURL = repositoryRoot
        .appendingPathComponent("desktop/crates/taigi-desktop-soak/tests/typing_latency_keys.json")

    /// Every symbol of the shipped table in file order — the picker's list
    /// with nothing recent.
    static func shippedSymbols() throws -> [String] {
        struct Table: Decodable {
            struct Category: Decodable { let symbols: [String] }
            let categories: [Category]
        }
        let data = try Data(contentsOf: symbolTableURL)
        return try JSONDecoder().decode(Table.self, from: data).categories.flatMap(\.symbols)
    }

    /// `client: nil`: IMK rejects anything but a real client proxy here, so a
    /// test double reaches the controller through the callbacks instead — which
    /// is also how the controller learns its client in production.
    static func makeInputController() throws -> TaigiInputController {
        // The core back end sends every request under the process's runtime
        // (`DesktopCoreRuntime.configured`): up, with its lexicon, before any
        // controller types.
        InstalledLexicon.installOnce()
        return try XCTUnwrap(
            TaigiInputController(server: nil, delegate: nil, client: nil),
            "could not construct the controller under test",
        )
    }

    /// An empty directory nothing else in the process is using. Each call gets
    /// its own, so a case that learns something cannot change what the next case
    /// starts from.
    static func scratchDirectory() throws -> URL {
        try UserDataDirectory.created(
            URL(fileURLWithPath: NSTemporaryDirectory())
                .appendingPathComponent("TaigiLearning-\(UUID().uuidString)"),
        )
    }

    /// A display-language store pinned to `language`, over the caller's own defaults suite.
    ///
    /// Every case that asserts on localized chrome needs one: the shared store reads the machine's
    /// real settings, and the device subtag is pinned too so a `.system` case cannot inherit the
    /// language of whoever is running the tests.
    @MainActor
    static func makeDisplayLanguageStore(
        _ language: DisplayLanguage,
        userDefaults: UserDefaults,
        deviceSubtag: String = "zh",
    ) -> DisplayLanguageStore {
        userDefaults.set(language.tag, forKey: SettingsStore.Keys.displayLanguage.name)
        return DisplayLanguageStore(
            settings: SettingsStore(userDefaults: userDefaults),
            deviceLanguageSubtag: { deviceSubtag },
        )
    }

    /// Runs the current run loop until `condition` holds, and answers whether
    /// it did before `timeout` — for state a case can only poll.
    static func spinRunLoop(
        until condition: () -> Bool,
        timeout: TimeInterval = 5,
    ) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while !condition() {
            guard Date() < deadline else { return false }
            RunLoop.current.run(until: Date().addingTimeInterval(0.01))
        }
        return true
    }

    /// A coordinator of its own.
    ///
    /// Never `ComposingSessionCoordinator.shared`: that one is process-wide,
    /// guards process-wide engine state, and in the shipped app arms the real
    /// Carbon hotkeys through `AppDelegate`'s availability callback.
    @MainActor
    static func makeCoordinator() -> ComposingSessionCoordinator {
        ComposingSessionCoordinator()
    }

    /// A chord no composing row ships with, for a case that needs to record
    /// one without the binding resolver dropping it as a duplicate.
    ///
    /// Derived rather than written down: a default added to the roster would
    /// otherwise silently invalidate fixtures that have nothing to do with
    /// defaults.
    static func chordNoDefaultHolds(key: String = "\r") throws -> ComposingKeyChord {
        try chord(key, modifiersNoDefaultHolds(key: key))
    }

    /// The modifiers `chordNoDefaultHolds(key:)` puts on `key` — what a case
    /// records the same chord on a global row with.
    static func modifiersNoDefaultHolds(key: String = "\r") throws -> NSEvent.ModifierFlags {
        let taken = try Set(composingShortcuts().rows.flatMap(\.fields).compactMap(\.shippedChord))
        let candidates: [NSEvent.ModifierFlags] = [
            [.control, .option], [.command, .option], [.control, .command],
        ]
        // A failure, not a skip: every case built on this fixture would vanish silently.
        let free = try candidates.first { try !taken.contains(chord(key, $0)) }
        return try XCTUnwrap(free, "every \(key) chord this fixture knows is a default now — add one")
    }

    /// The chord desktop-core makes of `key` and `modifiers` — how a case
    /// names one (`KeyRules.chord`).
    static func chord(_ key: String, _ modifiers: NSEvent.ModifierFlags = []) throws -> ComposingKeyChord {
        try XCTUnwrap(KeyRules.chord(key: key, modifiers: modifiers)).get()
    }

    /// The composing rows `store` holds, as desktop-core resolves them —
    /// after the process's one Configure, whose settings whitelist the
    /// request is read under.
    static func composingShortcuts(in store: SettingsStore = SettingsStore()) throws -> ComposingShortcuts {
        _ = try XCTUnwrap(TestDesktopCore.runtime, "the process's one Configure")
        return try XCTUnwrap(KeyRules.composingShortcuts(in: store.userDefaults))
    }

    /// The row named `name` (`nextCandidate`) in `shortcuts`.
    static func row(_ name: String, in shortcuts: ComposingShortcuts) throws -> ComposingShortcuts.Row {
        try XCTUnwrap(shortcuts.rows.first { $0.name == name }, name)
    }

    /// From `<repo>/macos/Tests/TaigiInputMethodCoreTests/TestFixtures.swift`.
    private static let repositoryRoot = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent() // TaigiInputMethodCoreTests
        .deletingLastPathComponent() // Tests
        .deletingLastPathComponent() // macos
        .deletingLastPathComponent() // <repo>
}

extension XCTestCase {
    /// A settings store over its own throwaway defaults suite, torn down with
    /// the case — so a case that writes a setting cannot leak it into the
    /// machine's real domain or into the next case.
    @MainActor
    func makeScratchSettingsStore() throws -> SettingsStore {
        let suiteName = "ScratchSettings.\(UUID().uuidString)"
        let userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        addTeardownBlock { userDefaults.removePersistentDomain(forName: suiteName) }
        return SettingsStore(userDefaults: userDefaults)
    }

    /// Puts the whole of `UserDefaults.standard` back at teardown, as it is
    /// now — for a suite whose controllers read `.standard` itself, the one
    /// domain the controller and the core back end's snapshots then all
    /// read, as in the shipped app. Called first in `setUp`, so it is the last teardown
    /// block to run and no `withSetting` value is inside the snapshot.
    nonisolated func restoreStandardSettingsAtTeardown() {
        guard let domain = Bundle.main.bundleIdentifier else {
            return XCTFail("no bundle identifier to name the .standard domain by")
        }
        let saved = UserDefaults.standard.persistentDomain(forName: domain)
        addTeardownBlock {
            if let saved {
                UserDefaults.standard.setPersistentDomain(saved, forName: domain)
            } else {
                UserDefaults.standard.removePersistentDomain(forName: domain)
            }
        }
    }

    /// Runs `body` with `key` in `UserDefaults.standard` set to `value` (nil
    /// writes nothing), restored afterwards to whatever it held — including
    /// "held nothing", which a bare `removeObject` would turn into a value a
    /// later case never chose. `.standard` rather than a scratch suite because
    /// the controller's requests and the core back end's lifecycle snapshot
    /// must read ONE domain for these cases to mean anything.
    @MainActor
    func withSetting(_ key: String, to value: Any?, _ body: () throws -> Void) rethrows {
        let saved = UserDefaults.standard.object(forKey: key)
        defer {
            if let saved {
                UserDefaults.standard.set(saved, forKey: key)
            } else {
                UserDefaults.standard.removeObject(forKey: key)
            }
        }
        if let value {
            UserDefaults.standard.set(value, forKey: key)
        }
        try body()
    }

    /// Sets `key` in `UserDefaults.standard` to `value` (nil clears it) and
    /// puts it back at teardown — including "held nothing", which a bare
    /// `removeObject` would turn into a value a later case never chose. The
    /// teardown-scoped counterpart to `withSetting`, for cases that have to
    /// `await` and so cannot run inside its synchronous body, and for a
    /// suite's `setUp` — which is why it is not main-actor-bound like the
    /// helpers around it: `setUp` is nonisolated, and nothing here needs the
    /// actor (`UserDefaults` is thread-safe; the teardown block runs where
    /// XCTest runs it).
    nonisolated func setSettingRestoredAtTeardown(_ key: String, to value: Any?) {
        let saved = UserDefaults.standard.object(forKey: key)
        addTeardownBlock {
            if let saved {
                UserDefaults.standard.set(saved, forKey: key)
            } else {
                UserDefaults.standard.removeObject(forKey: key)
            }
        }
        if let value {
            UserDefaults.standard.set(value, forKey: key)
        } else {
            UserDefaults.standard.removeObject(forKey: key)
        }
    }

    nonisolated func clearSettingRestoredAtTeardown(_ key: String) {
        setSettingRestoredAtTeardown(key, to: nil)
    }

    /// The Candidate Display mode, written to the `.standard` domain the shared
    /// coordinator's settings provider reads — a Hanji with Romanization case has to say so to
    /// the manager, not only to a controller's scratch store.
    @MainActor
    func withDisplayMode(_ mode: CandidateDisplayMode, _ body: () throws -> Void) rethrows {
        try withSetting(SettingsStore.Keys.candidateDisplayMode.name, to: mode.rawValue, body)
    }

    /// Runs `body` with Hanji-first on or off.
    ///
    /// Through `withSetting` rather than a scratch store, for the reason
    /// spelled out there: a key request carries the controller's own
    /// `SettingsStore` while `Activate` / `Release` read `.standard`, so a swap
    /// written to a scratch suite starts the session under one setting and
    /// classifies under the other. A case that means "the user is in Hanji mode" has to move the
    /// domain BOTH of them read.
    @MainActor
    func withHanjiFirst(_ swapped: Bool, _ body: () throws -> Void) rethrows {
        try withSetting(SettingsStore.Keys.isHanjiFirst.name, to: swapped, body)
    }
}

/// A case's session with a candidate bar up — what the bar-walking helpers
/// below need of it. Each test file keeps its own `Session` and conforms.
@MainActor
protocol CandidateBarSession {
    var controller: TaigiInputController { get }
    var client: RecordingTextInputClient { get }
    var presenter: RecordingCandidatePresenter { get }
}

extension CandidateBarSession {
    /// Types `text` one character per key event, answering whether the last
    /// one was consumed.
    @discardableResult
    func type(_ text: String) throws -> Bool {
        var handled = false
        for character in text.map(String.init) {
            handled = try controller.handle(TestFixtures.keyDownEvent(characters: character), client: client)
        }
        return handled
    }

    /// One navigation key.
    @discardableResult
    func press(_ key: NavigationKey) throws -> Bool {
        try controller.handle(TestFixtures.arrowKeyDownEvent(key), client: client)
    }

    /// §34 opens the bar on the one-script literal — Show Typed Text First ships ON —
    /// so a case about a candidate that carries both scripts walks ⇥ onto the
    /// first one and hands it back.
    @discardableResult
    func walkToFirstTwoScriptCell() throws -> CandidateCellContent {
        let cells = try XCTUnwrap(presenter.shownContent).cells
        let index = try XCTUnwrap(cells.firstTwoScriptIndex, "taigi has hanji candidates")
        try walk(cells: index)
        return cells[index]
    }

    /// ⇥ `count` cells along a freshly opened bar.
    func walk(cells count: Int) throws {
        for _ in 0 ..< count {
            _ = try controller.handle(TestFixtures.keyDownEvent(characters: "\t"), client: client)
        }
        XCTAssertEqual(presenter.selectedIndex, count)
    }
}

extension [CandidateCellContent] {
    /// The first cell carrying both scripts — under Hanji–Romanization Pairing the one an annotation
    /// sits on; the §34 literal ahead of it has one.
    var firstTwoScriptIndex: Int? {
        firstIndex { $0.annotation != nil }
    }

    var firstTwoScriptCell: CandidateCellContent? {
        firstTwoScriptIndex.map { self[$0] }
    }
}

/// Records what the controller asked of the candidate window instead of opening
/// one, so the routing between keys, the retained candidate array and the
/// window's ownership rules can be asserted without a screen.
///
/// The window is authoritative for the selection, so the double carries a
/// reference selection of its own: a flat fixed-nine page structure — the
/// measured packing the real window adds on top is pinned separately by
/// `HorizontalPageLayoutTests`, against the same clamp and page-start rules.
@MainActor
final class RecordingCandidatePresenter: CandidatePresenter {
    enum Call: Equatable {
        case show(CandidateWindowContent, caretRect: CGRect)
        case updateCells(CandidateWindowContent, isOwner: Bool)
        case setSlotKeySet(CandidateSlotKeySet, isOwner: Bool)
        case navigate(CandidateNavigation)
        case hide(isOwner: Bool)
        case hideForHandover
    }

    private(set) var calls: [Call] = []
    /// Nil once nothing is showing, mirroring the real panel's ownership so a
    /// case can pin the handover rule end to end.
    private(set) var owner: ComposingSessionToken?

    private(set) var cells: [CandidateCellContent] = []
    private(set) var selectedIndex = 0

    /// What is on screen right now, and nil once the window has been hidden —
    /// returning the last content shown regardless would let a case assert on
    /// candidates the user can no longer see.
    var shownContent: CandidateWindowContent? {
        guard isShowing else { return nil }
        return CandidateWindowContent(
            cells: cells, slotKeySet: slotKeySet, leadCellIsUnkeyed: leadCellIsUnkeyed,
        )
    }

    /// The keys the window was last told pick — what a case asserting the
    /// hint matches the key contract reads.
    private(set) var slotKeySet: CandidateSlotKeySet = .bareKeys

    /// Whether the window was last told its first cell is the unkeyed §34
    /// literal — the double shifts its slots by one when it is, as the real
    /// panels do.
    private(set) var leadCellIsUnkeyed = false

    /// When set, `show` records the call but puts nothing on screen and takes
    /// no owner — what the real panel does for a caret on no display
    /// (`CandidatePanel.show`), so a case can pin what the controller does
    /// with a list that never reached the screen.
    var refusesToShow = false

    var isShowing: Bool {
        owner != nil
    }

    func show(
        _ content: CandidateWindowContent,
        anchoredTo caretRect: CGRect,
        hostWindowLevel _: CGWindowLevel,
        hostBundleIdentifier _: String?,
        ownedBy owner: ComposingSessionToken,
    ) {
        calls.append(.show(content, caretRect: caretRect))
        guard !refusesToShow else {
            hideForHandover()
            return
        }
        self.owner = owner
        cells = content.cells
        slotKeySet = content.slotKeySet
        leadCellIsUnkeyed = content.leadCellIsUnkeyed
        selectedIndex = 0
    }

    func updateCells(_ content: CandidateWindowContent, ownedBy owner: ComposingSessionToken) {
        calls.append(.updateCells(content, isOwner: self.owner == owner))
        // The real panel's contract: content changes in place, the window
        // stays up, and the selection keeps its absolute index (clamped).
        guard self.owner == owner, !cells.isEmpty, !content.cells.isEmpty else { return }
        slotKeySet = content.slotKeySet
        leadCellIsUnkeyed = content.leadCellIsUnkeyed
        cells = content.cells
        selectedIndex = min(selectedIndex, cells.count - 1)
    }

    func setSlotKeySet(_ slotKeySet: CandidateSlotKeySet, ownedBy owner: ComposingSessionToken) {
        let isOwner = self.owner == owner
        calls.append(.setSlotKeySet(slotKeySet, isOwner: isOwner))
        guard isOwner, !cells.isEmpty else { return }
        self.slotKeySet = slotKeySet
    }

    func navigate(_ direction: CandidateNavigation, ownedBy owner: ComposingSessionToken) {
        calls.append(.navigate(direction))
        guard self.owner == owner, !cells.isEmpty else { return }
        // Only the walk is modelled, because only the walk means the same
        // thing in every real layout: one candidate along, clamped at both
        // ends. Where a PAGE direction lands depends on measured widths
        // (`HorizontalPageLayout`), so faking it here would let a controller
        // test pass against an algorithm production does not run — paging
        // cases assert the routing, and the geometry is pinned by
        // `HorizontalPageLayoutTests`.
        switch direction {
        case .left, .previousCandidate:
            selectedIndex = max(selectedIndex - 1, 0)
        case .right, .nextCandidate:
            selectedIndex = min(selectedIndex + 1, cells.count - 1)
        case .up, .down, .pageUp, .pageDown:
            break
        }
    }

    func selectedCandidateIndex(ownedBy owner: ComposingSessionToken) -> Int? {
        guard self.owner == owner, !cells.isEmpty else { return nil }
        return selectedIndex
    }

    /// Slots address the first page, which is where the selection stays in
    /// every controller case — the double never pages (see `navigate`). The
    /// unkeyed literal shifts them by one, as `CandidateBasePanel
    /// .candidateIndex(forKeySlot:)` does.
    func candidateIndex(forKeySlot slot: Int, ownedBy owner: ComposingSessionToken) -> Int? {
        guard self.owner == owner else { return nil }
        // Through the production rule, so the double cannot model a window the
        // real panels do not draw — including the shifted ninth key, which
        // falls off the modelled page rather than reaching a tenth cell.
        return CandidateIndexLabel.candidateIndex(
            forKeySlot: slot,
            leadCellIsUnkeyed: leadCellIsUnkeyed,
            indexForSlot: { slot in
                guard slot < HorizontalPageLayout.pageSize else { return nil }
                return cells.indices.contains(slot) ? slot : nil
            },
        )
    }

    func hide(ownedBy owner: ComposingSessionToken) {
        let isOwner = self.owner == owner
        calls.append(.hide(isOwner: isOwner))
        if isOwner {
            self.owner = nil
            cells = []
            selectedIndex = 0
        }
    }

    func hideForHandover() {
        calls.append(.hideForHandover)
        owner = nil
        cells = []
        selectedIndex = 0
    }
}

/// The test process's one desktop-core runtime — `Configure` is once per
/// process, so every suite shares it — over the repository's dictionaries
/// and with no data directory, so nothing a test types is learned.
enum TestDesktopCore {
    /// Set before the runtime's first use, by the one test that runs in a
    /// process of its own and times the learning too (`TypingLatencyTests`).
    nonisolated(unsafe) static var dataDirectory: URL?

    nonisolated(unsafe) static let runtime = DesktopCoreRuntime.configure(
        DesktopCoreRuntime.Configuration(
            dataDirectory: dataDirectory,
            dictionariesDirectory: TestFixtures.dictionaryDirectory,
            dictionaryStamp: 1,
            systemLocale: "en-US",
        ),
    )
}

/// Installs the dictionary once for the whole test process, because the engine
/// holds it process-wide and re-installing per case would re-map ~24MB of data
/// for no gain. The core's `Prepare` is once-only; a repeat answers the first
/// result.
enum InstalledLexicon {
    @discardableResult
    static func installOnce() -> Taigi_DesktopShell_LexiconStats? {
        guard let reply = TestDesktopCore.runtime?.prepare(), reply.hasLexicon else { return nil }
        return reply.lexicon
    }
}

extension XCTestCase {
    /// Every key drawn in `panel` resolves to the candidate its slot chord
    /// commits — the whole point of drawing them.
    @MainActor
    func assertDigitsMatchSlots(
        in panel: CandidateBasePanel, file: StaticString = #filePath, line: UInt = #line,
    ) {
        for (key, item) in numberedCells(in: panel) {
            // A digit label names its slot directly; the bare keys map by
            // position instead.
            guard let digit = Int(key)
                ?? CandidateSlotKeySet.bareKeyRow.firstIndex(of: key).map({ $0 + 1 })
            else {
                return XCTFail(
                    "\(type(of: panel)): drew a keyless label \"\(key)\"", file: file, line: line,
                )
            }
            XCTAssertEqual(
                panel.candidateIndex(forKeySlot: digit - 1), item.absoluteIndex,
                "\(type(of: panel)): the cell drawn \"\(key)\" is not what that key picks",
                file: file, line: line,
            )
        }
    }

    /// The cells drawing a key, in the order they are laid out.
    @MainActor
    func numberedCells(
        in panel: CandidateBasePanel,
    ) -> [(digit: String, item: CandidateItemView)] {
        TestFixtures.candidateCells(in: panel).compactMap { item in
            item.indexLabelText.isEmpty ? nil : (item.indexLabelText, item)
        }
    }

    /// Shows `panel` at a fixed size — a suite that asserts about the scroll
    /// viewport needs one, and an unshown window never scrolls.
    @MainActor
    func showForScrolling(_ panel: CandidateBasePanel) {
        panel.setFrame(NSRect(x: 0, y: 0, width: 320, height: 320), display: false)
        panel.orderFront(nil)
    }
}

/// One of the six navigation keys, as a case names the key it presses
/// (`TestFixtures.arrowKeyDownEvent`). What a navigation key means is
/// desktop-core's (`key_translation.rs` reads AppKit's `specialKey`).
enum NavigationKey: Sendable, Equatable {
    case leftArrow
    case rightArrow
    case upArrow
    case downArrow
    case pageUp
    case pageDown
}
