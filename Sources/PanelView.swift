import SwiftUI
import AppKit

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

/// Observes the hosting NSWindow directly instead of renaming every untitled
/// NSApp window like the old PanelWindowLocator did.
private struct WindowAnchor: NSViewRepresentable {
    @Binding var window: NSWindow?

    func makeNSView(context: Context) -> NSView { NSView() }

    func updateNSView(_ nsView: NSView, context: Context) {
        DispatchQueue.main.async {
            if window !== nsView.window { window = nsView.window }
        }
    }
}

struct PanelView: View {
    @ObservedObject var store: QuotaStore
    @State private var hostWindow: NSWindow?

    var body: some View {
        VStack(spacing: 0) {
            header

            VStack(spacing: 8) {
                ForEach(panelSortedSnapshots(store.snapshots)) { snapshot in
                    ProviderCard(
                        snapshot: snapshot,
                        showSkeleton: !store.didFinishFirstRefresh
                    )
                }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 12)

            footer
        }
        .frame(width: 344)
        .padding(.top, 14)
        .background(panelBackground)
        .background(WindowAnchor(window: $hostWindow))
        .task {
            await store.refreshIfNeeded()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didBecomeKeyNotification)) { note in
            guard let noted = note.object as? NSWindow else { return }
            if hostWindow === noted || hostWindow == nil {
                Task { await store.refreshIfNeeded() }
            }
        }
    }

    @ViewBuilder
    private var panelBackground: some View {
        if #available(macOS 26.0, *) {
            Color.clear
                .glassEffect(.regular, in: .rect(cornerRadius: 22, style: .continuous))
        } else {
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(.regularMaterial)
        }
    }

    private var header: some View {
        HStack(alignment: .center) {
            VStack(alignment: .leading, spacing: 3) {
                Text("订阅余量")
                    .font(.system(size: 16, weight: .semibold, design: .rounded))
                    .foregroundStyle(.primary)
                Text(store.headlineText)
                    .font(.system(size: 11, weight: .regular, design: .rounded))
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button {
                Task { await store.refresh() }
            } label: {
                ZStack {
                    Circle()
                        .fill(Color.primary.opacity(0.06))
                    if store.isRefreshing {
                        ProgressView()
                            .controlSize(.mini)
                            .scaleEffect(0.85)
                    } else {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(.primary)
                    }
                }
                .frame(width: 28, height: 28)
                .contentShape(.circle)
            }
            .buttonStyle(.plain)
            .disabled(store.isRefreshing)
            .help("立即刷新")
        }
        .padding(.horizontal, 18)
        .padding(.bottom, 12)
    }

    private var footer: some View {
        HStack {
            Text("每 15 分钟自动刷新")
                .font(.system(size: 10.5, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
            Spacer()
            Button("退出") { NSApplication.shared.terminate(nil) }
                .buttonStyle(.plain)
                .font(.system(size: 11, weight: .medium, design: .rounded))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .contentShape(.rect)
                .help("退出 AIQuota")
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 11)
        .overlay(alignment: .top) {
            Rectangle()
                .fill(.primary.opacity(0.08))
                .frame(height: 1)
        }
    }
}

/// One provider card: header (icon badge, name, stale badge, next reset), quota
/// window rows (progress bar or amount), optional detail lines and error banner.
private struct ProviderCard: View {
    let snapshot: Snapshot
    let showSkeleton: Bool

    private var isDisplayed: Bool {
        snapshot.error != nil || snapshot.remaining != nil
            || !snapshot.windows.isEmpty || snapshot.amountText != nil
    }

    var body: some View {
        if isDisplayed {
            cardBody
        } else if showSkeleton {
            skeletonBody
        }
    }

    private var cardBody: some View {
        VStack(alignment: .leading, spacing: 8) {
            headerRow

            VStack(alignment: .leading, spacing: 7) {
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
            }

            if !snapshot.detailLines.isEmpty {
                detailLinesView
            }

            if let error = snapshot.error {
                errorRow(error)
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 10)
        .background(cardBackground)
    }

    private var skeletonBody: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 8) {
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(Color.primary.opacity(0.08))
                    .frame(width: 22, height: 22)
                RoundedRectangle(cornerRadius: 3, style: .continuous)
                    .fill(Color.primary.opacity(0.1))
                    .frame(width: 72, height: 11)
                Spacer()
            }
            ForEach(0..<2, id: \.self) { _ in
                HStack(spacing: 8) {
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(Color.primary.opacity(0.07))
                        .frame(width: 36, height: 9)
                    Capsule()
                        .fill(Color.primary.opacity(0.07))
                        .frame(height: 6)
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(Color.primary.opacity(0.07))
                        .frame(width: 32, height: 9)
                }
                .frame(height: 16)
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 10)
        .background(cardBackground)
        .accessibilityLabel("正在加载 \(snapshot.id.displayName)")
    }

    private var cardBackground: some View {
        RoundedRectangle(cornerRadius: 12, style: .continuous)
            .fill(Color.primary.opacity(0.045))
            .overlay {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(Color.primary.opacity(0.06), lineWidth: 0.5)
            }
    }

    private var headerRow: some View {
        HStack(spacing: 7) {
            Image(systemName: snapshot.id.symbolName)
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 22, height: 22)
                .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

            Text(snapshot.id.displayName)
                .font(.system(size: 12.5, weight: .semibold, design: .rounded))
                .foregroundStyle(.primary)
                .lineLimit(1)

            if snapshot.isStale {
                Text("旧数据")
                    .font(.system(size: 9, weight: .medium, design: .rounded))
                    .foregroundStyle(.orange)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 1.5)
                    .background(Color.orange.opacity(0.12), in: Capsule())
                    .lineLimit(1)
            }

            Spacer(minLength: 4)

            if let reset = nextReset {
                HStack(spacing: 3) {
                    Image(systemName: "clock")
                        .font(.system(size: 8.5, weight: .medium))
                        .foregroundStyle(.tertiary)
                    Text(Formatters.resetCountdown(reset))
                        .font(.system(size: 10, weight: .regular, design: .rounded))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                .help("最近窗口重置时间：\(Formatters.resetCountdown(reset))")
            }
        }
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

    private func barRow(_ window: QuotaWindow) -> some View {
        let remaining = window.remaining
        let status = QuotaStatus(remaining: remaining)
        let fraction = min(max(remaining / 100, 0), 1)
        return HStack(spacing: 8) {
            Text(window.label)
                .font(.system(size: 11, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(width: 44, alignment: .leading)

            GeometryReader { proxy in
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(Color.primary.opacity(0.09))
                    if fraction > 0 {
                        Capsule()
                            .fill(status.color)
                            .frame(width: max(4, proxy.size.width * fraction))
                            .animation(.easeOut(duration: 0.3), value: fraction)
                    }
                }
            }
            .frame(height: 6)

            Text(Formatters.percent(remaining))
                .font(.system(size: 11.5, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .foregroundStyle(remaining < 25 ? status.color : Color.primary)
                .lineLimit(1)
                .frame(width: 40, alignment: .trailing)
        }
        .frame(minHeight: 17)
        .help("\(snapshot.id.displayName) · \(window.label)：剩余 \(Formatters.percent(remaining))")
    }

    private func amountRow(label: String, text: String) -> some View {
        HStack(spacing: 8) {
            Text(label)
                .font(.system(size: 11, weight: .regular, design: .rounded))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(width: 44, alignment: .leading)

            Text(text)
                .font(.system(size: 12.5, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .foregroundStyle(.primary)
                .lineLimit(1)

            Spacer(minLength: 0)
        }
        .frame(minHeight: 17)
    }

    private var detailLinesView: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(Array(snapshot.detailLines.enumerated()), id: \.offset) { _, line in
                Text(line)
                    .font(.system(size: 10.5, weight: .regular, design: .rounded))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(line)
            }
        }
        .padding(.top, 1)
    }

    private func errorRow(_ error: String) -> some View {
        HStack(alignment: .top, spacing: 5) {
            Image(systemName: "exclamationmark.circle.fill")
                .font(.system(size: 9.5, weight: .semibold))
                .padding(.top, 1)
            Text(error)
                .font(.system(size: 10, weight: .regular, design: .rounded))
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .foregroundStyle(Color.red.opacity(0.9))
        .padding(.horizontal, 7)
        .padding(.vertical, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.red.opacity(0.08), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
        .padding(.top, 1)
    }
}
