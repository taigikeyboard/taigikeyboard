import KeyboardKit
@testable import TaigiKeyboard
import UIKit
import XCTest

@MainActor
final class EnglishLayoutTests: XCTestCase {
    private func withCleanSharedSettings(_ body: () -> Void) {
        let defaults = SharedSettings.sharedUserDefaults
        let savedDomain = defaults.persistentDomain(forName: SharedSettings.appGroupId)
        defer {
            if let savedDomain {
                defaults.setPersistentDomain(savedDomain, forName: SharedSettings.appGroupId)
            } else {
                defaults.removePersistentDomain(forName: SharedSettings.appGroupId)
            }
        }
        defaults.removePersistentDomain(forName: SharedSettings.appGroupId)
        body()
    }

    private func assertPercentageWidth(
        _ item: KeyboardLayoutItem,
        equals expected: CGFloat,
        _ message: String,
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        guard case let .percentage(actual) = item.size.width else {
            return XCTFail("Expected .percentage(\(expected)) for \(message), got \(item.size.width)", file: file, line: line)
        }
        XCTAssertEqual(actual, expected, accuracy: 1e-9, message, file: file, line: line)
    }

    func testEnglishLayout_returnButtonWidth_matchesStockIOSInPortraitAndLandscape() {
        XCTAssertEqual(LayoutConverter.returnButtonWidth(isPortrait: true, usesWideReturnKey: true), 0.25, accuracy: 1e-9)
        XCTAssertEqual(LayoutConverter.returnButtonWidth(isPortrait: false, usesWideReturnKey: true), 0.195, accuracy: 1e-9)
        XCTAssertEqual(LayoutConverter.returnButtonWidth(isPortrait: true, usesWideReturnKey: false), 0.15, accuracy: 1e-9)
        XCTAssertEqual(LayoutConverter.returnButtonWidth(isPortrait: false, usesWideReturnKey: false), 0.095, accuracy: 1e-9)
    }

    func testEnglishLayout_wholeRow_usesWideReturnKeyOnlyOnEnglishAlphabetic() {
        let screenBounds = UIScreen.main.bounds
        let isPortrait = screenBounds.height > screenBounds.width
        let expectedEnglish = LayoutConverter.returnButtonWidth(isPortrait: isPortrait, usesWideReturnKey: true)
        let expectedStandard = LayoutConverter.returnButtonWidth(isPortrait: isPortrait, usesWideReturnKey: false)

        withCleanSharedSettings {
            let service = CustomLayoutService()
            SharedSettings.shared.inputMode = .english

            for inputType in [Keyboard.TextInputType.text, .emailAddress, .url] {
                let context = KeyboardContext(settings: KeyboardSettings())
                context.keyboardType = .alphabetic
                context.textInputType = inputType
                let bottomRow = service.keyboardLayout(for: context).itemRows.last ?? []

                guard let returnItem = bottomRow.first(where: { $0.action == .primary(.return) }) else {
                    return XCTFail("Expected Return key on English alphabetic \(inputType)")
                }
                guard let spaceItem = bottomRow.first(where: { $0.action == .space }) else {
                    return XCTFail("Expected Space key on English alphabetic \(inputType)")
                }
                assertPercentageWidth(returnItem, equals: expectedEnglish, "english alphabetic \(inputType)")
                if case .available = spaceItem.size.width {
                    // Expected flexible space width
                } else {
                    XCTFail("Expected Space key width to be .available on \(inputType), got \(spaceItem.size.width)")
                }
            }

            for keyboardType in [Keyboard.KeyboardType.numeric, .symbolic] {
                let context = KeyboardContext(settings: KeyboardSettings())
                context.keyboardType = keyboardType
                let bottomRow = service.keyboardLayout(for: context).itemRows.last ?? []
                guard let returnItem = bottomRow.first(where: { $0.action == .primary(.return) }) else {
                    return XCTFail("Expected Return key on English \(keyboardType)")
                }
                assertPercentageWidth(returnItem, equals: expectedStandard, "english \(keyboardType)")
            }

            for mode in [InputMode.tl, .poj, .tps] {
                SharedSettings.shared.inputMode = mode
                let context = KeyboardContext(settings: KeyboardSettings())
                context.keyboardType = .alphabetic
                let bottomRow = service.keyboardLayout(for: context).itemRows.last ?? []
                guard let returnItem = bottomRow.first(where: { $0.action == .primary(.return) }) else {
                    return XCTFail("Expected Return key on \(mode) alphabetic")
                }
                assertPercentageWidth(returnItem, equals: expectedStandard, "\(mode) alphabetic")
            }
        }
    }

    func testEnglishLayout_bottomRow_keepsStockIOSKeyOrder() {
        XCTAssertEqual(
            TaigiLayouts.Alphabetic.qwerty_English_iPhone[4],
            [.numeric, .emoji, .space, .return],
        )
        XCTAssertEqual(
            TaigiLayouts.Alphabetic.qwerty_English_withGlobe[4],
            [.numeric, .globe, .emoji, .space, .return],
        )
    }

    func testEnglishLayout_globeVariant_usesWideReturnKey() {
        let screenBounds = UIScreen.main.bounds
        let isPortrait = screenBounds.height > screenBounds.width
        let expectedEnglish = LayoutConverter.returnButtonWidth(isPortrait: isPortrait, usesWideReturnKey: true)

        withCleanSharedSettings {
            SharedSettings.shared.inputMode = .english
            let context = KeyboardContext(settings: KeyboardSettings())
            context.keyboardType = .alphabetic
            let converter = LayoutConverter(
                context: context,
                config: KeyboardLayoutConfiguration.standard(for: context),
                usesWideReturnKey: true,
            )
            for inputType in [Keyboard.TextInputType.text, .emailAddress, .url] {
                let rows = CustomLayoutService.applyInputTypeKey(
                    TaigiLayouts.Alphabetic.qwerty_English_withGlobe,
                    inputType: inputType,
                )
                let bottomRow = converter.convert(rows).itemRows.last ?? []
                XCTAssertTrue(bottomRow.contains { $0.action == .nextKeyboard }, "english globe \(inputType)")
                guard let returnItem = bottomRow.first(where: { $0.action == .primary(.return) }) else {
                    return XCTFail("Expected Return key on English globe row \(inputType)")
                }
                guard let spaceItem = bottomRow.first(where: { $0.action == .space }) else {
                    return XCTFail("Expected Space key on English globe row \(inputType)")
                }
                assertPercentageWidth(returnItem, equals: expectedEnglish, "english globe \(inputType)")
                if case .available = spaceItem.size.width {
                    // Expected flexible space width
                } else {
                    XCTFail("Expected Space key width to be .available on globe \(inputType), got \(spaceItem.size.width)")
                }
            }
        }
    }

    func testEnglishLayout_splitKeyboard_keepsCrossPlatformReturnRatio() {
        withCleanSharedSettings {
            SharedSettings.shared.inputMode = .english
            let context = KeyboardContext(settings: KeyboardSettings())
            context.keyboardType = .alphabetic
            let gapFraction: CGFloat = 0.2
            let halfWidth = (1 - gapFraction) / 2
            let letterWidth = halfWidth / 5
            let bottomRow = CustomLayoutService().keyboardLayout(for: context, splitGapFraction: gapFraction).itemRows.last ?? []
            guard let returnItem = bottomRow.first(where: { $0.action == .primary(.return) }) else {
                return XCTFail("Expected Return key on split English alphabetic row")
            }
            assertPercentageWidth(
                returnItem,
                equals: SplitKeyboardLayout.returnLetters * letterWidth,
                "split english alphabetic return",
            )
        }
    }
}
