import SwiftUI
import AppKit

// MARK: - Tip model (mirrors windows/src/model.rs TipBlock / TipRow / TipModel)

struct TipRow: Identifiable {
    let id = UUID()
    let label: String
    let value: String
    let note: String
    let used: Double?
    let fill: Double?
    let isGroup: Bool
}

struct TipBlock: Identifiable {
    let id = UUID()
    var title: String
    var icon: String
    var kind: String   // "normal" / "balance" / "token"
    var tag: String
    var subtitle: String
    var headline: String
    var headlineUsed: Double?
    var rows: [TipRow]
    var lines: [String]
    var series: [Int64] = []   // daily token totals for the current month (sparkline)
}

struct TipModel {
    var blocks: [TipBlock]
    var footer: String
    var lastError: String?

    var gridBlocks: [TipBlock] { blocks.filter { $0.kind != "token" && $0.kind != "balance" } }
    var balanceBlocks: [TipBlock] { blocks.filter { $0.kind == "balance" } }
    var tokenGroups: [TokenGroup] {
        guard let t = tokenStats else { return [] }
        return t.groups.filter { $0.subtotal > 0 }
    }
    var tokenStats: TokenStats?
    var bigNumber: (String, String) {
        guard let s = tokenStats, s.total > 0 else { return ("—", "tokens") }
        let text = WidgetFormatters.fmtToken(s.total)
        for suffix in ["亿", "万"] {
            if let r = text.range(of: suffix) {
                return (String(text[..<r.lowerBound]), "\(suffix) tokens")
            }
        }
        return (text, "tokens")
    }
    var tokenSubline: String {
        let heads = tokenGroups.map { "\($0.source) \(WidgetFormatters.fmtToken($0.subtotal))" }
        return heads.isEmpty ? "" : "今日 Token · " + heads.joined(separator: " · ")
    }
}

enum WidgetFormatters {
    static func winPct(_ p: Double?) -> String {
        guard let p else { return "—" }
        let r = (p * 10).rounded() / 10
        if abs(r - r.rounded()) < 1e-6 { return "\(Int(r.rounded()))%" }
        return String(format: "%.1f%%", r)
    }

    static func tokenPct(_ part: Int64, _ total: Int64) -> String {
        guard total > 0 else { return "0%" }
        return String(format: "%.0f%%", Double(part) / Double(total) * 100)
    }

    static func fmtToken(_ n: Int64) -> String {
        let f = Double(n)
        if f >= 1e8 { return String(format: "%.2f亿", f / 1e8) }
        if f >= 1e4 {
            let v = f / 1e4
            return v >= 1000 ? String(format: "%.0f万", v) : String(format: "%.1f万", v)
        }
        return "\(n)"
    }

    static func resetHint(_ date: Date?) -> String {
        guard let date else { return "" }
        let diff = Int(date.timeIntervalSinceNow * 1000)
        if diff <= 0 { return "已重置" }
        let mins = diff / 60_000
        let days = mins / 1440, hours = (mins % 1440) / 60, m = mins % 60
        if days > 0 { return hours > 0 ? "\(days)天\(hours)时" : "\(days)天" }
        if hours > 0 { return m > 0 ? "\(hours)时\(m)分" : "\(hours)时" }
        return "\(m)分"
    }

    static func shortReset(_ date: Date?) -> String {
        let h = resetHint(date)
        if h.isEmpty { return "" }
        if h == "已重置" { return "" }
        if let idx = h.range(of: "天") { return "\(h[..<idx.lowerBound])天" }
        if let idx = h.range(of: "时") { return "\(h[..<idx.lowerBound])h" }
        if let idx = h.range(of: "分") { return "\(h[..<idx.lowerBound])m" }
        return h
    }

    static func compactReset(_ date: Date?) -> String {
        resetHint(date).replacingOccurrences(of: "天", with: "d")
            .replacingOccurrences(of: "时", with: "h")
            .replacingOccurrences(of: "分", with: "m")
    }
}

enum TipPalette {
    static let ink = Color(red: 247/255, green: 249/255, blue: 255/255)
    static let ink2 = Color(red: 188/255, green: 196/255, blue: 224/255)
    static let muted = Color(red: 156/255, green: 165/255, blue: 196/255)
    static let faint = Color(red: 132/255, green: 141/255, blue: 172/255)
    static let hot = Color(red: 255/255, green: 110/255, blue: 104/255)
    static let warn = Color(red: 255/255, green: 188/255, blue: 86/255)

    static func statusInk(_ pct: Double?) -> Color {
        if let p = pct {
            if p >= 85 { return hot }
            if p >= 70 { return warn }
        }
        return ink
    }

    static func accent(for icon: String) -> Color {
        let c: (Double, Double, Double)
        switch icon {
        case "kimi": c = (255, 174, 87)
        case "minimax": c = (192, 132, 252)
        case "opencode": c = (94, 200, 255)
        case "opendesign": c = (95, 227, 176)
        case "deepseek": c = (124, 155, 255)
        default: c = (176, 186, 214)
        }
        return Color(red: c.0/255, green: c.1/255, blue: c.2/255)
    }

    static func accentForLabel(_ label: String) -> Color {
        accent(for: label == "Kimi" ? "kimi" : label == "MiniMax" ? "minimax" : label == "OpenCode" ? "opencode" : label == "OpenDesign" ? "opendesign" : label == "DeepSeek" ? "deepseek" : "other")
    }

    static func groupAccent(_ index: Int) -> Color {
        let c: (Double, Double, Double)
        switch index {
        case 0: c = (255, 174, 87)
        case 1: c = (146, 162, 255)
        case 2: c = (95, 227, 176)
        case 3: c = (94, 200, 255)
        default: c = (176, 186, 214)
        }
        return Color(red: c.0/255, green: c.1/255, blue: c.2/255)
    }

    static func badgeStatusColor(_ used: Double) -> NSColor {
        let c: (CGFloat, CGFloat, CGFloat)
        if used >= 85 { c = (232/255, 76/255, 60/255) }
        else if used >= 70 { c = (220/255, 148/255, 26/255) }
        else { c = (30/255, 172/255, 120/255) }
        return NSColor(srgbRed: c.0, green: c.1, blue: c.2, alpha: 238.0/255.0)
    }
}

enum TipModelBuilder {
    static func build(subscriptions: [WidgetSubscription], tokens: TokenStats?, lastRefresh: Date?, monthly: [String: [Int64]] = [:]) -> TipModel {
        var blocks: [TipBlock] = []
        for sub in subscriptions {
            var lines: [String] = []
            if let err = sub.error, sub.windows.isEmpty && sub.amountText == nil {
                lines.append("获取失败：\(String(err.prefix(120)))")
                blocks.append(TipBlock(title: sub.title, icon: sub.icon, kind: "normal", tag: sub.tag, subtitle: "", headline: "", headlineUsed: nil, rows: [], lines: lines))
                continue
            }

            var rows: [TipRow] = []
            var headline = ""
            var headlineUsed: Double? = nil
            for w in sub.windows {
                let used = min(max(w.used, 0), 100)
                let note = WidgetFormatters.compactReset(w.resetsAt)
                if used > (headlineUsed ?? -1) {
                    headlineUsed = used
                    headline = WidgetFormatters.winPct(used)
                }
                rows.append(TipRow(label: w.label, value: WidgetFormatters.winPct(used), note: note, used: used, fill: used, isGroup: false))
            }

            var subtitle = ""
            if sub.id == "minimax" {
                // Credits shown as text, never a bar (v14 rule)
                if let note = sub.notes.first(where: { $0.hasPrefix("积分 ") }) {
                    subtitle = note
                    lines.append(contentsOf: sub.notes.dropFirst().map { String($0.prefix(140)) })
                } else {
                    lines.append(contentsOf: sub.notes.map { String($0.prefix(140)) })
                }
            } else {
                if let amt = sub.amountText {
                    // Normalize CNY strings like "8.42 元" -> "¥8.42"
                    var val = amt
                    if amt.hasSuffix(" 元") {
                        let numPart = String(amt.dropLast(2))
                        val = "¥\(numPart)"
                    }
                    if sub.isBalanceOnly && rows.isEmpty {
                        subtitle = val
                    } else {
                        rows.append(TipRow(label: "余额", value: val, note: "", used: nil, fill: nil, isGroup: false))
                    }
                }
                lines.append(contentsOf: sub.notes.filter { !$0.hasPrefix("积分 ") }.map { String($0.prefix(140)) })
            }
            if sub.isStale {
                lines.insert("显示上次成功数据（本次刷新失败）", at: 0)
            }

            let kind = (sub.isBalanceOnly || (rows.isEmpty && lines.isEmpty && !subtitle.isEmpty && !sub.icon.isEmpty)) ? "balance" : "normal"
            let seriesLabel: String? = {
                switch sub.icon {
                case "kimi": return "Kimi"
                case "minimax": return "MiniMax"
                case "opencode": return "OpenCode"
                case "opendesign": return "OpenDesign"
                case "deepseek": return "DeepSeek"
                default: return nil
                }
            }()
            var block = TipBlock(
                title: sub.title, icon: sub.icon, kind: kind, tag: sub.tag, subtitle: subtitle,
                headline: headline, headlineUsed: headlineUsed, rows: rows, lines: lines
            )
            if kind != "balance", let lb = seriesLabel {
                block.series = monthly[lb] ?? []
            }
            blocks.append(block)
        }

        if let t = tokens, t.total > 0 {
            var rows: [TipRow] = []
            for g in t.groups where g.subtotal > 0 {
                rows.append(TipRow(label: g.source, value: WidgetFormatters.fmtToken(g.subtotal), note: WidgetFormatters.tokenPct(g.subtotal, t.total), used: nil, fill: nil, isGroup: true))
                for it in g.items where it.count > 0 {
                    rows.append(TipRow(label: it.label, value: WidgetFormatters.fmtToken(it.count), note: WidgetFormatters.tokenPct(it.count, t.total), used: nil, fill: nil, isGroup: false))
                }
            }
            blocks.append(TipBlock(title: "今日 Token", icon: "", kind: "token", tag: "", subtitle: "", headline: WidgetFormatters.fmtToken(t.total), headlineUsed: nil, rows: rows, lines: []))
        }

        var footer = ""
        if let d = lastRefresh {
            let f = DateFormatter(); f.dateFormat = "HH:mm"
            footer = "更新于 \(f.string(from: d))"
        }
        var tokenStats: TokenStats? = nil
        if let t = tokens, t.total > 0 { tokenStats = t }
        return TipModel(blocks: blocks, footer: footer, lastError: nil, tokenStats: tokenStats)
    }
}
