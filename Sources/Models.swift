import Foundation
import SwiftUI

enum ProviderID: String, CaseIterable, Identifiable, Sendable {
    case opencode
    case kimi
    case minimax
    case deepseek

    var id: String { rawValue }

    var displayName: String {
        switch self {
        case .opencode: return "OpenCode Go"
        case .kimi: return "Kimi"
        case .minimax: return "MiniMax"
        case .deepseek: return "DeepSeek"
        }
    }

    var symbolName: String {
        switch self {
        case .opencode: return "terminal"
        case .kimi: return "moon.stars"
        case .minimax: return "square.stack.3d.up"
        case .deepseek: return "wave.3.right"
        }
    }

    /// Providers surfaced in the panel and counted in the menu bar summary.
    /// DeepSeek stays as a balance-only provider (an amount, never a bar).
    static let displayed: [ProviderID] = [.opencode, .kimi, .minimax, .deepseek]
}

struct QuotaWindow: Identifiable, Sendable, Equatable {
    var id: String
    var label: String
    /// Remaining percentage, 0...100.
    var remaining: Double
    var resetsAt: Date?
    /// Set when the quota is an amount rather than a percentage (MiniMax credits,
    /// DeepSeek balance). Such rows show this text and never draw a bar.
    var displayText: String?
}

struct Snapshot: Identifiable, Sendable, Equatable {
    var id: ProviderID
    /// Lowest remaining percentage across quota windows for remote providers.
    var remaining: Double?
    var windows: [QuotaWindow]
    var subtitle: String
    var detailLines: [String]
    var error: String?
    /// True when the last refresh failed but last known values are retained.
    var isStale: Bool
    var updatedAt: Date?
    /// Standalone amount for balance-style providers (DeepSeek 余额): shown as a
    /// number, never as a percentage or a bar.
    var amountText: String?

    /// Fields rendered in the panel. Ignores `updatedAt` so an unchanged refresh
    /// does not invalidate SwiftUI views.
    var displayValue: DisplayValue {
        DisplayValue(
            remaining: remaining,
            windows: windows,
            subtitle: subtitle,
            detailLines: detailLines,
            error: error,
            isStale: isStale,
            amountText: amountText
        )
    }

    struct DisplayValue: Equatable {
        let remaining: Double?
        let windows: [QuotaWindow]
        let subtitle: String
        let detailLines: [String]
        let error: String?
        let isStale: Bool
        let amountText: String?
    }

    static func placeholder(_ id: ProviderID) -> Snapshot {
        Snapshot(
            id: id,
            remaining: nil,
            windows: [],
            subtitle: "正在读取…",
            detailLines: [],
            error: nil,
            isStale: false,
            updatedAt: nil,
            amountText: nil
        )
    }
}

struct QuotaStatus {
    enum Level {
        case sufficient
        case moderate
        case critical
    }

    let level: Level

    init(remaining: Double) {
        if remaining >= 60 {
            level = .sufficient
        } else if remaining >= 25 {
            level = .moderate
        } else {
            level = .critical
        }
    }

    /// 额度充足=绿、中等=黄、告急=红。菜单栏、面板、悬浮窗、飞书卡片共用这一套色值。
    var color: Color {
        switch level {
        case .sufficient: return QuotaPalette.green
        case .moderate: return QuotaPalette.yellow
        case .critical: return QuotaPalette.red
        }
    }
}

/// 额度状态色板，App 内与飞书卡片保持一致。
enum QuotaPalette {
    static let green = Color(hex: 0x04B54B)
    static let yellow = Color(hex: 0xF5A623)
    static let red = Color(hex: 0xF73646)

    /// Hex strings for the Feishu card, kept next to the App-side colors.
    static let greenHex = "#04B54B"
    static let yellowHex = "#F5A623"
    static let redHex = "#F73646"

    /// Level thresholds shared by every surface: >=60 充足, 25...60 中等, <25 告急.
    static func hex(for remaining: Double) -> String {
        if remaining >= 60 { return greenHex }
        if remaining >= 25 { return yellowHex }
        return redHex
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255,
            opacity: 1
        )
    }
}

struct MenuBarSummary {
    var percentText: String
    var fraction: Double
    var color: Color
    var hasData: Bool
    /// True while the first fetch (or a manual refresh with no data yet) is in flight.
    var isLoading: Bool
    /// True when refreshing finished but no provider yielded a value; keeps a failure state
    /// instead of falling back to the "—" placeholder.
    var isFailed: Bool

    static let empty = MenuBarSummary(
        percentText: "—",
        fraction: 0,
        color: .secondary,
        hasData: false,
        isLoading: false,
        isFailed: false
    )

    static let loading = MenuBarSummary(
        percentText: "…",
        fraction: 0,
        color: .secondary,
        hasData: false,
        isLoading: true,
        isFailed: false
    )

    static let failed = MenuBarSummary(
        percentText: "!",
        fraction: 0,
        color: .orange,
        hasData: false,
        isLoading: false,
        isFailed: true
    )
}
