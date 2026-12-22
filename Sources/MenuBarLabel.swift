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
                .frame(width: 12.5, height: 12.5)
        }
        .padding(.horizontal, 2)
        .accessibilityLabel(accessibilityText(for: summary))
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

/// Small circular gauge used in the menu bar label. Plain vector shapes without
/// `.drawingGroup()`, so SwiftUI never allocates an offscreen Metal surface for it.
struct GaugeRing: View {
    var fraction: Double
    var color: Color
    var isLoading: Bool = false

    var body: some View {
        ZStack {
            Circle()
                .stroke(Color.secondary.opacity(isLoading ? 0.45 : 0.3), lineWidth: 1.7)
            if !isLoading, fraction > 0.001 {
                Circle()
                    .trim(from: 0, to: min(fraction, 1))
                    .stroke(color, style: StrokeStyle(lineWidth: 1.7, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
        }
        .accessibilityHidden(true)
    }
}
