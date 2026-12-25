// The core back end's side of the seam, against answers the core cannot be
// made to give: internal failures, refusals, replies it never sends.

@testable import TaigiInputMethodCore
import XCTest

/// Each case puts its own transport in front of a `ComposingBackend` and
/// its own coordinator, so nothing here reaches the engine. The core's own
/// answers are covered by the controller suites and by
/// `macos/crates/taigi-macos-ffi`.
@MainActor
final class ComposingBackendTests: XCTestCase {
    private var sent: [Taigi_DesktopShell_DesktopRequest] = []
    private var answer: (Taigi_DesktopShell_DesktopRequest) -> [UInt8] = { _ in [] }
    private var isSwapCheckAsked = false
    private let session = ComposingSessionToken()

    /// A handover starts a fresh engine session under the settings of the
    /// controller's store — read like every other request's, not from the
    /// app's `.standard` domain and not from the last request (freeze contract
    /// item 4; USER 2026-10-03, option 1).
    func testActivateAndRelease_carryTheSettingsOfTheControllersStore() throws {
        restoreStandardSettingsAtTeardown()
        let store = try makeScratchSettingsStore()
        let runtime = try XCTUnwrap(TestDesktopCore.runtime, "the process's one Configure")
        let autoSpace = SettingsStore.Keys.isAutoSpaceEnabled.name
        let backend = ComposingBackend(
            coordinator: TestFixtures.makeCoordinator(),
            runtime: { runtime },
            transport: { [unowned self] bytes in
                if let request = try? Taigi_DesktopShell_DesktopRequest(serializedBytes: Data(bytes)) {
                    sent.append(request)
                }
                return Self.ok()
            },
        )

        UserDefaults.standard.set(false, forKey: autoSpace)
        store.userDefaults.set(true, forKey: autoSpace)
        backend.activate(session, settings: store)
        UserDefaults.standard.set(true, forKey: autoSpace)
        store.userDefaults.set(false, forKey: autoSpace)
        backend.release(session, settings: store)

        let carried = sent.map { request in
            request.settings.entries.first { $0.name == autoSpace }?.value.boolean
        }
        XCTAssertEqual(carried, [true, false], "each read from the controller's store when it is sent")
    }

    // MARK: - FAIL_INTERNAL (roadmap D4)

    func testAnInternalFailure_consumesTheKey_dropsTheCompositionAndCancelsOnce() throws {
        let backend = try activatedBackend(composing: true)
        answer = { Self.isCancel($0) ? Self.ok() : Self.failed(.failInternal) }

        let reply = try XCTUnwrap(backend.key(Self.key("a"), in: request()))

        XCTAssertTrue(reply.handled, "the engine may have moved: the host must not type the key again")
        XCTAssertEqual(reply.effects, [.clearMarkedText, .candidatesClosed])
        XCTAssertEqual(sent.filter(Self.isCancel).count, 1)
        XCTAssertFalse(backend.isComposing(session))
    }

    func testAnInternalFailure_withNothingComposing_clearsNoMarkedText() throws {
        let backend = try activatedBackend(composing: false)
        answer = { Self.isCancel($0) ? Self.ok() : Self.failed(.failInternal) }

        let effects = backend.commitForSymbolPicker(in: request())

        XCTAssertEqual(effects, [.candidatesClosed], "an empty setMarkedText some clients mishandle")
    }

    /// A reply that does not decode, an OK with no session reply, an effect
    /// this side cannot replay: each may follow work the reply cannot
    /// describe, so each is recovered from as `FAIL_INTERNAL` is.
    func testAnswersThatMayHideWork_areRecoveredFromLikeAnInternalFailure() throws {
        var noVariant = Taigi_DesktopShell_SessionReply()
        noVariant.effects = [Taigi_DesktopShell_Effect()]
        let answers: [(String, [UInt8])] = [
            ("undecodable", [0xFF, 0xFF, 0xFF]),
            ("no session reply", Self.encode(Taigi_DesktopShell_DesktopResponse())),
            ("an effect with no variant", Self.ok(noVariant)),
        ]
        for (name, bytes) in answers {
            let backend = try activatedBackend(composing: true)
            answer = { Self.isCancel($0) ? Self.ok() : bytes }

            let reply = backend.key(Self.key("a"), in: request())

            XCTAssertEqual(reply?.handled, true, name)
            XCTAssertEqual(reply?.effects, [.clearMarkedText, .candidatesClosed], name)
            XCTAssertEqual(sent.filter(Self.isCancel).count, 1, name)
        }
    }

    /// A represent has no client to clear marked text from and never changes
    /// the composition, so the list goes and the core's session is left be.
    func testAnInternalFailureOnARepresent_closesTheListOnly() throws {
        let backend = try activatedBackend(composing: true)
        answer = { _ in Self.failed(.failInternal) }

        XCTAssertEqual(backend.represent(refetch: true, in: request()), .closed)
        XCTAssertFalse(sent.contains(where: Self.isCancel))
    }

    // MARK: - Nothing ran

    /// Refused before dispatch: nothing to recover, and a refusal that kept
    /// recurring would otherwise eat every keystroke.
    func testARefusal_handsTheKeyBackAndKeepsTheComposition() throws {
        let backend = try activatedBackend(composing: true)
        for error: Taigi_DesktopShell_ErrorCode in [.failInvariant, .failParse] {
            answer = { _ in Self.failed(error) }

            XCTAssertNil(backend.key(Self.key("a"), in: request()), "\(error)")
            XCTAssertTrue(backend.isComposing(session), "\(error)")
        }
        XCTAssertFalse(sent.contains(where: Self.isCancel))
    }

    func testAnIgnoredReply_isTheNonOwnerAnswer() throws {
        let backend = try activatedBackend(composing: false)
        var ignored = Taigi_DesktopShell_SessionReply()
        ignored.ignored = true
        answer = { _ in Self.ok(ignored) }

        XCTAssertNil(backend.key(Self.key("a"), in: request()))
    }

    // MARK: - What travels in

    /// The client check behind a swap or idle-space swallow is two client
    /// queries, asked only where the arm can act: an arm, an attaching
    /// character or bare Space, Auto-Space on.
    func testTheSwapCheck_isAskedOnlyWhereASwapCanHappen() throws {
        let backend = try activatedBackend(composing: false)
        let store = try makeScratchSettingsStore()
        let cases: [(key: KeyEventSnapshot, autoSpace: Bool, asked: Bool, label: String)] = [
            (Self.key("?"), true, true, "?"),
            (Self.key(" "), true, true, "Space"),
            (KeyEventSnapshot(characters: " ", modifiers: .shift, isNamedSpecialKey: false), true, false, "Shift+Space"),
            (Self.key("a"), true, false, "a"),
            (Self.key("?"), false, false, "?"),
            (Self.key(" "), false, false, "Space"),
        ]
        for (key, autoSpace, asked, label) in cases {
            store.isAutoSpaceEnabled = autoSpace
            isSwapCheckAsked = false

            _ = backend.key(key, in: request(settings: store, armed: true))

            XCTAssertEqual(isSwapCheckAsked, asked, "\(label) with Auto-Space \(autoSpace)")
            XCTAssertEqual(try lastPanel().hasHostCursor, asked, "\(label) with Auto-Space \(autoSpace)")
        }
    }

    /// Outside TPS ⌃, is the host's chord, so it attaches nothing and no
    /// check is asked; while composing, a committing punctuation key (`?`)
    /// asks the client check so a hyphen-prefixed commit can swallow an armed
    /// space, while a non-committing key (`a`) skips it.
    func testTheSwapCheck_skipsAHostChord_andNonCommittingComposingKey() throws {
        let store = try makeScratchSettingsStore()
        store.isAutoSpaceEnabled = true
        let chord = KeyEventSnapshot(characters: ",", modifiers: .control, isNamedSpecialKey: false)

        _ = try activatedBackend(composing: false)
            .key(chord, in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "⌃, is the host's under TL")

        isSwapCheckAsked = false
        _ = try activatedBackend(composing: true)
            .key(Self.key("?"), in: request(settings: store, armed: true))
        XCTAssertTrue(isSwapCheckAsked, "composing: ? commits and may swallow a leading-hyphen pick")

        isSwapCheckAsked = false
        _ = try activatedBackend(composing: true)
            .key(Self.key("a"), in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "composing: letter a never commits")
    }

    func testTheSwapCheck_asksUnarmedClientOnlyForIdleHanLoAlphanumericPrepend() throws {
        let backend = try activatedBackend(composing: false)
        let store = try makeScratchSettingsStore()
        store.isAutoSpaceEnabled = true
        store.isHanLoAutoSpaceEnabled = true
        store.userDefaults.set(ToneInputScheme.telex.rawValue, forKey: SettingsStore.Keys.toneInputScheme.name)

        let cases: [(key: KeyEventSnapshot, hanLo: Bool, inputMode: InputMode, asked: Bool, label: String)] = [
            (Self.key("q"), true, .tl, true, "Telex q"),
            (Self.key("1"), true, .tl, true, "digit 1"),
            (Self.key("a"), true, .tl, false, "composing letter a"),
            (Self.key("?"), true, .tl, false, "unarmed ?"),
            (Self.key(" "), true, .tl, false, "unarmed Space"),
            (Self.key("q"), false, .tl, false, "Han-Lo off q"),
            (Self.key("1"), true, .tps, false, "TPS digit 1"),
        ]
        for (key, hanLo, mode, asked, label) in cases {
            store.isHanLoAutoSpaceEnabled = hanLo
            store.userDefaults.set(mode.rawValue, forKey: SettingsStore.Keys.inputMode.name)
            isSwapCheckAsked = false
            _ = backend.key(key, in: request(settings: store, armed: false, provideHostCursorProbe: true))
            XCTAssertEqual(isSwapCheckAsked, asked, label)
            XCTAssertEqual(try lastPanel().hasHostCursor, asked, label)
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testComposingSwallowCheck_asksClientOnlyOnCommittingKeys() throws {
        let store = try makeScratchSettingsStore()
        store.isAutoSpaceEnabled = true
        let backend = try activatedBackend(composing: true)

        let cases: [(key: KeyEventSnapshot, listOnScreen: Bool, expected: Bool, label: String)] = try [
            (Self.key("\r"), false, true, "Return"),
            (Self.key(" "), true, true, "Space with list"),
            (Self.key(" "), false, true, "Space without list (hyphen-only)"),
            (Self.key("?"), false, true, "punctuation ?"),
            (Self.key("a"), true, false, "letter a"),
            (Self.key("\u{7F}"), true, false, "backspace"),
            (Self.key("\u{1B}"), true, false, "escape"),
            (KeyEventSnapshot(TestFixtures.arrowKeyDownEvent(.downArrow)), true, false, "down arrow"),
        ]
        for (key, listOnScreen, expected, label) in cases {
            isSwapCheckAsked = false
            _ = backend.key(key, in: request(settings: store, isListOnScreen: listOnScreen, armed: true))
            XCTAssertEqual(isSwapCheckAsked, expected, label)
            XCTAssertEqual(try lastPanel().hasHostCursor, expected, label)
        }

        // Disabled when spacing switches are off.
        store.isAutoSpaceEnabled = false
        isSwapCheckAsked = false
        _ = backend.key(Self.key("\r"), in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked)
    }

    /// Under D5, TPS is completely exempt from auto-space and swaps.
    func testTheSwapCheck_underTps_followsTheFullWidthGlyph() throws {
        let store = try makeScratchSettingsStore()
        store.isAutoSpaceEnabled = true
        store.storedIsHanjiFirst = false

        _ = try activatedBackend(composing: false)
            .key(Self.key("}"), in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "TL Roman-first: } attaches to nothing")

        store.switchInputMode(.pick(.tps))
        _ = try activatedBackend(composing: false)
            .key(Self.key("}"), in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "TPS is exempt from auto-space swaps (D5)")
    }

    func testTheSymbolSwapCheck_followsDesktopCoreVerdict() throws {
        let store = try makeScratchSettingsStore()
        store.isAutoSpaceEnabled = false
        store.userDefaults.set(false, forKey: SettingsStore.Keys.isOutputBothScripts.name)

        _ = try activatedBackend(composing: false)
            .insertSymbol("，", in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "Auto-Space and brackets off: attaching symbol does not ask swap")
        XCTAssertFalse(try lastPanel().hasHostCursor)

        store.isAutoSpaceEnabled = true
        _ = try activatedBackend(composing: false)
            .insertSymbol("（", in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "opening bracket does not attach")

        _ = try activatedBackend(composing: false)
            .insertSymbol("，", in: request(settings: store, armed: true))
        XCTAssertTrue(isSwapCheckAsked, "Auto-Space on + attaching symbol asks swap")
        XCTAssertTrue(try lastPanel().hasHostCursor)

        isSwapCheckAsked = false
        store.isAutoSpaceEnabled = false
        store.userDefaults.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
        store.candidateDisplayMode = .sideBySide
        _ = try activatedBackend(composing: false)
            .insertSymbol("，", in: request(settings: store, armed: true))
        XCTAssertTrue(isSwapCheckAsked, "effective brackets keep candidate spacing swap active")
        XCTAssertTrue(try lastPanel().hasHostCursor)

        isSwapCheckAsked = false
        store.candidateDisplayMode = .romanOnly
        _ = try activatedBackend(composing: false)
            .insertSymbol("，", in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "roman-only disables effective brackets")

        store.isAutoSpaceEnabled = true
        store.switchInputMode(.pick(.tps))
        _ = try activatedBackend(composing: false)
            .insertSymbol("}", in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "picked literal } is not translated under SymbolSwap")
        _ = try activatedBackend(composing: false)
            .insertSymbol("』", in: request(settings: store, armed: true))
        XCTAssertFalse(isSwapCheckAsked, "TPS is exempt from auto-space swaps (D5)")
    }

    /// The highlight goes whether or not a list is up — the picker commit is
    /// chosen by it — the slots only while one is.
    func testThePanel_carriesTheHighlightAlways_andTheSlotsWithAList() throws {
        let backend = try activatedBackend(composing: true)

        _ = backend.commitForSymbolPicker(in: request(isListOnScreen: false))
        XCTAssertEqual(try lastPanel().selectedIndex, 2)
        XCTAssertTrue(try lastPanel().slotIndices.isEmpty)

        _ = backend.commitForSymbolPicker(in: request(isListOnScreen: true))
        XCTAssertEqual(try lastPanel().slotIndices[0], 10)
        XCTAssertEqual(try lastPanel().slotIndices.count, HorizontalPageLayout.pageSize)
    }

    func testTheKeyEvent_carriesTheNamedKeysRawValue() throws {
        let backend = try activatedBackend(composing: true)
        let up = try KeyEventSnapshot(TestFixtures.arrowKeyDownEvent(.upArrow))

        _ = backend.key(up, in: request())

        guard case let .key(key) = sent.last?.request else { return XCTFail("no key request") }
        XCTAssertEqual(key.event.specialKey, UInt32(NSUpArrowFunctionKey))
        XCTAssertEqual(key.token, session.value)
    }

    // MARK: - Fixture

    /// A back end whose transport records every request and answers with
    /// `answer`, activated for `session` with a composition running or not.
    /// The swap gate is the core's verdict, so that request goes to the real
    /// core, under the settings of the request's store.
    private func activatedBackend(composing: Bool) throws -> ComposingBackend {
        let runtime = try XCTUnwrap(TestDesktopCore.runtime, "the process's one Configure")
        let backend = ComposingBackend(
            coordinator: TestFixtures.makeCoordinator(),
            runtime: { runtime },
            transport: { [unowned self] bytes in
                guard let request = try? Taigi_DesktopShell_DesktopRequest(serializedBytes: Data(bytes)) else {
                    return []
                }
                sent.append(request)
                switch request.request {
                case .passThroughSwap, .symbolSwap:
                    return DesktopCoreBridge.send(bytes)
                default:
                    return answer(request)
                }
            },
        )
        var reply = Taigi_DesktopShell_SessionReply()
        reply.isComposing = composing
        answer = { _ in Self.ok(reply) }
        backend.activate(session, settings: SettingsStore())
        XCTAssertEqual(backend.isComposing(session), composing)
        sent = []
        return backend
    }

    private func request(
        settings: SettingsStore? = nil,
        isListOnScreen: Bool = false,
        armed: Bool = false,
        provideHostCursorProbe: Bool = false,
    ) -> ComposingRequest {
        // The client check, standing in for the controller's: answers yes
        // and notes that it was asked. Spelled out rather than a ternary over
        // a method reference, which crashes the Swift 6.3 type checker.
        var hostCursorProbe: (@MainActor () -> HostCursorContextSnapshot)?
        if armed || provideHostCursorProbe {
            hostCursorProbe = { [unowned self] in
                isSwapCheckAsked = true
                return HostCursorContextSnapshot(
                    availability: .available,
                    caretMatchesArm: armed,
                    charBefore: " ",
                    charAfter: "",
                    canDeleteSurrounding: armed,
                )
            }
        }
        return ComposingRequest(
            session: session,
            settings: settings ?? SettingsStore(),
            panel: ComposingPanelState(
                isListOnScreen: isListOnScreen,
                selectedIndex: { 2 },
                indexForKeySlot: { $0 + 10 },
                hostCursorContext: hostCursorProbe,
                isHostSwapArmed: armed,
            ),
        )
    }

    private func lastPanel() throws -> Taigi_DesktopShell_PanelState {
        switch sent.last?.request {
        case let .key(key): key.panel
        case let .commitForSymbolPicker(commit): commit.panel
        case let .insertSymbol(insert): insert.panel
        default: throw NoPanel()
        }
    }

    private struct NoPanel: Error {}

    private static func key(_ characters: String) -> KeyEventSnapshot {
        KeyEventSnapshot(characters: characters, modifiers: [], isNamedSpecialKey: false)
    }

    private static func isCancel(_ request: Taigi_DesktopShell_DesktopRequest) -> Bool {
        if case .cancel = request.request {
            true
        } else {
            false
        }
    }

    private static func ok(_ reply: Taigi_DesktopShell_SessionReply = .init()) -> [UInt8] {
        var response = Taigi_DesktopShell_DesktopResponse()
        response.session = reply
        return encode(response)
    }

    private static func failed(_ error: Taigi_DesktopShell_ErrorCode) -> [UInt8] {
        var response = Taigi_DesktopShell_DesktopResponse()
        response.error = error
        return encode(response)
    }

    private static func encode(_ response: Taigi_DesktopShell_DesktopResponse) -> [UInt8] {
        (try? Array(response.serializedData())) ?? []
    }
}
