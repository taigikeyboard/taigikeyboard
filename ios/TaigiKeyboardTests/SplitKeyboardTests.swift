import CoreGraphics
import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// Pins the split keyboard against Android `SplitKeyboardPolicy` (`SplitKeyboardLayoutTest`):
/// the gap geometry and row rules (`SplitKeyboardLayout`), the key widths of a half, when the
/// window splits by itself, the split forced from the callout and one-handed precedence
/// (`SplitKeyboardTrigger`), which pages split (`CustomLayoutService.isSplittable`), the split
/// key ratios, the inner hit zones and the rows `LayoutConverter` builds. The setting's storage is
/// in `SettingsKeyTests`.
final class SplitKeyboardTests: XCTestCase {
    private typealias Metrics = SplitKeyboardTrigger.Metrics
    private typealias ToggleState = SplitKeyboardTrigger.ToggleState
    private typealias ManualSplit = SplitKeyboardTrigger.ManualSplit

    // MARK: - Gap geometry

    func testGeometry_600pt_takesEighteenPercent() {
        // max(108, 96, 600 - 600 = 0) = 108; halves 246.
        assertGeometry(width: 600, gap: 108, half: 246)
    }

    func testGeometry_650pt_takesEighteenPercentOverTheHalfCap() {
        // Android's 650 dp case: max(117, 96, 650 - 600 = 50) = 117.
        assertGeometry(width: 650, gap: 117, half: 266.5)
    }

    func testGeometry_wideKeyboard_capsEachHalfAt300pt() {
        // An unfolded foldable (864 pt): max(155.52, 96, 864 - 600 = 264) = 264.
        assertGeometry(width: 864, gap: 264, half: 300)
        assertGeometry(width: 1024, gap: 424, half: 300)
    }

    func testGeometry_narrowKeyboard_keepsTheMinimumGapOf96pt() {
        // Below 533⅓ pt, 18% is under 96 pt.
        assertGeometry(width: 500, gap: 96, half: 202)
    }

    func testGeometry_capsTheGapSoEachHalfKeeps180pt() {
        // max(72, 96, 0) = 96, but 400 - 2 × 180 = 40 is all there is.
        assertGeometry(width: 400, gap: 40, half: 180)
    }

    func testGeometry_tooNarrowForTwo180ptHalves_staysWhole() {
        XCTAssertNil(SplitKeyboardLayout.geometry(keyboardWidth: 360))
        XCTAssertNil(SplitKeyboardLayout.geometry(keyboardWidth: 200))
        XCTAssertNil(SplitKeyboardLayout.geometry(keyboardWidth: 0))
    }

    func testGeometry_constantsMatchAndroid() {
        XCTAssertEqual(SplitKeyboardLayout.minimumGapFraction, 0.18)
        XCTAssertEqual(SplitKeyboardLayout.minimumGapWidth, 96)
        XCTAssertEqual(SplitKeyboardLayout.maximumHalfWidth, 300)
        XCTAssertEqual(SplitKeyboardLayout.minimumHalfWidth, 180)
        XCTAssertEqual(SplitKeyboardTrigger.minimumKeyboardWidth, 600)
        XCTAssertEqual(SplitKeyboardTrigger.minimumScreenSmallestSide, 600)
    }

    // MARK: - Manual geometry

    func testManualGeometry_iOSOnlyConstants() {
        XCTAssertEqual(SplitKeyboardLayout.manualMinimumGapWidth, 64)
        XCTAssertEqual(SplitKeyboardLayout.manualPreferredHalfWidth, 200)
    }

    func testManualGeometry_foldableOuterScreen_splitsInBothOrientations() {
        // Portrait 466 pt: the automatic 96 pt gap narrows to 466 - 2 × 200 = 66; halves 200.
        assertManualGeometry(width: 466, gap: 66, half: 200)
        // Landscape 678 pt: the automatic max(122.04, 96, 78) = 122.04; halves 277.98.
        assertManualGeometry(width: 678, gap: 678 * 0.18, half: (678 - 678 * 0.18) / 2)
    }

    func testManualGeometry_narrowsTheGapToKeepHalvesOf200pt() {
        assertManualGeometry(width: 480, gap: 80, half: 200)
        assertManualGeometry(width: 464, gap: 64, half: 200)
    }

    func testManualGeometry_keepsA64ptGapBelow464pt() {
        assertManualGeometry(width: 456, gap: 64, half: 196)
        assertManualGeometry(width: 440, gap: 64, half: 188)
        assertManualGeometry(width: 430, gap: 64, half: 183)
    }

    func testManualGeometry_matchesTheAutomaticGeometryWhereThatKeepsHalvesOf200pt() {
        for width: CGFloat in [496, 500, 600, 864] {
            XCTAssertEqual(SplitKeyboardLayout.manualGeometry(keyboardWidth: width), SplitKeyboardLayout.geometry(keyboardWidth: width), "\(width)")
        }
    }

    func testManualGeometry_under424pt_staysWhole() {
        // 424 = 2 × 180 + 64: the narrowest keyboard that keeps both the halves and the gap.
        assertManualGeometry(width: 424, gap: 64, half: 180)
        XCTAssertNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: 423.5))
        XCTAssertNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: 402))
        XCTAssertNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: 393))
        XCTAssertNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: 0))
    }

    // MARK: - Eligibility

    func testEligibility_phone_staysWholeInBothOrientations() {
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 393, screen: 393, 852)))
        // Landscape: wide enough, but a 430 pt smaller side is a phone's.
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 932, screen: 932, 430)))
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 852, screen: 852, 393)))
    }

    func testEligibility_foldableOuterScreen_staysWholeInBothOrientations() {
        // 466 × 678 pt: the smaller side is under 600 pt, so even landscape (678 pt wide) stays
        // whole. Only the callout's Split splits it.
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(outerPortrait))
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(outerLandscape))
    }

    func testEligibility_foldableInnerScreen_splitsInBothOrientations() {
        // 626 × 890 pt: the smaller side passes 600 pt.
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(innerLandscape))
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(innerPortrait))
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(metrics(keyboard: 720, screen: 720, 960)))
    }

    func testEligibility_iPad_splitsLikeAnAndroidTablet() {
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(metrics(keyboard: 1024, screen: 1024, 1366)))
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(metrics(keyboard: 1366, screen: 1366, 1024)))
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(metrics(keyboard: 744, screen: 744, 1133)))
    }

    func testEligibility_thresholdsAreInclusive() {
        XCTAssertTrue(SplitKeyboardTrigger.isEligible(metrics(keyboard: 600, screen: 600, 800)))
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 599.5, screen: 599.5, 800)))
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 800, screen: 800, 599)))
    }

    func testEligibility_emptyScreen_staysWhole() {
        XCTAssertFalse(SplitKeyboardTrigger.isEligible(metrics(keyboard: 700, screen: 0, 0)))
    }

    // MARK: - Whether the callout offers Split

    func testCanOfferSplit_windowThatSplitsByItself() {
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: foldable))
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: innerPortrait))
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: metrics(keyboard: 1024, screen: 1024, 1366)))
    }

    func testCanOfferSplit_wideEnoughForAManualSplit() {
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: outerPortrait))
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: outerLandscape))
        // Phones in landscape, and 430 / 440 pt phones in portrait.
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: metrics(keyboard: 852, screen: 852, 393)))
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: metrics(keyboard: 430, screen: 430, 932)))
        XCTAssertTrue(SplitKeyboardTrigger.canOfferSplit(metrics: metrics(keyboard: 424, screen: 424, 900)))
    }

    func testCanOfferSplit_under424pt_hidesSplit() {
        // Too narrow even for a manual split: a tap could change nothing, so the cell is hidden.
        for width: CGFloat in [423.5, 402, 393, 375] {
            let phone = metrics(keyboard: width, screen: width, 852)
            XCTAssertFalse(SplitKeyboardTrigger.canOfferSplit(metrics: phone), "\(width)")
            XCTAssertEqual(SplitKeyboardTrigger.resolve(metrics: phone, isEnabled: true, oneHandedMode: .off), .whole, "\(width)")
            XCTAssertEqual(SplitKeyboardTrigger.resolve(metrics: phone, isEnabled: true, oneHandedMode: .left), .whole, "\(width)")
        }
    }

    func testResolve_carriesCanOfferSplit() {
        for screen in [foldable, innerPortrait, outerPortrait, outerLandscape, metrics(keyboard: 393, screen: 393, 852)] {
            for mode in [OneHandedMode.off, .left] {
                let state = SplitKeyboardTrigger.resolve(metrics: screen, isEnabled: true, oneHandedMode: mode)
                XCTAssertEqual(state.canOfferSplit, SplitKeyboardTrigger.canOfferSplit(metrics: screen), "\(screen.keyboardWidth) \(mode.rawValue)")
            }
        }
    }

    // MARK: - Resolve and one-handed precedence

    func testResolve_enabledOnAnEligibleWindow_splitsWithTheGeometry() {
        let state = SplitKeyboardTrigger.resolve(metrics: foldable, isEnabled: true, oneHandedMode: .off)
        XCTAssertTrue(state.isEligible)
        XCTAssertEqual(state.geometry, SplitKeyboardLayout.geometry(keyboardWidth: 864))
    }

    func testResolve_foldableInnerScreen_splitsByItself() {
        for inner in [innerLandscape, innerPortrait] {
            let state = SplitKeyboardTrigger.resolve(metrics: inner, isEnabled: true, oneHandedMode: .off)
            XCTAssertEqual(state.geometry, SplitKeyboardLayout.geometry(keyboardWidth: inner.keyboardWidth))
        }
    }

    func testResolve_settingOff_staysWholeButEligible() {
        let state = SplitKeyboardTrigger.resolve(metrics: foldable, isEnabled: false, oneHandedMode: .off)
        XCTAssertEqual(state, SplitKeyboardTrigger.State(isEligible: true, canOfferSplit: true, geometry: nil))
    }

    func testResolve_oneHandedMode_takesPrecedenceOverSplit() {
        for mode in [OneHandedMode.left, .right] {
            let state = SplitKeyboardTrigger.resolve(metrics: foldable, isEnabled: true, oneHandedMode: mode)
            XCTAssertNil(state.geometry, mode.rawValue)
            XCTAssertTrue(state.isEligible, mode.rawValue)
            let manual = SplitKeyboardTrigger.resolve(
                metrics: outerLandscape,
                isEnabled: true,
                manualSplit: ManualSplit(screenSize: outerLandscape.screenSize),
                oneHandedMode: mode,
            )
            XCTAssertEqual(manual, wholeButSplittable, mode.rawValue)
        }
    }

    func testResolve_ineligibleWindow_isWholeWithoutAManualSplit() {
        let phone = metrics(keyboard: 393, screen: 393, 852)
        XCTAssertEqual(SplitKeyboardTrigger.resolve(metrics: phone, isEnabled: true, oneHandedMode: .off), .whole)
        XCTAssertEqual(SplitKeyboardTrigger.resolve(metrics: outerLandscape, isEnabled: true, oneHandedMode: .off), wholeButSplittable)
    }

    func testResolve_manualSplit_splitsTheFoldableOuterScreen() {
        for outer in [outerPortrait, outerLandscape] {
            let state = SplitKeyboardTrigger.resolve(
                metrics: outer,
                isEnabled: false,
                manualSplit: ManualSplit(screenSize: outer.screenSize),
                oneHandedMode: .off,
            )
            XCTAssertFalse(state.isEligible)
            guard let geometry = state.geometry else {
                XCTFail("\(outer.keyboardWidth) pt should split by hand")
                continue
            }
            XCTAssertEqual(geometry, SplitKeyboardLayout.manualGeometry(keyboardWidth: outer.keyboardWidth))
            XCTAssertGreaterThanOrEqual(geometry.halfWidth, SplitKeyboardLayout.minimumHalfWidth)
            XCTAssertGreaterThanOrEqual(geometry.gapWidth, SplitKeyboardLayout.manualMinimumGapWidth)
        }
    }

    func testResolve_manualSplit_endsWhenTheKeyboardTurnsTooNarrowOnTheSameScreen() {
        // An iPad window: the screen keeps its size while the keyboard narrows under 424 pt.
        let screen = CGSize(width: 1024, height: 1366)
        let manual = ManualSplit(screenSize: screen)
        let wide = Metrics(keyboardWidth: 500, screenSize: screen)
        let narrow = Metrics(keyboardWidth: 320, screenSize: screen)
        XCTAssertEqual(SplitKeyboardTrigger.keptManualSplit(manual, metrics: wide, oneHandedMode: .off), manual)
        XCTAssertNotNil(
            SplitKeyboardTrigger.resolve(metrics: wide, isEnabled: true, manualSplit: manual, oneHandedMode: .off).geometry,
        )
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(manual, metrics: narrow, oneHandedMode: .off))
        XCTAssertEqual(
            SplitKeyboardTrigger.resolve(metrics: narrow, isEnabled: true, manualSplit: manual, oneHandedMode: .off),
            .whole,
        )
    }

    func testResolve_manualSplit_endsOnANewScreenSize() {
        // Made in portrait, the outer screen turns to landscape: the automatic rule is back.
        let portrait = ManualSplit(screenSize: outerPortrait.screenSize)
        XCTAssertEqual(
            SplitKeyboardTrigger.resolve(metrics: outerLandscape, isEnabled: true, manualSplit: portrait, oneHandedMode: .off),
            wholeButSplittable,
        )
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(portrait, metrics: outerLandscape, oneHandedMode: .off))
        // Unfolded: the inner screen splits by itself, under the setting.
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(portrait, metrics: innerPortrait, oneHandedMode: .off))
        XCTAssertNil(
            SplitKeyboardTrigger.resolve(metrics: innerPortrait, isEnabled: false, manualSplit: portrait, oneHandedMode: .off).geometry,
        )
        // Same screen size: kept.
        XCTAssertEqual(SplitKeyboardTrigger.keptManualSplit(portrait, metrics: outerPortrait, oneHandedMode: .off), portrait)
    }

    func testKeptManualSplit_oneHandedModeEndsIt() {
        let manual = ManualSplit(screenSize: outerLandscape.screenSize)
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(manual, metrics: outerLandscape, oneHandedMode: .left))
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(manual, metrics: outerLandscape, oneHandedMode: .right))
        XCTAssertNil(SplitKeyboardTrigger.keptManualSplit(nil, metrics: outerLandscape, oneHandedMode: .off))
    }

    // MARK: - Split toggle

    func testNextToggleState_eligibleWindow_togglesTheSettingLikeAndroid() {
        // Split on → off.
        assertNextToggle(from: ToggleState(oneHandedMode: .off, isEnabled: true), on: foldable, to: ToggleState(oneHandedMode: .off, isEnabled: false))
        // Split off → on.
        assertNextToggle(from: ToggleState(oneHandedMode: .off, isEnabled: false), on: foldable, to: ToggleState(oneHandedMode: .off, isEnabled: true))
        // One-handed → leave it and split, whether the setting was on or off.
        assertNextToggle(from: ToggleState(oneHandedMode: .left, isEnabled: true), on: foldable, to: ToggleState(oneHandedMode: .off, isEnabled: true))
        assertNextToggle(from: ToggleState(oneHandedMode: .right, isEnabled: false), on: innerPortrait, to: ToggleState(oneHandedMode: .off, isEnabled: true))
    }

    func testNextToggleState_ineligibleWindow_togglesAManualSplitAndKeepsTheSetting() {
        for outer in [outerPortrait, outerLandscape] {
            let manual = ManualSplit(screenSize: outer.screenSize)
            for isEnabled in [true, false] {
                // Whole → split by hand; the stored setting is untouched.
                let on = SplitKeyboardTrigger.nextToggleState(ToggleState(oneHandedMode: .off, isEnabled: isEnabled), metrics: outer)
                XCTAssertEqual(on, ToggleState(oneHandedMode: .off, isEnabled: isEnabled, manualSplit: manual))
                XCTAssertNotNil(SplitKeyboardTrigger.resolve(metrics: outer, isEnabled: isEnabled, manualSplit: on.manualSplit, oneHandedMode: on.oneHandedMode).geometry)
                // Split → whole.
                let off = SplitKeyboardTrigger.nextToggleState(on, metrics: outer)
                XCTAssertEqual(off, ToggleState(oneHandedMode: .off, isEnabled: isEnabled))
                XCTAssertEqual(SplitKeyboardTrigger.resolve(metrics: outer, isEnabled: isEnabled, manualSplit: off.manualSplit, oneHandedMode: off.oneHandedMode), wholeButSplittable)
            }
            // One-handed → leave it and split by hand.
            assertNextToggle(from: ToggleState(oneHandedMode: .left, isEnabled: true), on: outer, to: ToggleState(oneHandedMode: .off, isEnabled: true, manualSplit: manual))
            // A manual split left from another screen size counts as whole: split here.
            let stale = ToggleState(oneHandedMode: .off, isEnabled: true, manualSplit: ManualSplit(screenSize: CGSize(width: 1, height: 1)))
            assertNextToggle(from: stale, on: outer, to: ToggleState(oneHandedMode: .off, isEnabled: true, manualSplit: manual))
        }
    }

    func testNextToggleState_tooNarrowForAManualSplit_changesNothing() {
        // The callout hides Split here (`canOfferSplit`); a tap that still arrives changes nothing.
        let phone = metrics(keyboard: 393, screen: 393, 852)
        for current in [ToggleState(oneHandedMode: .off, isEnabled: true), ToggleState(oneHandedMode: .left, isEnabled: false)] {
            assertNextToggle(from: current, on: phone, to: current)
        }
    }

    // MARK: - Which pages split

    func testIsSplittable_lettersAndBothSymbolPagesOnly() {
        XCTAssertTrue(CustomLayoutService.isSplittable(.alphabetic))
        XCTAssertTrue(CustomLayoutService.isSplittable(.numeric))
        XCTAssertTrue(CustomLayoutService.isSplittable(.symbolic))
        XCTAssertFalse(CustomLayoutService.isSplittable(.emojis))
    }

    // MARK: - Row rules

    func testHalves_tenKeyRow_breaksEvenly() {
        assertHalves(of: TaigiLayouts.Alphabetic.qwerty_TL_iPhone[1], left: chars("qwert"), right: chars("yuiop"))
        // PhahTaigi's 10-key home row ends in `-`: nothing repeats.
        assertHalves(
            of: TaigiLayouts.Alphabetic.phahTaigi_iPhone[2],
            left: chars("asdfg"),
            right: chars("hjkl") + [.char("-")],
        )
    }

    func testHalves_nineKeyHomeRow_breaksAfterG() {
        assertHalves(of: TaigiLayouts.Alphabetic.qwerty_TL_iPhone[2], left: chars("asdfg"), right: chars("hjkl"))
    }

    func testHalves_nineKeyShiftRow_breaksAfterV() {
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_TL_iPhone[3],
            left: [.shift] + chars("zxcv"),
            right: chars("bnm") + [.backspace],
        )
        // PhahTaigi: `v` sits in the same place.
        assertHalves(
            of: TaigiLayouts.Alphabetic.phahTaigi_iPhone[3],
            left: [.shift, .char(",", fullWidth: "，"), .char(".", fullWidth: "。"), .char("c"), .char("v")],
            right: chars("bnm") + [.backspace],
        )
    }

    func testHalves_nineKeySymbolRows_giveTheCenterKeyToTheLeft() {
        assertHalves(
            of: TaigiLayouts.Numeric.iPhone[3],
            left: [.symbolic, .char(".", fullWidth: "。"), .char(",", fullWidth: "，"), .char("?", fullWidth: "？"), .char("!", fullWidth: "！")],
            right: [.char("*"), .char("+"), .char("@"), .backspace],
        )
        assertHalves(
            of: TaigiLayouts.Symbolic.iPhone[3],
            left: [.numeric, .char("±"), .char("×"), .char("÷"), .char("≠")],
            right: [.char("≈"), .char("∞"), .char("√"), .backspace],
        )
    }

    func testHalves_bottomRows_repeatTheSpaceBarAtTheInnerEdges() {
        // 7 keys, midpoint 4, space at 3.
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_TL_iPhone[4],
            left: [.numeric, .emoji, .char(",", fullWidth: "，"), .space],
            right: [.space, .char("-"), .translate, .return],
        )
        // 8 keys with the globe, space right at the midpoint 4.
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_TL_withGlobe[4],
            left: [.numeric, .globe, .emoji, .char(",", fullWidth: "，"), .space],
            right: [.space, .char("-"), .translate, .return],
        )
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_English_iPhone[4],
            left: [.numeric, .emoji, .space],
            right: [.space, .return],
        )
        assertHalves(
            of: TaigiLayouts.Alphabetic.phahTaigi_iPhone[4],
            left: [.numeric, .emoji, .space],
            right: [.space, .translate, .return],
        )
        assertHalves(
            of: TaigiLayouts.Symbolic.iPhone[4],
            left: [.alphabetic, .emoji, .space],
            right: [.space, .translate, .return],
        )
    }

    func testHalves_shortBottomRow_repeatsASpaceBarUpToIndexFour() {
        // English with the globe key (an iPad) in a URL / email field: 6 keys, midpoint 3, space
        // at 4. Android repeats a space bar up to index max(midpoint, 4).
        let fieldKeys: [(Keyboard.TextInputType, String)] = [(.url, "/"), (.emailAddress, "@")]
        for (inputType, key) in fieldKeys {
            let row = CustomLayoutService.applyInputTypeKey(TaigiLayouts.Alphabetic.qwerty_English_withGlobe, inputType: inputType)[4]
            assertHalves(of: row, left: [.numeric, .globe, .emoji, .char(key), .space], right: [.space, .return])
        }
        // PhahTaigi / MOE1 with the globe key and the 文 key hidden (`LayoutConverter.convert`
        // drops it before the split), in a URL field: the same 6 keys.
        for layout in [KeyboardLayoutType.phahTaigi, .moe1] {
            let rows = CustomLayoutService.applyInputTypeKey(
                TaigiLayouts.Alphabetic.table(layout, script: .tl, withGlobe: true),
                inputType: .url,
            )
            let row = (rows.last ?? []).filter { $0 != .translate }
            let (left, right) = SplitKeyboardLayout.halves(of: row)
            XCTAssertEqual(left.last, .space, layout.rawValue)
            XCTAssertEqual(right.first, .space, layout.rawValue)
            XCTAssertEqual(left + right.dropFirst(), row, layout.rawValue)
        }
        // A space bar past index 4 and past the midpoint is still not repeated.
        assertHalves(
            of: chars("abcde") + [.space, .return],
            left: chars("abcd"),
            right: [.char("e"), .space, .return],
        )
    }

    func testHalves_tpsBottomRow_lateSpaceBarIsNotRepeated() {
        // 9 keys, midpoint 5, space at 6: a clean 5 | 4 break, like Android.
        assertHalves(
            of: TaigiLayouts.Alphabetic.tps_iPhone[4],
            left: [.numeric, .char("ㄌ"), .char("ㆡ"), .char("ㄙ"), .char("ㆨ")],
            right: [.char("ㆤ"), .space, .emoji, .return],
        )
    }

    func testHalves_shortRows() {
        assertHalves(of: [], left: [], right: [])
        // One key: nothing to repeat.
        assertHalves(of: chars("x"), left: chars("x"), right: [])
        assertHalves(of: chars("ab"), left: chars("a"), right: chars("b"))
        // An odd row gives its extra key to the left half; nothing repeats.
        assertHalves(of: chars("abc"), left: chars("ab"), right: chars("c"))
    }

    /// Every built-in page: no key is lost or moved; at most the space bar repeats, at the inner
    /// edge of both halves.
    func testHalves_everyBuiltInRow_keepsItsKeysInOrder() {
        for (name, _, rows) in Self.builtInPages {
            for (index, row) in rows.enumerated() {
                let (left, right) = SplitKeyboardLayout.halves(of: row)
                let label = "\(name) row \(index)"
                XCTAssertFalse(left.isEmpty, label)
                XCTAssertFalse(right.isEmpty, label)
                if left + right != row {
                    XCTAssertEqual(left.last, .space, label)
                    XCTAssertEqual(right.first, .space, label)
                    XCTAssertEqual(left + right.dropFirst(), row, label)
                }
            }
        }
    }

    // MARK: - Key widths

    func testWidths_fullHalfOfLetters_fillsItExactly() {
        let (widths, slack) = SplitKeyboardLayout.widths(of: letters(5), letterWidth: 0.08, halfWidth: 0.4)
        assertEqual(widths, [0.08, 0.08, 0.08, 0.08, 0.08])
        XCTAssertEqual(slack, 0, accuracy: 1e-9)
    }

    func testWidths_shiftBesideFourLetters_shrinksToFit() {
        // Shift 1.2 + 4 letters would be 5.2 letter keys: Shift gives up the 0.2.
        let (widths, slack) = SplitKeyboardLayout.widths(
            of: [.fixed(1.2)] + letters(4),
            letterWidth: 0.08,
            halfWidth: 0.4,
        )
        assertEqual(widths, [0.08, 0.08, 0.08, 0.08, 0.08])
        XCTAssertEqual(slack, 0, accuracy: 1e-9)
    }

    func testWidths_shortHalf_leavesSlackForTheGap() {
        let (widths, slack) = SplitKeyboardLayout.widths(of: letters(4), letterWidth: 0.08, halfWidth: 0.4)
        assertEqual(widths, [0.08, 0.08, 0.08, 0.08])
        XCTAssertEqual(slack, 0.08, accuracy: 1e-9)
    }

    func testWidths_spaceBar_takesWhatItsHalfLeaves() {
        // 123 0.95, emoji 0.95, `,` 1, space: 0.4 - 0.08 - 0.152 = 0.168.
        let left = SplitKeyboardLayout.widths(
            of: [.fixed(0.95), .fixed(0.95), .letters(1), .flexible],
            letterWidth: 0.08,
            halfWidth: 0.4,
        )
        assertEqual(left.widths, [0.076, 0.076, 0.08, 0.168])
        XCTAssertEqual(left.slack, 0, accuracy: 1e-9)
        // space, `-` 1, 文 1.2, Return 1.2: 0.4 - 0.08 - 0.192 = 0.128.
        let right = SplitKeyboardLayout.widths(
            of: [.flexible, .letters(1), .fixed(1.2), .fixed(1.2)],
            letterWidth: 0.08,
            halfWidth: 0.4,
        )
        assertEqual(right.widths, [0.128, 0.08, 0.096, 0.096])
    }

    func testLetterWidth_sizesForTheWidestHalfButNeverFewerThanFive() {
        XCTAssertEqual(SplitKeyboardLayout.letterWidth(halves: [letters(5), letters(4)], halfWidth: 0.4), 0.08, accuracy: 1e-9)
        XCTAssertEqual(SplitKeyboardLayout.letterWidth(halves: [letters(3)], halfWidth: 0.4), 0.08, accuracy: 1e-9)
        XCTAssertEqual(SplitKeyboardLayout.letterWidth(halves: [letters(6)], halfWidth: 0.42), 0.07, accuracy: 1e-9)
        // A function key counts at most one letter key; a `.letters` key all of its width.
        XCTAssertEqual(
            SplitKeyboardLayout.letterWidth(halves: [[.fixed(1.3)] + letters(5)], halfWidth: 0.42),
            0.07,
            accuracy: 1e-9,
        )
        XCTAssertEqual(
            SplitKeyboardLayout.letterWidth(halves: [[.letters(2)] + letters(4)], halfWidth: 0.42),
            0.07,
            accuracy: 1e-9,
        )
    }

    /// Every built-in page splits into two equal halves with letter keys a tenth of the key area
    /// (two halves), on every row.
    func testWidths_everyBuiltInPage_hasEqualHalvesAndUniformLetters() {
        let halfWidth: CGFloat = 0.41
        for (name, _, rows) in Self.builtInPages {
            let halves = rows.map { SplitKeyboardLayout.halves(of: $0) }
            let allHalves = halves.flatMap { [$0.left, $0.right] }
            let sizes = allHalves.map { half in
                half.map(SplitKeyboardLayout.keySize)
            }
            let letterWidth = SplitKeyboardLayout.letterWidth(halves: sizes, halfWidth: halfWidth)
            XCTAssertEqual(letterWidth, halfWidth / 5, accuracy: 1e-9, name)
            for (index, (keys, size)) in zip(allHalves, sizes).enumerated() {
                let label = "\(name) half \(index)"
                let (widths, slack) = SplitKeyboardLayout.widths(of: size, letterWidth: letterWidth, halfWidth: halfWidth)
                XCTAssertEqual(widths.reduce(0, +) + slack, halfWidth, accuracy: 1e-9, label)
                for (key, width) in zip(keys, widths) {
                    if case .char = key {
                        XCTAssertEqual(width, letterWidth, accuracy: 1e-9, label)
                    }
                    XCTAssertGreaterThan(width, 0, label)
                }
            }
        }
    }

    // MARK: - Split key sizes

    func testKeySize_androidSplitRatiosInBothOrientations() {
        // Android `KeyboardLayoutSolver` SPLIT_* over a 0.1 letter slot (#1272).
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .char("a")), .letters(1))
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .space), .flexible)
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .shift), .fixed(1.2))
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .backspace), .fixed(1.2))
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .return), .fixed(1.2))
        XCTAssertEqual(SplitKeyboardLayout.keySize(for: .translate), .fixed(1.2))
        for key in [KeyDef.numeric, .symbolic, .alphabetic, .globe, .emoji] {
            XCTAssertEqual(SplitKeyboardLayout.keySize(for: key), .fixed(0.95), "\(key)")
        }
    }

    // MARK: - Inner hit zones

    func testInnerHitZones_onlyBetweenTwoCharacterKeys() {
        XCTAssertTrue(SplitKeyboardLayout.hasInnerHitZones(left: chars("asdfg"), right: chars("hjkl")))
        XCTAssertTrue(SplitKeyboardLayout.hasInnerHitZones(left: [.shift] + chars("zxcv"), right: chars("bnm") + [.backspace]))
        XCTAssertFalse(SplitKeyboardLayout.hasInnerHitZones(left: [.numeric, .space], right: [.space, .return]))
        XCTAssertFalse(SplitKeyboardLayout.hasInnerHitZones(left: chars("a"), right: []))
    }

    func testInnerHitZoneWidth_halfALetterKeyCappedAtAQuarterOfTheGap() {
        XCTAssertEqual(SplitKeyboardLayout.innerHitZoneWidth(letterWidth: 0.08, gapWidth: 0.2), 0.04, accuracy: 1e-9)
        // A narrow manual gap: the two zones leave its middle half empty.
        XCTAssertEqual(SplitKeyboardLayout.innerHitZoneWidth(letterWidth: 0.08, gapWidth: 0.12), 0.03, accuracy: 1e-9)
    }

    func testInnerHitZoneAction_typesItsCharacterOnly() {
        XCTAssertEqual(LayoutConverter.innerHitZoneCharacter(of: LayoutConverter.innerHitZoneAction(typing: "g")), "g")
        XCTAssertEqual(LayoutConverter.innerHitZoneCharacter(of: LayoutConverter.innerHitZoneAction(typing: "，")), "，")
        XCTAssertNil(LayoutConverter.innerHitZoneCharacter(of: .custom(named: "translate")))
        XCTAssertNil(LayoutConverter.innerHitZoneCharacter(of: .custom(named: LayoutConverter.innerHitZoneActionPrefix)))
        XCTAssertNil(LayoutConverter.innerHitZoneCharacter(of: .character("g")))
    }

    // MARK: - Converted rows

    @MainActor
    func testConvert_oddLetterRow_putsInnerHitZonesInTheGap() {
        let row = splitConverter(gapFraction: 0.2).convert([chars("asdfghjkl")]).itemRows[0]
        let letterActions = "asdfghjkl".map { KeyboardAction.character(String($0)) }
        XCTAssertEqual(
            row.map(\.action),
            Array(letterActions[..<5]) + [
                LayoutConverter.innerHitZoneAction(typing: "h"),
                .none,
                LayoutConverter.innerHitZoneAction(typing: "g"),
            ] + Array(letterActions[5...]),
        )
        let shares = row.map(share)
        XCTAssertEqual(shares.reduce(0, +), 1, accuracy: 1e-9)
        // Half a letter key each (0.4 / 5 = 0.08 a letter), the gap's middle keeps the rest.
        XCTAssertEqual(shares[5], 0.04, accuracy: 1e-9)
        XCTAssertEqual(shares[7], 0.04, accuracy: 1e-9)
        // The gap is 0.2 plus the right half's slack of one letter key (0.08).
        XCTAssertEqual(shares[6], 0.28 - 2 * 0.04, accuracy: 1e-9)
    }

    @MainActor
    func testConvert_bottomRow_repeatsTheSpaceBarWithoutHitZones() {
        let row = splitConverter(gapFraction: 0.2).convert([[.numeric, .emoji, .space, .return]]).itemRows[0]
        XCTAssertEqual(row.map(\.action), [.keyboardType(.numeric), .keyboardType(.emojis), .space, .none, .space, .primary(.return)])
        XCTAssertEqual(row.map(share).reduce(0, +), 1, accuracy: 1e-9)
    }

    @MainActor
    func testKeyboardLayout_splitsOnlyTheSplittablePages() {
        let context = KeyboardContext(settings: KeyboardSettings())
        let service = CustomLayoutService()
        for keyboardType in [Keyboard.KeyboardType.alphabetic, .numeric, .symbolic] {
            context.keyboardType = keyboardType
            let rows = service.keyboardLayout(for: context, splitGapFraction: 0.2).itemRows
            XCTAssertFalse(rows.isEmpty, "\(keyboardType)")
            for row in rows {
                XCTAssertTrue(row.contains { $0.action == .none }, "\(keyboardType) splits")
            }
        }
        context.keyboardType = .emojis
        for row in service.keyboardLayout(for: context, splitGapFraction: 0.2).itemRows {
            XCTAssertFalse(row.contains { $0.action == .none }, "emojis stay whole")
        }
        context.keyboardType = .alphabetic
        for row in service.keyboardLayout(for: context).itemRows {
            XCTAssertFalse(row.contains { $0.action == .none }, "no gap without a split")
        }
    }

    // MARK: - Helpers

    private var foldable: Metrics {
        metrics(keyboard: 864, screen: 864, 864)
    }

    /// Whole keys on a screen that does not split by itself but fits a manual split: the callout
    /// still offers Split.
    private var wholeButSplittable: SplitKeyboardTrigger.State {
        SplitKeyboardTrigger.State(isEligible: false, canOfferSplit: true, geometry: nil)
    }

    /// A book-style foldable's outer screen (1398 × 2034 px at 3×) and inner screen
    /// (1878 × 2670 px at 3×), the keyboard as wide as the screen.
    private var outerPortrait: Metrics {
        metrics(keyboard: 466, screen: 466, 678)
    }

    private var outerLandscape: Metrics {
        metrics(keyboard: 678, screen: 678, 466)
    }

    private var innerPortrait: Metrics {
        metrics(keyboard: 626, screen: 626, 890)
    }

    private var innerLandscape: Metrics {
        metrics(keyboard: 890, screen: 890, 626)
    }

    private func metrics(keyboard width: CGFloat, screen screenWidth: CGFloat, _ screenHeight: CGFloat) -> Metrics {
        Metrics(keyboardWidth: width, screenSize: CGSize(width: screenWidth, height: screenHeight))
    }

    private func assertGeometry(
        width: CGFloat,
        gap: CGFloat,
        half: CGFloat,
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        guard let geometry = SplitKeyboardLayout.geometry(keyboardWidth: width) else {
            return XCTFail("\(width) pt should split", file: file, line: line)
        }
        XCTAssertEqual(geometry.gapWidth, gap, accuracy: 1e-9, "gap", file: file, line: line)
        XCTAssertEqual(geometry.halfWidth, half, accuracy: 1e-9, "half", file: file, line: line)
        XCTAssertEqual(geometry.gapFraction, gap / width, accuracy: 1e-9, "fraction", file: file, line: line)
    }

    private func assertManualGeometry(
        width: CGFloat,
        gap: CGFloat,
        half: CGFloat,
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        guard let geometry = SplitKeyboardLayout.manualGeometry(keyboardWidth: width) else {
            return XCTFail("\(width) pt should split by hand", file: file, line: line)
        }
        XCTAssertEqual(geometry.gapWidth, gap, accuracy: 1e-9, "gap", file: file, line: line)
        XCTAssertEqual(geometry.halfWidth, half, accuracy: 1e-9, "half", file: file, line: line)
        XCTAssertGreaterThanOrEqual(geometry.halfWidth, SplitKeyboardLayout.minimumHalfWidth, file: file, line: line)
    }

    private func assertNextToggle(
        from current: ToggleState,
        on metrics: Metrics,
        to expected: ToggleState,
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        XCTAssertEqual(SplitKeyboardTrigger.nextToggleState(current, metrics: metrics), expected, file: file, line: line)
    }

    @MainActor
    private func splitConverter(gapFraction: CGFloat) -> LayoutConverter {
        let context = KeyboardContext(settings: KeyboardSettings())
        return LayoutConverter(
            context: context,
            config: KeyboardLayoutConfiguration.standard(for: context),
            splitGapFraction: gapFraction,
        )
    }

    /// An item's share of its row; every split item has an explicit percentage.
    private func share(_ item: KeyboardLayoutItem) -> CGFloat {
        guard case let .percentage(value) = item.size.width else {
            XCTFail("\(item.action) has no percentage width")
            return 0
        }
        return value
    }

    private func chars(_ letters: String) -> [KeyDef] {
        letters.map { .char(String($0)) }
    }

    private func letters(_ count: Int) -> [SplitKeyboardLayout.KeySize] {
        Array(repeating: .letters(1), count: count)
    }

    private func assertEqual(
        _ actual: [CGFloat],
        _ expected: [CGFloat],
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        XCTAssertEqual(actual.count, expected.count, "count", file: file, line: line)
        for (a, e) in zip(actual, expected) {
            XCTAssertEqual(a, e, accuracy: 1e-9, file: file, line: line)
        }
    }

    private func assertHalves(
        of row: [KeyDef],
        left: [KeyDef],
        right: [KeyDef],
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        let halves = SplitKeyboardLayout.halves(of: row)
        XCTAssertEqual(halves.left, left, "left half", file: file, line: line)
        XCTAssertEqual(halves.right, right, "right half", file: file, line: line)
    }

    /// Every page with the layout type it is shown under; the shared pages (English, numeric,
    /// symbolic) are shown under every layout type, which sets their 文 key's width.
    private static var builtInPages: [(String, KeyboardLayoutType, [[KeyDef]])] {
        var pages: [(String, KeyboardLayoutType, [[KeyDef]])] = []
        let sharedPages: [(String, [[KeyDef]])] = [
            ("english", TaigiLayouts.Alphabetic.qwerty_English_iPhone),
            ("english/globe", TaigiLayouts.Alphabetic.qwerty_English_withGlobe),
            ("numeric", TaigiLayouts.Numeric.iPhone),
            ("numeric/globe", TaigiLayouts.Numeric.withGlobe),
            ("symbolic", TaigiLayouts.Symbolic.iPhone),
            ("symbolic/globe", TaigiLayouts.Symbolic.withGlobe),
        ]
        for layout in KeyboardLayoutType.allCases {
            for script in [LayoutScript.tl, .poj] {
                for withGlobe in [false, true] {
                    pages.append((
                        "\(layout.rawValue)/\(script.rawValue)/globe=\(withGlobe)",
                        layout,
                        TaigiLayouts.Alphabetic.table(layout, script: script, withGlobe: withGlobe),
                    ))
                }
            }
            for (name, rows) in sharedPages {
                pages.append(("\(layout.rawValue)/\(name)", layout, rows))
            }
        }
        return pages
    }
}
