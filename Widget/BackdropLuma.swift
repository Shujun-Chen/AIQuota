import AppKit
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers

// Adaptive ink: sample the average luminance of the wallpaper behind the badge
// strip (bottom-left corner region) and pick light/dark ink accordingly.
// Mirrors the Windows core's backdrop-luma design (windows/src/backdrop.rs).
enum BackdropLuma {
    static let threshold = 0.55          // luma >= threshold → light wallpaper → dark ink
    private static var cache: (key: String, luma: Double, at: Date)?
    private static let ttl: TimeInterval = 60

    static func sample(screen: NSScreen?) -> Double {
        let scr = screen ?? NSScreen.main
        let key = scr?.localizedName ?? "main"
        if let c = cache, c.key == key, Date().timeIntervalSince(c.at) < ttl { return c.luma }
        let value: Double
        if let url = scr.flatMap({ NSWorkspace.shared.desktopImageURL(for: $0) }) {
            value = averageLuma(wallpaperURL: url, screenFrame: scr?.frame ?? .zero)
                ?? (cache?.key == key ? cache!.luma : 0.45)
        } else {
            value = cache?.key == key ? cache!.luma : 0.45   // dynamic/unknown wallpaper → keep last, else dark-ish
        }
        cache = (key, value, Date())
        return value
    }

    // Fill-cover the wallpaper into a tiny bitmap of the screen aspect, then
    // average the bottom-left strip the rings actually sit on.
    private static func averageLuma(wallpaperURL: URL, screenFrame: CGRect) -> Double? {
        guard let src = CGImageSourceCreateWithURL(wallpaperURL as CFURL, nil),
              let img = CGImageSourceCreateThumbnailAtIndex(src, 0,
                  [kCGImageSourceThumbnailMaxPixelSize: 480, kCGImageSourceCreateThumbnailFromImageAlways: true] as CFDictionary)
        else { return nil }
        let sw = max(screenFrame.width, 1), sh = max(screenFrame.height, 1)
        let bmpW = 300, bmpH = max(1, Int(300 * sh / sw))
        guard let ctx = CGContext(data: nil, width: bmpW, height: bmpH, bitsPerComponent: 8, bytesPerRow: bmpW * 4,
                                  space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        let iw = CGFloat(img.width), ih = CGFloat(img.height)
        let scale = max(CGFloat(bmpW) / iw, CGFloat(bmpH) / ih)
        let dw = iw * scale, dh = ih * scale
        ctx.draw(img, in: CGRect(x: (CGFloat(bmpW) - dw) / 2, y: (CGFloat(bmpH) - dh) / 2, width: dw, height: dh))
        guard let data = ctx.data else { return nil }
        let px = data.bindMemory(to: UInt8.self, capacity: bmpW * bmpH * 4)
        // Bottom-left block ≈ the badge strip region (rings sit at 6,4..~200,42 pts).
        let bx = 0, by = bmpH - Int(Double(bmpH) * 50.0 / Double(sh))   // bottom 50pt band
        let bw = min(bmpW, max(4, Int(Double(bmpW) * 210.0 / Double(sw)))), bh = max(2, Int(Double(bmpH) * 50.0 / Double(sh)))
        var r = 0.0, g = 0.0, b = 0.0, n = 0.0
        for y in by..<min(by + bh, bmpH) {
            for x in bx..<min(bx + bw, bmpW) {
                let o = (y * bmpW + x) * 4
                r += Double(px[o]); g += Double(px[o + 1]); b += Double(px[o + 2]); n += 1
            }
        }
        guard n > 0 else { return nil }
        // Relative luminance approximation on sRGB values (good enough for a threshold).
        return (0.2126 * r + 0.7152 * g + 0.0722 * b) / (n * 255.0)
    }
}

// Ink sets for the ring text/icons, chosen by backdrop luma.
struct InkPalette {
    typealias RGBA = (CGFloat, CGFloat, CGFloat, CGFloat)
    let top: RGBA, mid: RGBA, icon: RGBA

    var topCG: CGColor { NSColor(srgbRed: top.0, green: top.1, blue: top.2, alpha: top.3).cgColor }
    var midCG: CGColor { NSColor(srgbRed: mid.0, green: mid.1, blue: mid.2, alpha: mid.3).cgColor }
    var iconNS: NSColor { NSColor(srgbRed: icon.0, green: icon.1, blue: icon.2, alpha: icon.3) }

    // Dark ink for light wallpapers (Windows render.rs ink set)
    static let onLight = InkPalette(
        top: (86/255, 90/255, 102/255, 234/255),
        mid: (24/255, 26/255, 32/255, 252/255),
        icon: (70/255, 75/255, 88/255, 238/255))
    // Light gray ink for dark wallpapers (deep-red corner etc.)
    static let onDark = InkPalette(
        top: (176/255, 184/255, 198/255, 232/255),
        mid: (206/255, 212/255, 224/255, 250/255),
        icon: (198/255, 205/255, 217/255, 236/255))

    static func forLuma(_ luma: Double) -> InkPalette { luma >= BackdropLuma.threshold ? .onLight : .onDark }
}
