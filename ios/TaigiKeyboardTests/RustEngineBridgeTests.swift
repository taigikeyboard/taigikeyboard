@testable import TaigiKeyboard
import XCTest

/// D9.2/D9.4 platform-side acceptance tests for the Rust shared-core FFI.
///
/// Runs against EITHER xcframework variant. The DEV build
/// (`engine/scripts/build-xcframework.sh --dev`, `panic-injector` feature ON)
/// makes T1 genuinely panic inside the FFI catch boundary; the RELEASE build
/// (`make build`, the default committed artifact) no-ops the injector. T1
/// (`test_T1_panicForTest_isCaughtAndProcessSurvives`) accepts both outcomes —
/// see its doc comment.
///
/// Keeps the D9.2 lifecycle / FFI-safety tests (T1/T4/T5/T6/T7') plus one
/// result-decode pin per phonetics op shape the Swift bridge maps itself.
/// Op behaviour lives in `engine/phonetics/tests/op_coverage.rs`; the 64 MB cap boundary in
/// `engine/dispatch/src/lib.rs` (`request_cap_accepts_exactly_the_cap_…`).
final class RustEngineBridgeTests: XCTestCase {
    override class func setUp() {
        super.setUp()
        RustEngineBridge.install()
    }

    // MARK: - Phonetics core

    func test_op_toneVariations_decodesAllThreeMaps() {
        // trace: tones 2 3 5 6 7 8 9; tone 9 = U+030B (TL) / U+0306 (POJ); `n` ends with ⁿ.
        let cache = RustEngineBridge.toneVariations
        XCTAssertEqual(cache.tl["a"], ["á", "à", "â", "ǎ", "ā", "a̍", "a̋"])
        XCTAssertEqual(cache.poj["a"]?.last, "ă")
        XCTAssertNotNil(cache.poj["o\u{0358}"])
        XCTAssertEqual(cache.tl["n"]?.last, "ⁿ")
        // Universal: TL and POJ interleaved, both tone-9 marks.
        XCTAssertEqual(cache.universal["a"], ["á", "à", "â", "ǎ", "ā", "a̍", "a̋", "ă"])
    }

    // MARK: - Platform text helpers

    /// The engine's attaching set (`phonetics::punctuation`, where the full
    /// roster is pinned) answers through the bridge the swap reads
    /// (`ActionHandler.insertNonComposingCharacter`).
    func test_op_isAttachingPunctuation_closingAttaches_openingDoesNot() {
        XCTAssertTrue(RustEngineBridge.isAttachingPunctuation("？"))
        XCTAssertTrue(RustEngineBridge.isAttachingPunctuation("」"))
        XCTAssertFalse(RustEngineBridge.isAttachingPunctuation("「"))
        XCTAssertFalse(RustEngineBridge.isAttachingPunctuation("?!"))
    }

    func test_op_isJoinerPunctuation_onlyTheKhinsiannDot() {
        XCTAssertTrue(RustEngineBridge.isJoinerPunctuation("\u{00B7}"))
        XCTAssertFalse(RustEngineBridge.isJoinerPunctuation("?"))
        XCTAssertFalse(RustEngineBridge.isJoinerPunctuation("-"))
    }

    func test_op_isSpacedPunctuation_onlyTheHalfWidthMarks() {
        XCTAssertTrue(RustEngineBridge.isSpacedPunctuation("?"))
        XCTAssertFalse(RustEngineBridge.isSpacedPunctuation("？"))
        XCTAssertFalse(RustEngineBridge.isSpacedPunctuation("("))
    }

    func test_op_doubleSpacePeriod_periodOnlyInsideTheWindow() {
        // trace: engine `double_space_period` — "a" Ll before the space,
        // window `0..300` ms; "? " ends in punctuation.
        XCTAssertEqual(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "a ", millisSincePlainSpace: 0, fullWidth: false), ". ")
        XCTAssertEqual(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "a ", millisSincePlainSpace: 299, fullWidth: true), "。")
        // Spaces already stood after the word before the first press: any
        // run of them earns the period, never one after punctuation.
        XCTAssertEqual(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "a  ", millisSincePlainSpace: 0, fullWidth: false), ". ")
        XCTAssertEqual(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "台  ", millisSincePlainSpace: 0, fullWidth: true), "。")
        XCTAssertEqual(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "d     ", millisSincePlainSpace: 0, fullWidth: false), ". ")
        XCTAssertNil(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: ".     ", millisSincePlainSpace: 0, fullWidth: false))
        XCTAssertNil(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "     ", millisSincePlainSpace: 0, fullWidth: false))
        XCTAssertNil(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "? ", millisSincePlainSpace: 0, fullWidth: false))
        XCTAssertNil(RustEngineBridge.doubleSpacePeriod(textBeforeCaret: "a ", millisSincePlainSpace: 300, fullWidth: false))
    }

    // MARK: - T1: panic at FFI

    /// The FFI seam must NEVER unwind across the boundary: a valid `Response`
    /// always comes back and the process survives. Which error code depends on
    /// the linked xcframework variant — `panic_for_test`'s body is cfg-gated on
    /// the `panic-injector` feature (`engine/swift-ffi/src/lib.rs` `panic_for_test`):
    /// - DEV xcframework (`build-xcframework.sh --dev`, panic-injector ON): a
    ///   real panic fires inside `catch_unwind` and is caught → `.failInternal`.
    /// - RELEASE xcframework (`make build`, the default committed artifact): the
    ///   body no-ops to a benign `.failInvariant` (no panic to catch).
    /// Either way the process must survive with a decodable `Response`, so the
    /// test accepts both codes rather than forcing the dev artifact into the repo.
    func test_T1_panicForTest_isCaughtAndProcessSurvives() {
        let response = RustEngineBridge.panicForTestRaw()
        XCTAssertNotNil(response, "FFI returned no decodable Response — process did not survive the seam")
        XCTAssertTrue(
            response?.error == .failInternal || response?.error == .failInvariant,
            "expected .failInternal (dev panic-injector) or .failInvariant (release no-op), got \(String(describing: response?.error))",
        )
    }

    // MARK: - T4: malformed protobuf

    func test_T4_malformedBytes_returnsFailParse() {
        let garbage: [UInt8] = [0xFF, 0xFE, 0xFD, 0x01, 0x02, 0x03]
        let response = RustEngineBridge.sendRawBytes(garbage)
        XCTAssertNotNil(response)
        XCTAssertEqual(response?.error, .failParse)
    }

    // MARK: - T5: oversized payload

    func test_T5_overCap_returnsFailInvariant() {
        // One byte over `dispatch::MAX_REQUEST_BYTES` (64 MB).
        let oversized = [UInt8](repeating: 0x00, count: 64 * 1024 * 1024 + 1)
        let response = RustEngineBridge.sendRawBytes(oversized)
        XCTAssertNotNil(response)
        XCTAssertEqual(response?.error, .failInvariant)
    }

    // MARK: - T6: logging round-trip

    func test_T6_loggerRoundTrip_warningReachesPlatformSink() {
        let sink = TestLogSink()
        LoggerFactory.install { _ in sink }
        defer { LoggerFactory.install { _ in NullLoggerBackend() } }
        _ = RustEngineBridge.sendRawBytes([0xFF, 0xFE, 0xFD])
        XCTAssertGreaterThanOrEqual(sink.recorded.count, 1)
    }

    // MARK: - T7': empty bytes

    func test_T7prime_emptyBytes_returnsFailParseOrInvariant() {
        let response = RustEngineBridge.sendRawBytes([])
        XCTAssertNotNil(response)
        XCTAssertTrue(
            response?.error == .failInvariant || response?.error == .failParse,
            "got \(String(describing: response?.error))",
        )
    }
}

// MARK: - Test logger sink

private final class TestLogSink: LoggerBackend, @unchecked Sendable {
    private let lock = NSLock()
    private var lines: [String] = []

    var recorded: [String] {
        lock.lock(); defer { lock.unlock() }
        return lines
    }

    func debug(_ message: @autoclosure () -> String) {
        record(message())
    }

    func info(_ message: @autoclosure () -> String) {
        record(message())
    }

    func warning(_ message: @autoclosure () -> String) {
        record(message())
    }

    func error(_ message: @autoclosure () -> String) {
        record(message())
    }

    private func record(_ message: String) {
        lock.lock(); defer { lock.unlock() }
        lines.append(message)
    }
}
