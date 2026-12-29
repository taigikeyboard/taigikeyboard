//
//  EmojiCollectionCell.swift
//  ISEmojiView
//
//  Created by Beniamin Sarkisyan on 01/08/2018.
//

import Foundation
import UIKit

class EmojiCollectionCell: UICollectionViewCell {
    // MARK: - Private variables

    // TaigiKeyboard: local patch — draws the emoji itself, because a label keeps its font, and with it the images
    // of every emoji drawn from that font (`EmojiFontSource`).
    private final class EmojiDrawingView: UIView {
        var emoji = "" {
            didSet { setNeedsDisplay() }
        }

        override func draw(_: CGRect) {
            guard let font = EmojiFontSource.next() else { return }
            let text = NSAttributedString(string: emoji, attributes: [.font: font])
            let size = text.size()
            text.draw(at: CGPoint(x: (bounds.width - size.width) / 2, y: (bounds.height - size.height) / 2))
        }
    }

    private let emojiView = EmojiDrawingView()

    // MARK: - Override functions

    override init(frame: CGRect) {
        super.init(frame: frame)
        setupView()
    }

    required init?(coder aDecoder: NSCoder) {
        super.init(coder: aDecoder)
        setupView()
    }

    // MARK: - Internal functions

    func setEmoji(_ emoji: String) {
        emojiView.emoji = emoji
        accessibilityLabel = emoji
    }

    // MARK: - Private functions

    private func setupView() {
        emojiView.frame = bounds
        emojiView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        emojiView.isOpaque = false
        emojiView.contentMode = .redraw
        addSubview(emojiView)
        // As the label did for VoiceOver.
        isAccessibilityElement = true
        accessibilityTraits = .staticText
    }
}
