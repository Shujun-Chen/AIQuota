import Foundation

// MARK: - 最小 JSON 模型

/// 手写一个极简 JSON 序列化器，只为控制浮点数的两位小数格式。
/// 用 JSONEncoder 会把 98.50 输出成 98.5，不符合看板约定的两位小数。
enum JSONValue {
    case string(String)
    case number(Double)
    case null
    case array([JSONValue])
    case object([(String, JSONValue)])

    var text: String {
        switch self {
        case .string(let value):
            return "\"\(escape(value))\""
        case .number(let value):
            return String(format: "%.2f", value)
        case .null:
            return "null"
        case .array(let items):
            return "[" + items.map(\.text).joined(separator: ",") + "]"
        case .object(let fields):
            let body = fields.map { "\"\(escape($0.0))\":\($0.1.text)" }.joined(separator: ",")
            return "{" + body + "}"
        }
    }

    /// JSON 字符串转义：反斜杠、引号、换行等控制字符。
    private func escape(_ value: String) -> String {
        var out = ""
        out.reserveCapacity(value.count)
        for scalar in value.unicodeScalars {
            switch scalar {
            case "\\": out += "\\\\"
            case "\"": out += "\\\""
            case "\n": out += "\\n"
            case "\r": out += "\\r"
            case "\t": out += "\\t"
            default:
                if scalar.value < 0x20 {
                    out += String(format: "\\u%04x", scalar.value)
                } else {
                    out.unicodeScalars.append(scalar)
                }
            }
        }
        return out
    }
}

// MARK: - CLI 入口

/// 独立的命令行入口：并发拉取四家快照，输出单行 JSON 到 stdout。
/// 由 build.sh 编译为 `aiquota-cli`，供 Mini App 看板以 spawn 方式调用。
@main
struct AIQuotaCLI {
    static func main() async {
        let generatedAt = Date()
        let results = await fetchAll()

        // 按 ProviderID.displayed 的固定顺序组装，避免 TaskGroup 的返回顺序漂移。
        var providers: [JSONValue] = []
        for id in ProviderID.displayed {
            switch results[id] {
            case .success(let snapshot):
                providers.append(providerJSON(snapshot))
            case .failure(let error):
                providers.append(failedProviderJSON(id, error: error.message))
            case .none:
                providers.append(failedProviderJSON(id, error: "未获取到结果"))
            }
        }

        let root = JSONValue.object([
            ("generatedAt", .string(isoString(generatedAt))),
            ("providers", .array(providers))
        ])

        // 单行 JSON，末尾带换行。
        FileHandle.standardOutput.write(Data((root.text + "\n").utf8))
    }

    /// 与 QuotaStore.fetchAll 相同：TaskGroup 并发拉取，单家失败不影响整体。
    private static func fetchAll() async -> [ProviderID: Result<Snapshot, FetchError>] {
        await withTaskGroup(of: (ProviderID, Result<Snapshot, FetchError>).self) { group in
            for id in ProviderID.displayed {
                group.addTask {
                    (id, await Providers.fetch(id))
                }
            }
            var results: [ProviderID: Result<Snapshot, FetchError>] = [:]
            for await (id, result) in group {
                results[id] = result
            }
            return results
        }
    }

    /// 成功快照转 JSON。remaining 缺失时写 null，绝不补 0。
    private static func providerJSON(_ snapshot: Snapshot) -> JSONValue {
        let windows = snapshot.windows.map { window in
            JSONValue.object([
                ("id", .string(window.id)),
                ("label", .string(window.label)),
                ("remaining", .number(window.remaining)),
                ("resetsAt", window.resetsAt.map { .string(isoString($0)) } ?? .null),
                ("resetText", .string(Formatters.resetCountdown(window.resetsAt))),
                ("displayText", window.displayText.map { .string($0) } ?? .null)
            ])
        }

        return .object([
            ("id", .string(snapshot.id.rawValue)),
            ("name", .string(snapshot.id.displayName)),
            ("remaining", snapshot.remaining.map { .number($0) } ?? .null),
            ("amountText", snapshot.amountText.map { .string($0) } ?? .null),
            ("subtitle", .string(snapshot.subtitle)),
            ("detailLines", .array(snapshot.detailLines.map { .string($0) })),
            ("error", snapshot.error.map { .string($0) } ?? .null),
            ("windows", .array(windows))
        ])
    }

    /// 失败的那家仍保留 id/name，其余字段置空，error 带错误文案。
    private static func failedProviderJSON(_ id: ProviderID, error: String) -> JSONValue {
        .object([
            ("id", .string(id.rawValue)),
            ("name", .string(id.displayName)),
            ("remaining", .null),
            ("amountText", .null),
            ("subtitle", .string("")),
            ("detailLines", .array([])),
            ("error", .string(error)),
            ("windows", .array([]))
        ])
    }

    /// ISO8601 UTC 字符串，例如 2026-12-05T02:40:00Z。
    private static func isoString(_ date: Date) -> String {
        let formatter = ISO8601DateFormatter()
        formatter.timeZone = TimeZone(secondsFromGMT: 0)
        formatter.formatOptions = [.withInternetDateTime]
        return formatter.string(from: date)
    }
}
