import SwiftUI

/// Panel render order: lowest remaining first (least quota left on top).
/// Ties — including placeholders, whose remaining is treated as 0 — fall back to
/// the fixed `ProviderID.displayed` index so equal rows never swap between refreshes.
func panelSortedSnapshots(_ snapshots: [Snapshot]) -> [Snapshot] {
    snapshots.sorted { lhs, rhs in
        let left = lhs.remaining ?? 0
        let right = rhs.remaining ?? 0
        if left != right { return left < right }
        let leftIndex = ProviderID.displayed.firstIndex(of: lhs.id) ?? Int.max
        let rightIndex = ProviderID.displayed.firstIndex(of: rhs.id) ?? Int.max
        return leftIndex < rightIndex
    }
}

/// ZCode-style remaining-quota panel: muted section headers, monospaced digits,
/// thin capsule bars. Bar length and number both encode *remaining* quota; colors
/// follow QuotaStatus (>=60 green, 25..<60 yellow, <25 red). Amount-style quotas
/// (MiniMax 积分, DeepSeek 余额) show the number only, without a bar.
struct PanelView: View {
    @ObservedObject var store: QuotaStore

    var body: some View {
        VStack(spacing: 0) {
            header

            VStack(alignment: .leading, spacing: 0) {
                ForEach(panelSortedSnapshots(store.snapshots)) { snapshot in
                    ProviderSection(snapshot: snapshot)
                }
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 14)

            footer
        }
        .frame(width: 320)
        .padding(.top, 14)
        .background(panelBackground)
        .task {
            await store.refreshIfNeeded()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didBecomeKeyNotification)) { note in
            guard let window = note.object as? NSWindow, window.title == PanelWindow.title else { return }
            Task { await store.refreshIfNeeded() }
        }
    }

    @ViewBuilder
    private var panelBackground: some View {
        if #available(macOS 26.0, *) {
            Color.clear
                .glassEffect(.regular, in: .rect(cornerRadius: 26, style: .continuous))
        } else {
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(.regularMaterial)
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text("订阅余量")
                    .font(.system(size: 15, weight: .semibold, design: .rounded))
                Text(store.headlineText)
                    .font(.system(size: 11, weight: .regular, design: .rounded))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button {
                Task { await store.refresh() }
            } label: {
                RefreshButtonIcon(isRefreshing: store.isRefreshing)
            }
            .buttonStyle(.plain)
            .disabled(store.isRefreshing)
            .help("立即刷新")
        }
        .padding(.horizontal, 18)
        .padding(.bottom, 12)
    }

    private var footer: some View {
        HStack(spacing: 10) {
            legend(QuotaPalette.green, "充足")
            legend(QuotaPalette.yellow, "一般")
            legend(QuotaPalette.red, "告急")
            Spacer()
            Button("退出") { NSApplication.shared.terminate(nil) }
                .buttonStyle(.plain)
                .font(.system(size: 11, weight: .medium, design: .rounded))
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 11)
        .overlay(alignment: .top) {
            Rectangle()
                .fill(.primary.opacity(0.08))
                .frame(height: 1)
        }
    }

    private func legend(_ color: Color, _ label: String) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 5, height: 5)
            Text(label)
                .font(.system(size: 10, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
        }
    }
}

private struct RefreshButtonIcon: View {
    let isRefreshing: Bool

    var body: some View {
        if #available(macOS 26.0, *) {
            glyph
                .glassEffect(.regular.interactive(), in: .circle)
        } else {
            glyph
        }
    }

    private var glyph: some View {
        Image(systemName: "arrow.clockwise")
            .font(.system(size: 12, weight: .semibold))
            .frame(width: 26, height: 26)
            .contentShape(.circle)
            .opacity(isRefreshing ? 0.5 : 1)
            .rotationEffect(.degrees(isRefreshing ? 360 : 0))
            .animation(isRefreshing ? .linear(duration: 1).repeatForever(autoreverses: false) : .default, value: isRefreshing)
    }
}

/// One provider section: a small header row (name, optional 旧数据 marker,
/// earliest reset countdown) followed by one row per quota window, then optional
/// detail lines and a red error line. Failed fetches keep the section visible
/// (decision: errors stay observable); placeholder snapshots without any data
/// render nothing at all — no placeholder text.
private struct ProviderSection: View {
    let snapshot: Snapshot

    private var isDisplayed: Bool {
        snapshot.error != nil || snapshot.remaining != nil
            || !snapshot.windows.isEmpty || snapshot.amountText != nil
    }

    var body: some View {
        if isDisplayed {
            VStack(alignment: .leading, spacing: 0) {
                headerRow

                if snapshot.windows.isEmpty {
                    if let amount = snapshot.amountText {
                        amountRow(label: "余额", text: amount)
                    } else if let remaining = snapshot.remaining {
                        barRow(
                            QuotaWindow(
                                id: "overall",
                                label: "余量",
                                remaining: remaining,
                                resetsAt: nil,
                                displayText: nil
                            )
                        )
                    }
                } else {
                    ForEach(snapshot.windows) { window in
                        windowRow(window)
                    }
                }

                if !snapshot.detailLines.isEmpty {
                    detailLinesView
                }

                if let error = snapshot.error {
                    errorRow(error)
                }
            }
        }
    }

    private var headerRow: some View {
        HStack(spacing: 6) {
            Text(snapshot.id.displayName)
                .font(.system(size: 10.5, weight: .semibold, design: .rounded))
                .foregroundStyle(.secondary)
                .lineLimit(1)
            if snapshot.isStale {
                Text("旧数据")
                    .font(.system(size: 9.5, weight: .regular, design: .rounded))
                    .foregroundStyle(.orange)
                    .lineLimit(1)
            }
            Spacer(minLength: 4)
            if let reset = nextReset {
                Text(Formatters.resetCountdown(reset))
                    .font(.system(size: 9.5, weight: .regular, design: .rounded))
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
            }
        }
        .frame(height: 20)
    }

    private var nextReset: Date? {
        snapshot.windows.compactMap(\.resetsAt).min()
    }

    @ViewBuilder
    private func windowRow(_ window: QuotaWindow) -> some View {
        if let text = window.displayText {
            amountRow(label: window.label, text: text)
        } else {
            barRow(window)
        }
    }

    /// Percentage row: label · thin capsule bar · remaining%.
    private func barRow(_ window: QuotaWindow) -> some View {
        let remaining = window.remaining
        return HStack(spacing: 6) {
            Text(window.label)
                .font(.system(size: 9.5, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(width: 48, alignment: .leading)

            GeometryReader { proxy in
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(.primary.opacity(0.12))
                    Capsule()
                        .fill(QuotaStatus(remaining: remaining).color)
                        .frame(width: max(3, proxy.size.width * fraction(remaining)))
                        .animation(.easeOut(duration: 0.3), value: fraction(remaining))
                }
            }
            .frame(height: 5)

            Text(percentText(remaining))
                .font(.system(size: 10, weight: .regular, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(width: 34, alignment: .trailing)
        }
        .frame(height: 16)
    }

    /// Amount row: label + the number, no bar, no percentage.
    private func amountRow(label: String, text: String) -> some View {
        HStack(spacing: 6) {
            Text(label)
                .font(.system(size: 9.5, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(width: 48, alignment: .leading)

            Text(text)
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(.primary)
                .lineLimit(1)

            Spacer(minLength: 0)
        }
        .frame(height: 16)
    }

    private var detailLinesView: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(snapshot.detailLines.enumerated()), id: \.offset) { _, line in
                Text(line)
                    .font(.system(size: 9.5, weight: .regular, design: .rounded))
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
            }
        }
        .padding(.top, 2)
    }

    private func errorRow(_ error: String) -> some View {
        Text(error)
            .font(.system(size: 10, weight: .regular, design: .rounded))
            .foregroundStyle(Color.red.opacity(0.85))
            .lineLimit(2)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, 2)
    }

    private func fraction(_ remaining: Double) -> Double {
        min(max(remaining / 100, 0), 1)
    }

    /// Matches the floating panel and Feishu card: whole numbers at >=10,
    /// one decimal below.
    private func percentText(_ value: Double) -> String {
        if value >= 10 {
            return "\(Int(value.rounded()))%"
        }
        return String(format: "%.1f%%", value)
    }
}
