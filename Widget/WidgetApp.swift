import AppKit
import SwiftUI
import Combine

// Hosting view for badge strip with precise leftmost-ring hover + drag + right-click menu support.
final class BadgeContainerView: NSView {
    weak var controller: WidgetWindowController?
    private var trackingAreaRef: NSTrackingArea?
    private var dragOffset: NSPoint?

    override var isFlipped: Bool { true }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let old = trackingAreaRef { removeTrackingArea(old) }
        let ta = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .mouseMoved, .activeAlways, .inVisibleRect],
            owner: self, userInfo: nil
        )
        addTrackingArea(ta)
        trackingAreaRef = ta
    }

    override func mouseMoved(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let subs = controller?.store.subscriptions ?? []
        if BadgeStripCanvas.ringHitTest(local, subs: subs) {
            controller?.showTipIfNeeded()
        }
    }

    override func mouseEntered(with event: NSEvent) {
        let local = convert(event.locationInWindow, from: nil)
        let subs = controller?.store.subscriptions ?? []
        if BadgeStripCanvas.ringHitTest(local, subs: subs) {
            controller?.showTipIfNeeded()
        }
    }

    override func mouseExited(with event: NSEvent) {
        controller?.scheduleHideTipCheck()
    }

    override func mouseDown(with event: NSEvent) {
        // Drag the badge strip without stealing click from hover
        guard let win = window else { return }
        dragOffset = event.locationInWindow
        _ = win
        dragOffset = NSEvent.mouseLocation
    }

    override func mouseDragged(with event: NSEvent) {
        guard let win = window, let origin = dragOffset else { return }
        let cur = NSEvent.mouseLocation
        let dx = cur.x - origin.x, dy = cur.y - origin.y
        var f = win.frame
        f.origin.x += dx; f.origin.y += dy
        win.setFrameOrigin(f.origin)
        UserDefaults.standard.set([f.origin.x, f.origin.y], forKey: "widgetOrigin")
        dragOffset = cur
        controller?.repositionTipIfVisible()
    }

    override func mouseUp(with event: NSEvent) {
        dragOffset = nil
    }

    override func rightMouseDown(with event: NSEvent) {
        controller?.showContextMenu(for: self, event: event)
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard let ctx = NSGraphicsContext.current?.cgContext, let controller else { return }
        BadgeStripCanvas.draw(ctx, size: bounds.size, subs: controller.store.subscriptions)
    }
}

final class TipTrackingView: NSView {
    weak var controller: WidgetWindowController?
    private var trackingAreaRef: NSTrackingArea?

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let old = trackingAreaRef { removeTrackingArea(old) }
        let ta = NSTrackingArea(
            rect: bounds,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self, userInfo: nil
        )
        addTrackingArea(ta)
        trackingAreaRef = ta
    }

    override func mouseEntered(with event: NSEvent) {
        controller?.cancelHideTip()
    }

    override func mouseExited(with event: NSEvent) {
        controller?.scheduleHideTipCheck()
    }

    override func rightMouseDown(with event: NSEvent) {
        controller?.showContextMenu(for: self, event: event)
    }
}

@MainActor
final class WidgetWindowController {
    let store = WidgetStore()
    let badgeWindow: NSWindow
    let badgeView: BadgeContainerView
    var tipWindow: NSWindow?
    var tipHostingView: NSHostingView<TipCardView>?
    private var hideTimer: Timer?
    private var cancellables = Set<AnyCancellable>()
    private var isTopmost = true

    init() {
        let initialW: CGFloat = BadgeSpec.stripWidth(4)
        let initialH: CGFloat = BadgeSpec.barH

        let bw = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: initialW, height: initialH),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        bw.isOpaque = false
        bw.backgroundColor = NSColor.clear
        bw.hasShadow = false
        bw.isReleasedWhenClosed = false
        bw.level = .floating
        bw.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        let bv = BadgeContainerView(frame: NSRect(x: 0, y: 0, width: initialW, height: initialH))
        bw.contentView = bv

        self.badgeWindow = bw
        self.badgeView = bv

        bv.controller = self

        // Position: saved origin if present, else bottom-left of main screen visible frame
        if let arr = UserDefaults.standard.array(forKey: "widgetOrigin") as? [CGFloat], arr.count == 2 {
            bw.setFrameOrigin(NSPoint(x: arr[0], y: arr[1]))
        } else {
            moveBadgeToBottomLeft()
        }

        // Redraw whenever subscriptions / lastRefresh change
        store.$subscriptions
            .receive(on: RunLoop.main)
            .sink { [weak self] subs in
                guard let self else { return }
                let w = BadgeSpec.stripWidth(max(1, badgeSubscriptions(subs).count))
                var f = self.badgeWindow.frame
                // Keep left anchor and top-ish anchor stable so rings don't jump vertically
                f.size.width = w
                f.size.height = BadgeSpec.barH
                self.badgeWindow.setFrame(f, display: true)
                self.badgeView.frame = NSRect(x: 0, y: 0, width: w, height: BadgeSpec.barH)
                self.badgeView.needsDisplay = true
                if self.tipWindow != nil {
                    self.repositionTipIfVisible()
                }
            }
            .store(in: &cancellables)

        store.$tipModel
            .receive(on: RunLoop.main)
            .sink { [weak self] model in
                guard let self, let host = self.tipHostingView else { return }
                host.rootView = TipCardView(model: model)
                host.layoutSubtreeIfNeeded()
                let fitting = host.fittingSize
                self.tipWindow?.setContentSize(fitting)
                self.repositionTipIfVisible()
            }
            .store(in: &cancellables)

        store.start()
    }

    func moveBadgeToBottomLeft() {
        guard let screen = NSScreen.main ?? NSScreen.screens.first else { return }
        // Park in the very bottom-left corner, in the empty strip left of the Dock:
        // app windows don't use that corner, so the rings stop covering work.
        let f = screen.frame
        let padX: CGFloat = 6, padY: CGFloat = 4
        badgeWindow.setFrameOrigin(NSPoint(x: f.minX + padX, y: f.minY + padY))
    }

    func run() {
        badgeWindow.orderFront(nil)
    }

    func showTipIfNeeded() {
        cancelHideTip()
        store.rebuildTip()
        if tipWindow == nil {
            createTipWindow()
        }
        guard let tw = tipWindow, let host = tipHostingView else { return }
        host.rootView = TipCardView(model: store.tipModel)
        host.layoutSubtreeIfNeeded()
        let fitting = host.fittingSize
        tw.setContentSize(fitting)
        repositionTipIfVisible()
        if !tw.isVisible { tw.orderFront(nil) }
        badgeWindow.orderFront(nil)
    }

    private func createTipWindow() {
        let initialModel = store.tipModel
        let host = NSHostingView(rootView: TipCardView(model: initialModel))
        host.layoutSubtreeIfNeeded()
        let sz = host.fittingSize

        let tw = NSWindow(
            contentRect: NSRect(origin: .zero, size: sz),
            styleMask: [.borderless],
            backing: .buffered,
            defer: false
        )
        tw.isOpaque = false
        tw.backgroundColor = NSColor.clear
        tw.hasShadow = true
        tw.isReleasedWhenClosed = false
        tw.level = .floating
        // Dark-mode appearance makes the Liquid Glass material render as dark frosted glass,
        // matching the light ink palette ported from the Windows tip card.
        tw.appearance = NSAppearance(named: .darkAqua)
        tw.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]

        let wrapper = TipTrackingView(frame: NSRect(origin: .zero, size: sz))
        wrapper.controller = self
        host.frame = NSRect(origin: .zero, size: sz)
        wrapper.addSubview(host)
        tw.contentView = wrapper
        tipHostingView = host
        tipWindow = tw
    }

    func repositionTipIfVisible() {
        guard let tw = tipWindow, tw.isVisible else { return }
        let bf = badgeWindow.frame
        guard let screen = NSScreen.screens.first(where: { $0.frame.intersects(bf) }) ?? NSScreen.main else { return }
        let vf = screen.visibleFrame
        let size = tw.frame.size
        // Above the badge, left-aligned with badge; clamp inside visibleFrame
        var x = bf.minX - 4
        x = min(max(vf.minX + 8, x), vf.maxX - size.width - 8)
        var y = bf.maxY + 6
        if y + size.height > vf.maxY - 6 {
            // Not enough space above: place below badge
            y = max(vf.minY + 6, bf.minY - size.height - 6)
        }
        tw.setFrameOrigin(NSPoint(x: x, y: y))
    }

    func scheduleHideTipCheck() {
        cancelHideTip()
        let t = Timer(timeInterval: 0.25, repeats: false) { [weak self] _ in
            Task { @MainActor [weak self] in self?.hideTipIfMouseOutside() }
        }
        RunLoop.main.add(t, forMode: .common)
        hideTimer = t
    }

    func cancelHideTip() {
        hideTimer?.invalidate()
        hideTimer = nil
    }

    func hideTipIfMouseOutside() {
        let mouse = NSEvent.mouseLocation
        if badgeWindow.frame.contains(mouse) { return }
        if let tw = tipWindow, tw.isVisible, tw.frame.contains(mouse) { return }
        tipWindow?.orderOut(nil)
    }

    func showContextMenu(for view: NSView, event: NSEvent) {
        let menu = NSMenu()
        menu.addItem(NSMenuItem(title: "立即刷新", action: #selector(menuRefresh), keyEquivalent: ""))
        menu.addItem(NSMenuItem(title: "回到左下角", action: #selector(menuResetPosition), keyEquivalent: ""))
        let topItem = NSMenuItem(title: "窗口置顶", action: #selector(menuToggleTopmost), keyEquivalent: "")
        topItem.state = isTopmost ? .on : .off
        menu.addItem(topItem)
        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: "退出挂件", action: #selector(menuQuit), keyEquivalent: "q"))
        for item in menu.items { item.target = self }
        NSMenu.popUpContextMenu(menu, with: event, for: view)
    }

    @objc func menuRefresh() { Task { await store.refresh(force: true) } }
    @objc func menuResetPosition() {
        UserDefaults.standard.removeObject(forKey: "widgetOrigin")
        moveBadgeToBottomLeft()
    }
    @objc func menuToggleTopmost() {
        isTopmost.toggle()
        let level: NSWindow.Level = isTopmost ? .floating : .normal
        badgeWindow.level = level
        tipWindow?.level = level
    }
    @objc func menuQuit() { NSApp.terminate(nil) }
}

@MainActor
enum WidgetPreview {
    static func render(directory: String) async throws {
        let fm = FileManager.default
        try? fm.createDirectory(atPath: directory, withIntermediateDirectories: true)
        let dirURL = URL(fileURLWithPath: directory)

        // 1. Badge preview with realistic simulated sample data (like Windows --dump-body)
        let now = Date()
        let sampleSubs: [WidgetSubscription] = orderWidgetSubscriptions([
            WidgetSubscription(
                id: "kimi", title: "Kimi", icon: "kimi", tag: "Coding", ok: true, windows: [
                    WidgetWindow(key: "fiveHour", label: "5h", used: 31, resetsAt: now.addingTimeInterval(59 * 60)),
                    WidgetWindow(key: "monthly", label: "月", used: 60.6, resetsAt: now.addingTimeInterval(4 * 86400))
                ], amountText: nil, balanceNote: nil, notes: []
            ),
            WidgetSubscription(
                id: "minimax", title: "MiniMax", icon: "minimax", tag: "", ok: true, windows: [
                    WidgetWindow(key: "fiveHour", label: "5h", used: 12, resetsAt: now.addingTimeInterval(4 * 3600)),
                    WidgetWindow(key: "weekly", label: "周", used: 21.7, resetsAt: now.addingTimeInterval(6 * 86400))
                ], amountText: nil, balanceNote: nil, notes: ["积分 15,982"]
            ),
            WidgetSubscription(
                id: "opencode", title: "OpenCode", icon: "opencode", tag: "Go", ok: true, windows: [
                    WidgetWindow(key: "fiveHour", label: "5h", used: 3, resetsAt: now.addingTimeInterval(3 * 3600)),
                    WidgetWindow(key: "weekly", label: "周", used: 5.2, resetsAt: now.addingTimeInterval(2 * 86400)),
                    WidgetWindow(key: "monthly", label: "月", used: 8.4, resetsAt: now.addingTimeInterval(12 * 86400))
                ], amountText: nil, balanceNote: nil, notes: []
            ),
            WidgetSubscription(
                id: "opendesign", title: "OpenDesign", icon: "opendesign", tag: "Go", ok: true, windows: [
                    WidgetWindow(key: "fiveHour", label: "5h", used: 88, resetsAt: now.addingTimeInterval(2 * 3600 + 600)),
                    WidgetWindow(key: "weekly", label: "周", used: 72, resetsAt: now.addingTimeInterval(5 * 86400))
                ], amountText: "$1.00", balanceNote: nil, notes: []
            )
        ])
        try BadgeStripCanvas.renderPNG(subs: sampleSubs, to: dirURL.appendingPathComponent("badge-preview.png"))

        // 2. Tip preview with simulated subscriptions + REAL local token data from MCode/Kimi Code
        let realTokens = await Task.detached(priority: .userInitiated) { TokenCollector.collect() }.value
        let realSeries = await Task.detached(priority: .userInitiated) { TokenCollector.collectDailySeries(days: 7) }.value
        let model = TipModelBuilder.build(subscriptions: sampleSubs, tokens: realTokens, lastRefresh: Date(), series: realSeries)
        let view = TipCardView(model: model)
        let host = NSHostingView(rootView: view)
        host.frame = NSRect(origin: .zero, size: CGSize(width: 480, height: 600))
        host.layoutSubtreeIfNeeded()
        let fit = host.fittingSize
        host.frame = NSRect(origin: .zero, size: fit)
        host.layoutSubtreeIfNeeded()
        guard let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) else {
            throw NSError(domain: "preview", code: 2)
        }
        host.cacheDisplay(in: host.bounds, to: rep)
        let png = rep.representation(using: .png, properties: [:])!
        try png.write(to: dirURL.appendingPathComponent("tip-preview.png"))

        // 3. Real live subscriptions fetch for data check
        let store = await MainActor.run { WidgetStore() }
        await store.refresh(force: true)
        let liveTip = await MainActor.run { store.tipModel }
        let liveSubs = await MainActor.run { store.subscriptions }
        print("LIVE SUBS:")
        for s in liveSubs {
            let wDesc = s.windows.map { "\($0.key)=\(String(format: "%.1f", $0.used))%used" }.joined(separator: ", ")
            print("  \(s.title) [ok=\(s.ok)] \(wDesc) amt=\(s.amountText ?? "-") err=\(s.error ?? "-")")
        }
        print("LIVE TOKENS: total=\(liveTip.tokenStats?.total ?? 0) groups=\(liveTip.tokenStats?.groups.count ?? 0)")
        try BadgeStripCanvas.renderPNG(subs: liveSubs, to: dirURL.appendingPathComponent("badge-live.png"))
        let liveHost = NSHostingView(rootView: TipCardView(model: liveTip))
        liveHost.layoutSubtreeIfNeeded()
        let liveFit = liveHost.fittingSize
        liveHost.frame = NSRect(origin: .zero, size: liveFit)
        liveHost.layoutSubtreeIfNeeded()
        if let lrep = liveHost.bitmapImageRepForCachingDisplay(in: liveHost.bounds) {
            liveHost.cacheDisplay(in: liveHost.bounds, to: lrep)
            if let lpng = lrep.representation(using: .png, properties: [:]) {
                try lpng.write(to: dirURL.appendingPathComponent("tip-live.png"))
            }
        }
    }
}
