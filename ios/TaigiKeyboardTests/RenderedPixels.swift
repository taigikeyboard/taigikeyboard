// Test support: render a SwiftUI view and read its RGBA pixels (row 0 = top).

import SwiftUI
import XCTest

struct RenderedPixels {
    let width: Int
    let height: Int
    private let rgba: [UInt8]

    @MainActor
    init(_ view: some View, scale: CGFloat) throws {
        let renderer = ImageRenderer(content: view)
        renderer.scale = scale
        try self.init(XCTUnwrap(renderer.cgImage))
    }

    /// Renders through a window, for a view that contains UIKit views: `ImageRenderer` draws a
    /// placeholder in their place.
    @MainActor
    init(hosting view: some View, size: CGSize) throws {
        // Centered in a much larger window: the device safe area shifts a view in a window about its height.
        let margin: CGFloat = 200
        let bounds = CGRect(x: 0, y: 0, width: size.width + 2 * margin, height: size.height + 2 * margin)
        let host = UIHostingController(rootView: view.frame(maxWidth: .infinity, maxHeight: .infinity).ignoresSafeArea())
        let window = UIWindow(frame: bounds)
        window.rootViewController = host
        window.isHidden = false
        defer { window.isHidden = true }
        host.view.layoutIfNeeded()
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.preferredRange = .standard
        var isCaptured = false
        let image = UIGraphicsImageRenderer(size: size, format: format).image { _ in
            isCaptured = host.view.drawHierarchy(in: bounds.offsetBy(dx: -margin, dy: -margin), afterScreenUpdates: true)
        }
        XCTAssertTrue(isCaptured, "drawHierarchy captured no image")
        try self.init(XCTUnwrap(image.cgImage))
    }

    private init(_ image: CGImage) throws {
        width = image.width
        height = image.height
        var rgba = [UInt8](repeating: 0, count: width * height * 4)
        let context = try XCTUnwrap(CGContext(
            data: &rgba, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue,
        ))
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        self.rgba = rgba
    }

    /// (red, green, blue) at column `x`, row `y`.
    func rgb(x: Int, y: Int) -> (UInt8, UInt8, UInt8) {
        let i = (y * width + x) * 4
        return (rgba[i], rgba[i + 1], rgba[i + 2])
    }
}
