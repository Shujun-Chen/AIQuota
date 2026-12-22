import Foundation

/// Serializes access to a shared Foundation formatter. DateFormatter,
/// NumberFormatter and ISO8601DateFormatter are expensive to instantiate and
/// mutate internal state during use, so they are cached behind an NSLock.
private final class FormatterCache<T>: @unchecked Sendable {
    private let lock = NSLock()
    private let instance: T

    init(_ instance: T) {
        self.instance = instance
    }

    func with<R>(_ body: (T) -> R) -> R {
        lock.lock()
        defer { lock.unlock() }
        return body(instance)
    }
}

enum Formatters {
    private static let zhLocale = Locale(identifier: "zh_CN")

    private static let moneyFormatter = FormatterCache(NumberFormatter().configured { f in
        f.locale = zhLocale
        f.numberStyle = .decimal
        f.minimumFractionDigits = 2
        f.maximumFractionDigits = 2
    })

    private static let creditsWholeFormatter = FormatterCache(NumberFormatter().configured { f in
        f.numberStyle = .decimal
        f.minimumFractionDigits = 0
        f.maximumFractionDigits = 0
    })

    private static let creditsFractionFormatter = FormatterCache(NumberFormatter().configured { f in
        f.numberStyle = .decimal
        f.minimumFractionDigits = 0
        f.maximumFractionDigits = 2
    })

    private static let clockFormatter = FormatterCache(makeDateFormatter("HH:mm"))

    private static let monthDayFormatter = FormatterCache(makeDateFormatter("M 月 d 日"))

    private static let fullDateFormatter = FormatterCache(makeDateFormatter("yyyy 年 M 月 d 日"))

    private static let isoPlain = FormatterCache(makeISOFormatter([.withInternetDateTime]))

    private static let isoFractional = FormatterCache(
        makeISOFormatter([.withInternetDateTime, .withFractionalSeconds])
    )

    private static func makeDateFormatter(_ format: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = zhLocale
        f.dateFormat = format
        return f
    }

    private static func makeISOFormatter(_ options: ISO8601DateFormatter.Options) -> ISO8601DateFormatter {
        let f = ISO8601DateFormatter()
        f.timeZone = TimeZone(secondsFromGMT: 0)
        f.formatOptions = options
        return f
    }

    static func percent(_ value: Double) -> String {
        if value > 0, value < 10 {
            return String(format: "%.1f%%", value)
        }
        return "\(Int(value.rounded()))%"
    }

    static func credits(_ value: Double) -> String {
        if value >= 1 {
            return creditsWholeFormatter.with { $0.string(from: NSNumber(value: value)) ?? "\(value)" }
        }
        return creditsFractionFormatter.with { $0.string(from: NSNumber(value: value)) ?? "\(value)" }
    }

    static func amount(_ value: Double, currency: String) -> String {
        let text = moneyFormatter.with { f in
            f.string(from: NSNumber(value: value)) ?? String(format: "%.2f", value)
        }
        return "\(text) \(currency)"
    }

    static func clock(_ date: Date) -> String {
        clockFormatter.with { $0.string(from: date) }
    }

    static func shortDate(_ date: Date) -> String {
        let cal = Calendar.current
        if cal.component(.year, from: date) == cal.component(.year, from: Date()) {
            return monthDayFormatter.with { $0.string(from: date) }
        }
        return fullDateFormatter.with { $0.string(from: date) }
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

    static func parseISO(_ string: String?) -> Date? {
        guard let string, !string.isEmpty else { return nil }
        if let date = isoFractional.with({ $0.date(from: string) }) {
            return date
        }
        return isoPlain.with { $0.date(from: string) }
    }

    static func isoString(_ date: Date) -> String {
        isoPlain.with { $0.string(from: date) }
    }
}

extension NumberFormatter {
    fileprivate func configured(_ body: (NumberFormatter) -> Void) -> NumberFormatter {
        body(self)
        return self
    }
}
