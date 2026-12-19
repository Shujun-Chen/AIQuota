import SwiftUI
import AppKit

enum PanelWindow {
    /// Used to identify the MenuBarExtra popover window for refresh-on-open.
    static let title = "AIQuotaPanel"
}

@main
struct AIQuotaApp: App {
    @StateObject private var store = QuotaStore()

    var body: some Scene {
        MenuBarExtra {
            PanelView(store: store)
                .onAppear {
                    PanelWindowLocator.tag(store: store)
                }
        } label: {
            MenuBarLabel(store: store)
        }
        .menuBarExtraStyle(.window)
    }
}

// Launch-time refresh is triggered from MenuBarLabel's `.task {}` — the label renders
// at startup, so the menu bar fills without waiting for the panel to be opened.

/// Tags the MenuBarExtra popover window so the panel can refresh whenever it opens.
@MainActor
enum PanelWindowLocator {
    private static weak var tagged: NSWindow?

    static func tag(store: QuotaStore) {
        DispatchQueue.main.async {
            for window in NSApp.windows where window.isVisible {
                if window.title.isEmpty || window.title == PanelWindow.title {
                    window.title = PanelWindow.title
                }
            }
            Task { await store.refreshIfNeeded() }
        }
    }
}
