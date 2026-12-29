//
//  EmojiPopView.swift
//  ISEmojiView
//
//  Created by Beniamin Sarkisyan on 01/08/2018.
//

import Foundation
import UIKit

protocol EmojiPopViewDelegate: AnyObject {
    /// called when the popView needs to dismiss itself
    func emojiPopViewShouldDismiss(emojiPopView: EmojiPopView)
}

class EmojiPopView: UIView {
    // MARK: - Internal variables

    /// the delegate for callback
    weak var delegate: EmojiPopViewDelegate?

    var currentEmoji: String = ""
    var emojiArray: [String] = []
    // TaigiKeyboard: local patch — host theme fill / border, read on every `setupUI`; nil = white.
    var colors: EmojiViewColors?

    // MARK: - Private variables

    private var locationX: CGFloat = 0.0

    private var emojiButtons: [UIButton] = []
    private var emojisView: UIView = UIView()

    private var emojisX: CGFloat = 0.0
    private var emojisWidth: CGFloat = 0.0

    // TaigiKeyboard: local patch — a keyboard extension cannot draw above its own view, so a
    // popup for the top rows opens below the cell instead: stem on top, body underneath.
    private var isOpeningBelow = false

    /// Top of the body (enlarged emoji + variants) within the popup.
    private var bodyY: CGFloat {
        isOpeningBelow ? BottomPartSize.height : 0
    }

    // MARK: - Init functions

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: EmojiPopViewSize.width, height: EmojiPopViewSize.height))
    }

    required init?(coder aDecoder: NSCoder) {
        super.init(coder: aDecoder)
    }

    // MARK: - Override functions

    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        let result = point.x >= emojisX && point.x <= emojisX + emojisWidth && point.y >= bodyY && point.y <= bodyY + TopPartSize.height

        if !result {
            dismiss()
        }

        return result
    }

    // MARK: - Internal functions

    func move(location: CGPoint, isOpeningBelow: Bool, animation: Bool = true) {
        locationX = location.x
        self.isOpeningBelow = isOpeningBelow
        setupUI()

        UIView.animate(withDuration: animation ? 0.08 : 0, animations: {
            self.alpha = 1
            self.frame = CGRect(x: location.x, y: location.y, width: self.frame.width, height: self.frame.height)
        }, completion: { complate in
            self.isHidden = false
        })
    }

    func dismiss() {
        UIView.animate(withDuration: 0.08, animations: {
            self.alpha = 0
        }, completion: { complate in
            self.isHidden = true
        })
    }

    func setEmoji(_ emoji: Emoji) {
        currentEmoji = emoji.emoji
        emojiArray = emoji.emojis
    }
}

// MARK: - Private functions

extension EmojiPopView {
    private func createEmojiButton(_ emoji: String) -> UIButton {
        let button = UIButton(type: .custom)
        button.titleLabel?.font = EmojiFontSource.next() // TaigiKeyboard: local patch
        button.setTitle(emoji, for: .normal)
        button.frame = CGRect(x: CGFloat(emojiButtons.count) * EmojiSize.width, y: 0, width: EmojiSize.width, height: EmojiSize.height)
        button.addTarget(self, action: #selector(selectEmojiType(_:)), for: .touchUpInside)
        button.isUserInteractionEnabled = true
        return button
    }

    @objc private func selectEmojiType(_ sender: UIButton) {
        if let selectedEmoji = sender.titleLabel?.text {
            currentEmoji = selectedEmoji
            delegate?.emojiPopViewShouldDismiss(emojiPopView: self)
        }
    }

    private func setupUI() {
        isHidden = true

        layer.sublayers?.forEach { $0.removeFromSuperlayer() }

        // adjust location of emoji bar if it is off the screen
        emojisWidth = TopPartSize.width + EmojiSize.width * CGFloat(emojiArray.count - 1)
        emojisX = 0.0 // the x adjustment within the popView to account for the shift in location
        let screenWidth = UIScreen.main.bounds.width
        if emojisWidth + locationX > screenWidth {
            emojisX = -CGFloat(emojisWidth + locationX - screenWidth + 8) // 8 for padding to border
        }
        // readjust in case someone is long-pressing right at the edge of the screen
        let halfWidth = TopPartSize.width / 2.0 - BottomPartSize.width / 2.0
        if emojisX + emojisWidth < halfWidth + BottomPartSize.width {
            emojisX += (halfWidth + BottomPartSize.width) - (emojisX + emojisWidth)
        }

        // path
        let path = maskPath()

        // border
        let borderLayer = CAShapeLayer()
        borderLayer.path = path
        borderLayer.strokeColor = (colors?.popupBorder ?? UIColor(white: 0.8, alpha: 1)).cgColor
        borderLayer.fillColor = (colors?.popupFill ?? UIColor.white).cgColor
        borderLayer.lineWidth = 1
        layer.addSublayer(borderLayer)

        // mask
        let maskLayer = CAShapeLayer()
        maskLayer.path = path

        // content layer
        let contentLayer = CALayer()
        contentLayer.frame = bounds
        contentLayer.backgroundColor = (colors?.popupFill ?? UIColor.white).cgColor
        contentLayer.mask = maskLayer
        layer.addSublayer(contentLayer)

        emojisView.removeFromSuperview()
        emojisView = UIView(frame: CGRect(x: emojisX + 8, y: bodyY + 10, width: CGFloat(emojiArray.count) * EmojiSize.width, height: EmojiSize.height))

        // add buttons
        emojiButtons = []
        for emoji in emojiArray {
            let button = createEmojiButton(emoji)
            emojiButtons.append(button)
            emojisView.addSubview(button)
        }

        addSubview(emojisView)
    }

    func maskPath() -> CGMutablePath {
        let path = CGMutablePath()

        path.addRoundedRect(
            in: CGRect(
                x: emojisX,
                y: bodyY,
                width: emojisWidth,
                height: TopPartSize.height,
            ),
            cornerWidth: 10,
            cornerHeight: 10,
        )

        path.addRoundedRect(
            in: CGRect(
                x: TopPartSize.width / 2.0 - BottomPartSize.width / 2.0,
                y: isOpeningBelow ? 0 : TopPartSize.height - 10,
                width: BottomPartSize.width,
                height: BottomPartSize.height + 10,
            ),
            cornerWidth: 5,
            cornerHeight: 5,
        )

        return path
    }
}
