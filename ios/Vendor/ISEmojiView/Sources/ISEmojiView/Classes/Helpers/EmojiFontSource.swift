// TaigiKeyboard: local patch — hands out the emoji font in a way that frees the glyph images behind it.

import CoreText
import UIKit

/// The font for the next emoji to draw.
///
/// CoreText keeps the full-size image of every emoji it has drawn (about 112 KB each) for as long as the font's
/// `CGFont` lives, with no limit, and all fonts made by name share one. Scrolling the palette then took the keyboard
/// extension to 200 MB. A `CGFont` opened from the font's file has images of its own, so replacing it after a batch
/// of emoji frees the ones no longer on screen.
@MainActor
enum EmojiFontSource {
    /// About one screen of the palette. The images of this many emoji stay in memory; the popup's buttons keep theirs
    /// until the next popup.
    private static let emojiPerFont = 40

    private static let url = EmojiFont.flatMap {
        CTFontCopyAttribute($0 as CTFont, kCTFontURLAttribute) as? URL
    }

    private static var font: UIFont?
    private static var remaining = 0

    static func next() -> UIFont? {
        if remaining == 0 {
            font = autoreleasepool { makeFont() }
            remaining = emojiPerFont
        }
        remaining -= 1
        return font
    }

    /// The shared font where the font's file cannot be opened: the emoji still show, without the saving.
    private static func makeFont() -> UIFont? {
        guard let shared = EmojiFont, let url,
              let provider = CGDataProvider(url: url as CFURL),
              let graphicsFont = CGFont(provider)
        else {
            assertionFailure("[EMOJI] the emoji font's file cannot be opened: \(String(describing: url))")
            return EmojiFont
        }
        return CTFontCreateWithGraphicsFont(graphicsFont, shared.pointSize, nil, nil) as UIFont
    }
}
