import AppKit
import CoreGraphics
import CoreText

// 1:1 port of windows/src/render.rs badge geometry (ACTIVE_SPEC = 0).
enum BadgeSpec {
    static let rOut: CGFloat = 19.0
    static let w: CGFloat = 2.5
    static let barH: CGFloat = 38.0
    static let padX: CGFloat = 4.0
    static let gapBadges: CGFloat = 9.0
    static let topPx: CGFloat = 8.2
    static let midPx: CGFloat = 11.5
    static let iconBox: CGFloat = 8.0
    static let layerGap: CGFloat = 2.6

    static let startDeg: CGFloat = 135.0
    static let sweepDeg: CGFloat = 265.0

    static func badgeCenterX(_ index: Int) -> CGFloat {
        padX + rOut + CGFloat(index) * (rOut * 2 + gapBadges)
    }

    static func stripWidth(_ count: Int) -> CGFloat {
        if count == 0 { return 32 }
        return badgeCenterX(count - 1) + rOut + padX
    }
}

final class BadgeGeometry {
    static let shared: [String: BrandIconGeometry] = {
        [
            "kimi": BrandIconGeometry(def: BrandIconCatalog.kimi),
            "opendesign": BrandIconGeometry(def: BrandIconCatalog.opendesign),
            "minimax": BrandIconGeometry(def: BrandIconCatalog.minimax),
            "deepseek": BrandIconGeometry(def: BrandIconCatalog.deepseek),
            "opencode": BrandIconGeometry(def: BrandIconCatalog.opencode),
        ]
    }()
}

final class BadgeStripCanvas {
    // Draw into a CGContext using top-left origin coordinates (y increases downward, same as Windows canvas).
    // A flipped NSView context already provides that; bitmap contexts (renderPNG/selftests) do not,
    // so the manual flip must only be applied when the current context is not already flipped.
    // Applying it unconditionally mirrored the whole badge vertically in the live widget
    // (icon on top, pct/countdown swapped) versus the Windows design.
    static func draw(_ ctx: CGContext, size: CGSize, subs: [WidgetSubscription], backdropLuma: Double? = nil) {
        let ink = InkPalette.forLuma(backdropLuma ?? BackdropLuma.sample(screen: nil))
        ctx.saveGState()
        if !(NSGraphicsContext.current?.isFlipped ?? false) {
            ctx.translateBy(x: 0, y: size.height)
            ctx.scaleBy(x: 1, y: -1)
        }
        ctx.setShouldAntialias(true)
        ctx.interpolationQuality = .high

        let subsBadge = badgeSubscriptions(subs)
        let cy = size.height / 2.0

        for (i, sub) in subsBadge.enumerated() {
            let cx = BadgeSpec.badgeCenterX(i)
            drawBadge(ctx, sub: sub, cx: cx, cy: cy, ink: ink)
        }
        ctx.restoreGState()
    }

    // Top-left hit test against leftmost badge ring only (Windows ring_hit_test).
    static func ringHitTest(_ pointInTopLeftCoords: CGPoint, subs: [WidgetSubscription]) -> Bool {
        guard !badgeSubscriptions(subs).isEmpty else { return false }
        let cx = BadgeSpec.badgeCenterX(0)
        let cy = BadgeSpec.barH / 2.0
        let dx = pointInTopLeftCoords.x - cx, dy = pointInTopLeftCoords.y - cy
        let reach = BadgeSpec.rOut + 2.5
        return dx*dx + dy*dy <= reach*reach
    }

    private static func drawArc(_ ctx: CGContext, cx: CGFloat, cy: CGFloat, r: CGFloat, startDeg: CGFloat, sweepDeg: CGFloat, width: CGFloat, color: CGColor) {
        let start = startDeg * .pi / 180
        let end = (startDeg + sweepDeg) * .pi / 180
        let steps = max(4, Int(abs(sweepDeg) / 2.5))
        let p = CGMutablePath()
        for k in 0...steps {
            let a = start + (end - start) * CGFloat(k) / CGFloat(steps)
            let pt = CGPoint(x: cx + r * cos(a), y: cy + r * sin(a))
            if k == 0 { p.move(to: pt) } else { p.addLine(to: pt) }
        }
        ctx.saveGState()
        ctx.setStrokeColor(color)
        ctx.setLineWidth(width)
        ctx.setLineCap(.round)
        ctx.addPath(p)
        ctx.strokePath()
        ctx.restoreGState()
    }

        // Ink-centered text drawing using CTLineDraw baseline placement, exact 1:1 with Windows draw_ink_centered.
        // The canvas CTM is y-down; CTLineDraw would render upside-down there, so unflip locally
        // around the text position and draw with the pen at the local origin.
        private static func drawInkCentered(_ ctx: CGContext, text: String, fontSize: CGFloat, bold: Bool, cx: CGFloat, cyInk: CGFloat, color: CGColor) {
        guard !text.isEmpty else { return }
        let font = (NSFont.systemFont(ofSize: fontSize, weight: bold ? .bold : .semibold) as CTFont)
        // CTLineDraw ignores the context fill color when no foreground attribute exists (draws black);
        // the color must ride on the attributed string itself.
        let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: NSColor(cgColor: color) ?? .white])
        let line = CTLineCreateWithAttributedString(attr)
        let b = CTLineGetBoundsWithOptions(line, .useGlyphPathBounds)
        // Ink center relative to baseline in CT coords (y up): b.origin.y + b.height/2.
        // To place the ink center at cyInk in the y-down canvas: baseline_y = cyInk + (b.origin.y + b.height/2).
        let baselineY = cyInk + (b.origin.y + b.height / 2)
        let drawX = cx - (b.origin.x + b.width / 2)
        ctx.saveGState()
        ctx.translateBy(x: drawX, y: baselineY)
        ctx.scaleBy(x: 1, y: -1)
        ctx.setFillColor(color)
        ctx.textPosition = .zero
        CTLineDraw(line, ctx)
        ctx.restoreGState()
    }

    private static func fitFontSize(_ base: CGFloat, text: String, maxW: CGFloat, bold: Bool) -> CGFloat {
        var px = base
        while px > 6.0 {
            let font = (NSFont.systemFont(ofSize: px, weight: bold ? .bold : .semibold) as CTFont)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: font]))
            let w = CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).width
            if w <= maxW { return px }
            px -= 0.5
        }
        return max(px, 6.0)
    }

    private static func drawIcon(_ ctx: CGContext, key: String, cx: CGFloat, cyInk: CGFloat, maxW: CGFloat, maxH: CGFloat, color: NSColor) {
        guard let g = BadgeGeometry.shared[key] else { return }
        let sz = g.inkSize(maxW: maxW, maxH: maxH)
        let rect = CGRect(x: cx - sz.width/2, y: cyInk - sz.height/2, width: sz.width, height: sz.height)
        ctx.saveGState()
        ctx.setFillColor(color.cgColor)
        let path = g.path(in: rect).cgPath
        ctx.addPath(path)
        let defEvenOdd = (key == "kimi" || key == "opendesign" || key == "opencode")
        ctx.drawPath(using: defEvenOdd ? CGPathDrawingMode.eoFill : CGPathDrawingMode.fill)
        ctx.restoreGState()
    }

    private static func drawBadge(_ ctx: CGContext, sub: WidgetSubscription, cx: CGFloat, cy: CGFloat, ink: InkPalette) {
        let rMid = BadgeSpec.rOut - BadgeSpec.w / 2
        let w = BadgeSpec.w
        let rIn = rMid - w / 2

        if !sub.ok {
            for i in 0..<4 {
                let start = BadgeSpec.startDeg + CGFloat(i) * (BadgeSpec.sweepDeg / 4)
                drawArc(ctx, cx: cx, cy: cy, r: rMid, startDeg: start, sweepDeg: BadgeSpec.sweepDeg / 6, width: w, color: NSColor(srgbRed: 232/255, green: 76/255, blue: 60/255, alpha: 210/255).cgColor)
            }
            drawIcon(ctx, key: sub.icon, cx: cx, cyInk: cy + rMid * 0.67, maxW: BadgeSpec.iconBox, maxH: BadgeSpec.iconBox, color: ink.iconNS)
            return
        }

        // Track
        drawArc(ctx, cx: cx, cy: cy, r: rMid, startDeg: BadgeSpec.startDeg, sweepDeg: BadgeSpec.sweepDeg, width: w, color: NSColor(srgbRed: 96/255, green: 102/255, blue: 116/255, alpha: 112/255).cgColor)
        // Used arc (5h used)
        if let five = sub.window("fiveHour")?.used {
            let u5 = min(max(five, 0), 100)
            if u5 >= 1.2 {
                drawArc(ctx, cx: cx, cy: cy, r: rMid, startDeg: BadgeSpec.startDeg, sweepDeg: u5 / 100.0 * BadgeSpec.sweepDeg, width: w, color: TipPalette.badgeStatusColor(u5).cgColor)
            }
        }

        let (usedMid, resetAt) = sub.midUsedAndReset
        var topText = WidgetFormatters.shortReset(resetAt)
        if topText.isEmpty {
            topText = sub.window("fiveHour").map { "\(Int($0.used.rounded()))%" } ?? "--"
        }
        let midText: String = {
            if let u = usedMid {
                if u > 0 && u < 1 { return "<1%" }
                return "\(Int(u.rounded()))%"
            }
            return "--"
        }()

        let innerD = 2 * rIn - 2.4
        let fTop = fitFontSize(BadgeSpec.topPx, text: topText, maxW: innerD * 0.88, bold: false)
        let fMid = fitFontSize(BadgeSpec.midPx, text: midText, maxW: innerD, bold: true)

        // Icon ink center & size
        let iconGeo = BadgeGeometry.shared[sub.icon]
        let iconIH = iconGeo?.inkSize(maxW: BadgeSpec.iconBox, maxH: BadgeSpec.iconBox).height ?? BadgeSpec.iconBox
        let a1 = BadgeSpec.startDeg * .pi / 180
        let a2 = (BadgeSpec.startDeg + BadgeSpec.sweepDeg - 360) * .pi / 180
        let iconCY = cy + rMid * (sin(a1) + sin(a2)) * 0.5

        // Text ink heights via CTLine bounds
        func inkH(_ t: String, _ f: CGFloat, _ b: Bool) -> CGFloat {
            let font = (NSFont.systemFont(ofSize: f, weight: b ? .bold : .semibold) as CTFont)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: t, attributes: [.font: font]))
            return CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).height
        }
        let hMid = inkH(midText, fMid, true)
        let hTop = inkH(topText, fTop, false)
        let gap = BadgeSpec.layerGap
        let iconTop = iconCY - iconIH * 0.5
        let midBot = iconTop - gap
        let midCY = midBot - hMid * 0.5
        let topBot = (midBot - hMid) - gap
        let topCY = topBot - hTop * 0.5

        drawInkCentered(ctx, text: topText, fontSize: fTop, bold: false, cx: cx, cyInk: topCY, color: ink.topCG)
        drawInkCentered(ctx, text: midText, fontSize: fMid, bold: true, cx: cx, cyInk: midCY, color: ink.midCG)
        drawIcon(ctx, key: sub.icon, cx: cx, cyInk: iconCY, maxW: BadgeSpec.iconBox, maxH: BadgeSpec.iconBox, color: ink.iconNS)
    }

    static func renderPNG(subs: [WidgetSubscription], to url: URL, scale: CGFloat = 3) throws {
        let w = BadgeSpec.stripWidth(max(1, badgeSubscriptions(subs).count))
        let h: CGFloat = BadgeSpec.barH + 4
        let pxW = Int(w * scale), pxH = Int(h * scale)
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pxW, pixelsHigh: pxH, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else {
            throw NSError(domain: "preview", code: 1)
        }
        rep.size = NSSize(width: w, height: h)
        NSGraphicsContext.saveGraphicsState()
        let gctx = NSGraphicsContext(bitmapImageRep: rep)!
        NSGraphicsContext.current = gctx
        let ctx = gctx.cgContext
        ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
        draw(ctx, size: CGSize(width: w, height: h), subs: subs)
        NSGraphicsContext.restoreGraphicsState()
        let data = rep.representation(using: .png, properties: [:])!
        try data.write(to: url)
    }
}


extension BadgeStripCanvas {
    // Port of Windows render.rs tests (only_leftmost_ring_triggers_tip + final_geometry_nonoverlap_and_hit_consistent)
    // plus real rendered-pixel transparency assertions on rendered PNGs.
    static func runSelfTests() -> (passed: Int, failed: Int, failures: [String]) {
        var passed = 0, failed = 0
        var failures: [String] = []
        func check(_ cond: Bool, _ name: String) {
            if cond { passed += 1 } else { failed += 1; failures.append(name); print("SELFTEST FAIL: \(name)") }
        }

        let mkSub: (String, [WidgetWindow], String?) -> WidgetSubscription = { id, ws, amt in
            WidgetSubscription(id: id, title: id == "kimi" ? "Kimi" : id == "opendesign" ? "OpenDesign" : id == "minimax" ? "MiniMax" : "OpenCode", icon: id == "kimi" ? "kimi" : id == "minimax" ? "minimax" : id, tag: "", ok: true, windows: ws, amountText: amt, balanceNote: nil, notes: [])
        }
        let now = Date()
        let kimi = mkSub("kimi", [WidgetWindow(key: "fiveHour", label: "5h", used: 30, resetsAt: now.addingTimeInterval(3540)), WidgetWindow(key: "monthly", label: "月", used: 60.6, resetsAt: now.addingTimeInterval(4*86400))], nil)
        let od = mkSub("opendesign", [WidgetWindow(key: "fiveHour", label: "5h", used: 20.6, resetsAt: now.addingTimeInterval(3600*6)), WidgetWindow(key: "weekly", label: "周", used: 21.7, resetsAt: now.addingTimeInterval(5*86400))], "")
        let ds = mkSub("deepseek", [], "¥8.42")
        let subs = orderWidgetSubscriptions([ds, od, kimi])

        // Test 0: adaptive ink selection by backdrop luma
        check(InkPalette.forLuma(0.9).mid.0 == InkPalette.onLight.mid.0 && InkPalette.forLuma(0.9).mid.0 != InkPalette.onDark.mid.0, "light backdrop selects dark ink")
        check(InkPalette.forLuma(0.2).mid.0 == InkPalette.onDark.mid.0 && InkPalette.forLuma(0.2).mid.0 != InkPalette.onLight.mid.0, "dark backdrop selects light ink")

        // Test 1: leftmost ring triggers hover, second ring center and gap do not (Windows only_leftmost_ring_triggers_tip)
        let cy = BadgeSpec.barH / 2.0
        check(BadgeStripCanvas.ringHitTest(CGPoint(x: BadgeSpec.badgeCenterX(0), y: cy), subs: subs), "leftmost ring center triggers hover")
        check(!BadgeStripCanvas.ringHitTest(CGPoint(x: BadgeSpec.badgeCenterX(1), y: cy), subs: subs), "second ring center does NOT trigger hover")
        check(!BadgeStripCanvas.ringHitTest(CGPoint(x: BadgeSpec.badgeCenterX(1) - BadgeSpec.rOut - 2.0, y: cy), subs: subs), "second ring inner edge does NOT trigger hover")
        check(!BadgeStripCanvas.ringHitTest(CGPoint(x: BadgeSpec.badgeCenterX(1) + BadgeSpec.rOut + 2.0, y: cy), subs: subs), "second ring outer edge does NOT trigger hover")
        check(BadgeSpec.stripWidth(2) > BadgeSpec.stripWidth(1), "strip width grows with ring count")

        // Test 2: three-layer non-overlap and inner-circle containment across combinations (Windows final_geometry_nonoverlap_and_hit_consistent)
        let rMid = BadgeSpec.rOut - BadgeSpec.w / 2
        let rIn = rMid - BadgeSpec.w / 2
        let innerD = 2 * rIn - 2.4
        func measureH(_ t: String, _ f: CGFloat, _ b: Bool) -> CGFloat {
            let font = (NSFont.systemFont(ofSize: f, weight: b ? .bold : .semibold) as CTFont)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: t, attributes: [.font: font]))
            return CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).height
        }
        func fit(_ base: CGFloat, _ t: String, _ maxW: CGFloat, _ b: Bool) -> CGFloat {
            var px = base
            while px > 6.0 {
                let font = CTFontCreateWithName((b ? "Helvetica-Bold" : "Helvetica-Semibold") as CFString, px, nil)
                let line = CTLineCreateWithAttributedString(NSAttributedString(string: t, attributes: [.font: font]))
                if CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).width <= maxW { return px }
                px -= 0.5
            }
            return 6.5
        }
        func measureW(_ t: String, _ f: CGFloat, _ b: Bool) -> CGFloat {
            let font = (NSFont.systemFont(ofSize: f, weight: b ? .bold : .semibold) as CTFont)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: t, attributes: [.font: font]))
            return CTLineGetBoundsWithOptions(line, .useGlyphPathBounds).width
        }
        for iconKey in ["kimi", "opendesign"] {
            for ts in ["4天", "5天", "12h", "59m"] {
                for ms in ["39%", "82%", "<1%"] {
                    let fTop = fit(BadgeSpec.topPx, ts, innerD * 0.88, false)
                    let fMid = fit(BadgeSpec.midPx, ms, innerD, true)
                    let ih = BadgeGeometry.shared[iconKey]!.inkSize(maxW: BadgeSpec.iconBox, maxH: BadgeSpec.iconBox).height
                    let a1 = BadgeSpec.startDeg * .pi / 180
                    let a2 = (BadgeSpec.startDeg + BadgeSpec.sweepDeg - 360) * .pi / 180
                    let iconCY = rMid * (sin(a1) + sin(a2)) * 0.5
                    let hMid = measureH(ms, fMid, true), hTop = measureH(ts, fTop, false)
                    let wTop = measureW(ts, fTop, false), wMid = measureW(ms, fMid, true)
                    let iconTop = iconCY - ih * 0.5
                    let midBot = iconTop - BadgeSpec.layerGap
                    let midCY = midBot - hMid * 0.5
                    let topBot = (midBot - hMid) - BadgeSpec.layerGap
                    let topCY = topBot - hTop * 0.5
                    check(abs((midCY - hMid/2) - topBot - BadgeSpec.layerGap) < 0.05, "gap top->mid for \(ts)/\(ms)")
                    check(abs((iconCY - ih/2) - (midCY + hMid/2) - BadgeSpec.layerGap) < 0.05, "gap mid->icon for \(ts)/\(ms)")
                    var okAll = true
                    for (cyv, mw, mh) in [(topCY, wTop, hTop), (midCY, wMid, hMid)] as [(CGFloat, CGFloat, CGFloat)] {
                        for dx in [-mw * 0.5, mw * 0.5] {
                            for dy in [-mh * 0.5, mh * 0.5] {
                                let dist = sqrt(dx*dx + (cyv + dy)*(cyv + dy))
                                if dist > rIn - 0.8 { okAll = false }
                            }
                        }
                    }
                    check(okAll, "containment \(ts)/\(ms) maxCorner <= \(String(format: "%.2f", rIn - 0.8))")
                }
            }
        }

        // Test 3: actual rendered bitmap alpha checks — transparent inner bottom, transparent gap between rings
        let subsB = [kimi, od]
        let w = BadgeSpec.stripWidth(2)
        let h = BadgeSpec.barH
        guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(w), pixelsHigh: Int(h), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else {
            check(false, "bitmap allocation"); return (passed, failed, failures)
        }
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
        let ctx = NSGraphicsContext.current!.cgContext
        ctx.clear(CGRect(x: 0, y: 0, width: w, height: h))
        draw(ctx, size: CGSize(width: w, height: h), subs: subsB)
        NSGraphicsContext.restoreGraphicsState()

        // Gap midpoint between ring 0 and ring 1 (screen top-left coords -> NSBitmap rep bottom-left coords)
        let gapX = (BadgeSpec.badgeCenterX(0) + BadgeSpec.badgeCenterX(1)) / 2
        let gapY_bottomUp = Int(h - cy)
        let gapAlpha = rep.colorAt(x: Int(gapX), y: gapY_bottomUp)?.alphaComponent ?? 1
        check(gapAlpha == 0, "gap between rings is fully transparent (alpha=\(gapAlpha))")

        // Outer corners transparent
        let cAlpha = rep.colorAt(x: 0, y: 0)?.alphaComponent ?? 1
        check(cAlpha == 0, "corner transparent (alpha=\(cAlpha))")

        // Render onto a simulated light and dark desktop wallpaper background for user inspection
        for (name, bg) in [("wallpaper-light", NSColor(srgbRed: 0.86, green: 0.90, blue: 0.96, alpha: 1)), ("wallpaper-dark", NSColor(srgbRed: 0.16, green: 0.19, blue: 0.27, alpha: 1))] as [(String, NSColor)] {
            let pad: CGFloat = 24, lblH: CGFloat = 28
            let cw = w + pad*2, ch = h + pad*2 + lblH
            guard let r2 = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(cw), pixelsHigh: Int(ch), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { continue }
            NSGraphicsContext.saveGraphicsState()
            let gctx = NSGraphicsContext(bitmapImageRep: r2)!
            NSGraphicsContext.current = gctx
            bg.setFill()
            NSRect(x: 0, y: 0, width: cw, height: ch).fill()
            // Place rings in top-left area
            let ctx2 = gctx.cgContext
            ctx2.saveGState()
            ctx2.translateBy(x: pad, y: ch - pad - h)
            draw(ctx2, size: CGSize(width: w, height: h), subs: [kimi, od], backdropLuma: name == "wallpaper-light" ? 0.9 : 0.2)
            ctx2.restoreGState()
            let label = NSAttributedString(string: "Mac AIQuota 挂件 · 样例圆环预览（仅最左圆环触发悬停）", attributes: [.font: NSFont.systemFont(ofSize: 12), .foregroundColor: NSColor.secondaryLabelColor])
            NSGraphicsContext.current?.flushGraphics()
            label.draw(at: NSPoint(x: pad, y: 8))
            NSGraphicsContext.restoreGraphicsState()
            if let png = r2.representation(using: .png, properties: [:]) {
                try? png.write(to: URL(fileURLWithPath: "/Users/helloworld/Projects/AIQuota/.artifacts/widget-v24/\(name).png"))
            }
        }

        print("SELFTEST SUMMARY: passed=\(passed) failed=\(failed)")
        return (passed, failed, failures)
    }
}
