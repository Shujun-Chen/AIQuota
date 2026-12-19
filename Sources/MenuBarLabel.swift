import SwiftUI

struct MenuBarLabel: View {
    @ObservedObject var store: QuotaStore

    var body: some View {
        let summary = store.menuBarSummary
        HStack(spacing: 4) {
            Text(summary.percentText)
                .font(.system(size: 12, weight: .semibold, design: .rounded))
                .monospacedDigit()
            GaugeRing(fraction: summary.fraction, color: summary.color, isLoading: summary.isLoading)
                .frame(width: 13, height: 13)
        }
        .padding(.horizontal, 2)
        .accessibilityLabel(accessibilityText(for: summary))
        // First-frame refresh trigger: the menu bar label renders at launch, so this
        // fills the menu bar without waiting for the panel to be opened.
        .task {
            await store.refreshIfNeeded()
        }
    }

    private func accessibilityText(for summary: MenuBarSummary) -> String {
        if summary.isLoading { return "AI 余量正在读取" }
        if summary.isFailed { return "AI 余量读取失败" }
        return "AI 余量最低 \(summary.percentText)"
    }
}

/// Small circular gauge used in the menu bar label.
struct GaugeRing: View {
    var fraction: Double
    var color: Color
    var isLoading: Bool = false

    var body: some View {
        Canvas { context, size in
            let lineWidth = max(1.5, size.width / 7)
            let rect = CGRect(origin: .zero, size: size).insetBy(dx: lineWidth, dy: lineWidth)
            let track = Path(ellipseIn: rect)

            // Base ring: dimmed foreground, adapts to menu bar light/dark. While loading
            // this hollow ring is the only mark, signalling progress instead of "—".
            let trackOpacity = isLoading ? 0.55 : 0.35
            context.stroke(track, with: .color(.secondary.opacity(trackOpacity)), lineWidth: lineWidth)

            guard !isLoading else { return }

            let value = Path(ellipseIn: rect)
                .trimmedPath(from: 0, to: max(0.02, min(fraction, 1)))
            context.stroke(value, with: .color(color), lineWidth: lineWidth)
        }
        .drawingGroup()
    }
}
