import Foundation

enum Formatters {
    static func percent(_ value: Double) -> String {
        "\(Int(value.rounded()))%"
    }

    static func compactTokens(_ n: Int) -> String {
        if n >= 100_000_000 {
            return String(format: "%.2f 亿", Double(n) / 100_000_000)
        }
        if n >= 10_000 {
            return String(format: "%.1f 万", Double(n) / 10_000)
        }
        if n >= 1_000 {
            return String(format: "%.1f 千", Double(n) / 1_000)
        }
        return "\(n)"
    }

    static func credits(_ value: Double) -> String {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.maximumFractionDigits = value >= 1 ? 0 : 2
        return f.string(from: NSNumber(value: value)) ?? "\(value)"
    }

    /// Money amount with a currency suffix, e.g. 「8.42 元」.
    static func amount(_ value: Double, currency: String) -> String {
        let f = NumberFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.numberStyle = .decimal
        f.minimumFractionDigits = 2
        f.maximumFractionDigits = 2
        let text = f.string(from: NSNumber(value: value)) ?? String(format: "%.2f", value)
        return "\(text) \(currency)"
    }

    static func clock(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "HH:mm"
        return f.string(from: date)
    }

    static func shortDate(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        let cal = Calendar.current
        if cal.component(.year, from: date) == cal.component(.year, from: Date()) {
            f.dateFormat = "M 月 d 日"
        } else {
            f.dateFormat = "yyyy 年 M 月 d 日"
        }
        return f.string(from: date)
    }

    /// Chinese countdown such as 「明天 08:15 重置」「3 天后重置」.
    static func resetCountdown(_ date: Date?) -> String {
        guard let date else { return "重置时间未知" }
        let now = Date()
        let seconds = date.timeIntervalSince(now)
        if seconds <= 0 { return "即将重置" }
        if seconds < 60 { return "1 分钟内重置" }
        if seconds < 3600 { return "\(Int(seconds / 60)) 分钟后重置" }

        let cal = Calendar.current
        if cal.isDate(date, inSameDayAs: now) {
            return "今天 \(clock(date)) 重置"
        }
        if let tomorrow = cal.date(byAdding: .day, value: 1, to: now),
           cal.isDate(date, inSameDayAs: tomorrow) {
            return "明天 \(clock(date)) 重置"
        }
        if seconds < 7 * 86_400 {
            return "\(Int((seconds / 86_400).rounded(.up))) 天后重置"
        }
        return "\(shortDate(date))重置"
    }

    static func lastCall(_ date: Date?) -> String {
        guard let date else { return "暂无调用" }
        let cal = Calendar.current
        let now = Date()
        if cal.isDate(date, inSameDayAs: now) {
            return "最近调用 今天 \(clock(date))"
        }
        if let yesterday = cal.date(byAdding: .day, value: -1, to: now),
           cal.isDate(date, inSameDayAs: yesterday) {
            return "最近调用 昨天 \(clock(date))"
        }
        return "最近调用 \(shortDate(date)) \(clock(date))"
    }
}
