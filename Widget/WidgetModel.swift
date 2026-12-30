import Foundation
import SQLite3

// MARK: - Window & Subscription model (mirrors windows/src/model.rs: percent = USED %)

struct WidgetWindow {
    let key: String        // "fiveHour" / "weekly" / "monthly" / other
    let label: String      // short label for card ("5h", "周", "月"...)
    let used: Double       // 0...100 USED percent
    let resetsAt: Date?
}

struct WidgetSubscription {
    let id: String
    let title: String
    let icon: String       // "kimi" / "minimax" / "opencode" / "opendesign" / "deepseek"
    let tag: String        // e.g. Coding / Go
    var ok: Bool
    var error: String?
    var isStale: Bool = false
    var windows: [WidgetWindow]
    var amountText: String?  // balance-only (DeepSeek)
    var balanceNote: String? // e.g. MiniMax credits / balance row
    var notes: [String]

    var isBalanceOnly: Bool {
        if id == "deepseek" { return true }
        return windows.isEmpty && amountText != nil
    }

    func window(_ key: String) -> WidgetWindow? {
        windows.first { $0.key == key }
    }

    // Windows render.rs badge_used_pct: monthly used first, else weekly used + its resetAt.
    var midUsedAndReset: (Double?, Date?) {
        if let m = window("monthly") { return (min(max(m.used, 0), 100), m.resetsAt) }
        if let w = window("weekly") { return (min(max(w.used, 0), 100), w.resetsAt) }
        return (nil, nil)
    }
}

// Sort identical to Windows collect.rs order_subscriptions: non-balance first by initial, balance-only tail.
func orderWidgetSubscriptions(_ data: [WidgetSubscription]) -> [WidgetSubscription] {
    func initialSeq(_ title: String) -> String {
        var out = ""
        for scalar in title.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars {
            let v = scalar.value
            if (65...90).contains(v) { out.append(Character(scalar)) }
            else if (97...122).contains(v) { out.append(Character(Unicode.Scalar(v - 32)!)) }
            else if (48...57).contains(v) { out.append(Character(scalar)) }
            else if (0x4e00...0x9fff).contains(v) {
                // Chinese titles map to "#" band (tier 1) like GB2312 non-level-1 fallback
                out.append("#")
            }
        }
        return out
    }
    func sortKey(_ title: String) -> (Int, String, String) {
        let t = title.trimmingCharacters(in: .whitespaces)
        let s = initialSeq(t)
        if s.isEmpty { return (2, "", t) }
        if s.hasPrefix("#") { return (1, s, t) }
        return (0, s, t)
    }
    let rings = data.filter { !$0.isBalanceOnly }.sorted { sortKey($0.title) < sortKey($1.title) }
    let tail = data.filter { $0.isBalanceOnly }.sorted { sortKey($0.title) < sortKey($1.title) }
    return rings + tail
}

// Adapt existing Swift Snapshot (remaining %) into WidgetSubscription (used %).
func adaptSnapshot(_ snap: Snapshot) -> WidgetSubscription {
    func mapKey(_ w: QuotaWindow) -> (String, String)? {
        switch (w.id, w.label) {
        case ("rolling", _), ("limit_5h", _), (_, "5 小时"), ("subscription_5h", _): return ("fiveHour", "5h")
        case ("weekly", _), ("limit_7d", _), (_, "周"), ("subscription_weekly", _): return ("weekly", "周")
        case ("monthly", _), ("limit_month_total", _), ("limit_month_code", _), (_, "月总量"), (_, "月代码"), (_, "月"): return ("monthly", "月")
        default:
            // Label fallback (Kimi fallback branch emits "w0"/"w1" with labels like "5 小时", "7 天", "30 天")
            if w.label.contains("5 小时") || w.label == "24 小时" { return ("fiveHour", "5h") }
            if w.label.contains("7 天") || w.label.contains("周") { return ("weekly", "周") }
            if w.label.contains("月") || w.label.contains("30 天") { return ("monthly", "月") }
            return nil
        }
    }

    var mapped: [WidgetWindow] = []
    for w in snap.windows {
        guard w.displayText == nil else { continue } // credit-pool displayText is an absolute number, not a %
        guard let (key, shortLabel) = mapKey(w) else { continue }
        // If fallback labels like "5h" caused a shortLabel mismatch, use short canonical label:
        let canonicalLabel = key == "fiveHour" ? "5h" : (key == "weekly" ? "周" : "月")
        _ = shortLabel
        let used = min(max(100 - w.remaining, 0), 100)
        if mapped.contains(where: { $0.key == key }) { continue } // prefer first matching window per bucket
        mapped.append(WidgetWindow(key: key, label: canonicalLabel, used: used, resetsAt: w.resetsAt))
    }

    // Put fiveHour / weekly / monthly in canonical order
    let order = ["fiveHour": 0, "weekly": 1, "monthly": 2]
    mapped.sort { (order[$0.key] ?? 9) < (order[$1.key] ?? 9) }

    let amountText: String? = snap.amountText
    var notes: [String] = snap.detailLines
    // MiniMax credit pool: show amount as a non-bar row / note, never a bar (user v14 rule)
    for w in snap.windows where w.displayText != nil {
        notes.insert("积分 \(w.displayText ?? "")", at: 0)
    }
    let icon: String, tag: String, title: String
    switch snap.id {
    case .kimi: icon = "kimi"; tag = "Coding"; title = "Kimi"
    case .minimax: icon = "minimax"; tag = ""; title = "MiniMax"
    case .opencode: icon = "opencode"; tag = "Go"; title = "OpenCode"
    case .deepseek: icon = "deepseek"; tag = "API"; title = "DeepSeek"
    }
    return WidgetSubscription(
        id: snap.id.rawValue,
        title: title,
        icon: icon,
        tag: tag,
        ok: snap.error == nil || (!snap.windows.isEmpty && snap.isStale),
        error: snap.error,
        isStale: snap.isStale,
        windows: mapped,
        amountText: amountText,
        balanceNote: nil,
        notes: notes
    )
}

// Badge ring filter: non-balance-only subscriptions that have a fiveHour window (failed ones only if cached fiveHour exists).
func badgeSubscriptions(_ data: [WidgetSubscription]) -> [WidgetSubscription] {
    data.filter { sub in
        if sub.isBalanceOnly { return false }
        return sub.window("fiveHour") != nil
    }
}

// MARK: - Token statistics (port of windows/src/tokens.rs to macOS paths)

struct TokenItem { let label: String; let count: Int64 }
struct TokenGroup { let source: String; let items: [TokenItem]; let subtotal: Int64 }
struct TokenStats { let total: Int64; let groups: [TokenGroup] }

enum TokenCollector {
    static func fmt(_ n: Int64) -> String {
        let f = Double(n)
        if f >= 1e8 { return String(format: "%.2f亿", f / 1e8) }
        if f >= 1e4 { return String(format: "%.1f万", f / 1e4) }
        return "\(n)"
    }

    private static func providerLabel(fromModel model: String) -> String {
        let s = model.trimmingCharacters(in: .whitespaces)
        let stripped = s.hasPrefix("custom_provider:") ? String(s.dropFirst("custom_provider:".count)) : s
        // Handle strings like "minimax/MiniMax-M4" or "kimi-code/k3.2-flash" or "open-design/..." or "Kimi For Coding/k3.1-pro"
        let head: String
        if let slash = stripped.firstIndex(of: "/") {
            head = String(stripped[..<slash])
        } else {
            head = stripped
        }
        let low = head.lowercased()
        if low.contains("opendesign") || low.contains("open-design") { return "OpenDesign" }
        if low.contains("opencode") { return "OpenCode" }
        if low.contains("kimi") || low == "moonshot" { return "Kimi" }
        if low.contains("minimax") { return "MiniMax" }
        if low.contains("deepseek") { return "DeepSeek" }
        if low.contains("glm") || low.contains("zhipu") { return "GLM" }
        if head.isEmpty { return "未知" }
        return head
    }

    private static func dayStartMs() -> Int64 {
        let now = Date()
        let cal = Calendar.current
        let comps = cal.dateComponents([.year, .month, .day], from: now)
        guard let midnight = cal.date(from: comps) else { return 0 }
        return Int64(midnight.timeIntervalSince1970 * 1000)
    }

    // Pick active DB by max(ts) across known locations
    private static func candidateDBs() -> [String] {
        let home = NSHomeDirectory()
        var paths = [
            home + "/.minimax/v2/sqlite/runtime-state.sqlite",
            (FileManager.default.currentDirectoryPath) + "/.minimax/v2/sqlite/runtime-state.sqlite"
        ]
        if let envDir = ProcessInfo.processInfo.environment["AIQUOTA_DATA_DIR"], !envDir.isEmpty {
            paths.insert(envDir + "/v2/sqlite/runtime-state.sqlite", at: 0)
        }
        var seen = Set<String>()
        return paths.filter { FileManager.default.fileExists(atPath: $0) && seen.insert($0).inserted }
    }

    private static func openReadOnly(_ path: String) -> OpaquePointer? {
        var db: OpaquePointer?
        let flags = SQLITE_OPEN_READONLY | SQLITE_OPEN_URI
        let uri = "file:" + path + "?mode=ro"
        guard sqlite3_open_v2(uri, &db, flags, nil) == SQLITE_OK, let handle = db else {
            if db != nil { sqlite3_close(db) }
            return nil
        }
        sqlite3_busy_timeout(handle, 600)
        sqlite3_exec(handle, "PRAGMA cache_size = -256;", nil, nil, nil)
        return handle
    }

    static func collect() -> TokenStats? {
        let start = dayStartMs()
        var mcodePer: [String: Int64] = [:]

        var bestDB: (String, Int64)? = nil
        for path in candidateDBs() {
            guard let db = openReadOnly(path) else { continue }
            var stmt: OpaquePointer?
            var mx: Int64 = 0
            if sqlite3_prepare_v2(db, "SELECT max(ts) FROM local_runtime_token_usage", -1, &stmt, nil) == SQLITE_OK {
                if sqlite3_step(stmt) == SQLITE_ROW { mx = sqlite3_column_int64(stmt, 0) }
            }
            sqlite3_finalize(stmt)
            sqlite3_close(db)
            if mx > 0, bestDB == nil || mx > bestDB!.1 {
                bestDB = (path, mx)
            }
        }

        if let (path, _) = bestDB, let db = openReadOnly(path) {
            let sql = """
            SELECT model, SUM(coalesce(input_tokens,0)+coalesce(output_tokens,0)+coalesce(reasoning_tokens,0)+coalesce(cache_read_tokens,0)+coalesce(cache_write_tokens,0))
            FROM local_runtime_token_usage WHERE ts >= ?1 GROUP BY model
            """
            var stmt: OpaquePointer?
            if sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK {
                sqlite3_bind_int64(stmt, 1, start)
                while sqlite3_step(stmt) == SQLITE_ROW {
                    let model = sqlite3_column_text(stmt, 0).map { String(cString: $0) } ?? ""
                    let total = sqlite3_column_int64(stmt, 1)
                    guard total > 0 else { continue }
                    let label = providerLabel(fromModel: model)
                    mcodePer[label, default: 0] += total
                }
            }
            sqlite3_finalize(stmt)
            sqlite3_close(db)
        }

        let kimiPer = kimiCodeDailyTokens(startMs: start)
        let mcodeTotal = mcodePer.values.filter { $0 > 0 }.reduce(0, +)
        let kimiTotal = kimiPer.values.filter { $0 > 0 }.reduce(0, +)
        let totalAll = mcodeTotal + kimiTotal
        guard totalAll > 0 else { return nil }

        var groups: [TokenGroup] = []
        if mcodeTotal > 0 {
            let items = mcodePer.filter { $0.value > 0 }.map { TokenItem(label: $0.key, count: $0.value) }.sorted { $0.count > $1.count }
            groups.append(TokenGroup(source: "MCode", items: items, subtotal: mcodeTotal))
        }
        if kimiTotal > 0 {
            let items = kimiPer.filter { $0.value > 0 }.map { TokenItem(label: $0.key, count: $0.value) }.sorted { $0.count > $1.count }
            groups.append(TokenGroup(source: "Kimi Code", items: items, subtotal: kimiTotal))
        }
        groups.sort { $0.subtotal > $1.subtotal }
        return TokenStats(total: totalAll, groups: groups)
    }

    private static func collectWireFiles(in dir: URL, depth: Int) -> [URL] {
        if depth <= 0 { return [] }
        let fm = FileManager.default
        guard let entries = try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles]) else { return [] }
        var out: [URL] = []
        for url in entries {
            let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory ?? false
            if isDir {
                out.append(contentsOf: collectWireFiles(in: url, depth: depth - 1))
            } else if url.lastPathComponent == "wire.jsonl" {
                out.append(url)
            }
        }
        return out
    }

    static func kimiCodeDailyTokens(startMs: Int64) -> [String: Int64] {
        var out: [String: Int64] = [:]
        let root = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".kimi-code/sessions")
        let files = collectWireFiles(in: root, depth: 6)
        for f in files {
            let mtime = (try? f.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate?.timeIntervalSince1970 ?? 0
            if Int64(mtime * 1000) < startMs - 3_600_000 { continue }
            guard let handle = try? FileHandle(forReadingFrom: f) else { continue }
            defer { try? handle.close() }
            var buffer = Data()
            let chunkSize = 64 * 1024
            while true {
                let chunk = (try? handle.read(upToCount: chunkSize)) ?? Data()
                if chunk.isEmpty { break }
                buffer.append(chunk)
                while let nl = buffer.firstIndex(of: 0x0A) {
                    let lineData = buffer.subdata(in: 0..<nl)
                    buffer.removeSubrange(0...nl)
                    processLine(lineData, startMs: startMs, into: &out)
                }
                if buffer.count > 4 * 1024 * 1024 {
                    if let lastNl = buffer.lastIndex(of: 0x0A) { buffer.removeSubrange(0..<lastNl) } else { buffer.removeAll() }
                }
            }
            if !buffer.isEmpty { processLine(buffer, startMs: startMs, into: &out) }
        }
        return out
    }

    private static func processLine(_ data: Data, startMs: Int64, into out: inout [String: Int64]) {
        // Fast prefilter to avoid JSON parsing 10MB+ logs line by line unnecessarily
        guard data.count > 0, data.range(of: Data("usage.record".utf8)) != nil else { return }
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              obj["type"] as? String == "usage.record",
              obj["usageScope"] as? String == "turn"
        else { return }
        let ts = (obj["time"] as? NSNumber)?.int64Value ?? 0
        guard ts >= startMs, let model = obj["model"] as? String, let u = obj["usage"] as? [String: Any] else { return }
        var sum: Int64 = 0
        for k in ["inputOther", "output", "inputCacheRead", "inputCacheCreation"] {
            sum += (u[k] as? NSNumber)?.int64Value ?? 0
        }
        guard sum > 0 else { return }
        let label = providerLabel(fromModel: model)
        out[label, default: 0] += sum
    }

    // ---- Daily per-provider usage series (for the tip-card sparkline) ----

    private static func bestDBPath() -> String? {
        var best: (String, Int64)? = nil
        for path in candidateDBs() {
            guard let db = openReadOnly(path) else { continue }
            var stmt: OpaquePointer?
            var mx: Int64 = 0
            if sqlite3_prepare_v2(db, "SELECT max(ts) FROM local_runtime_token_usage", -1, &stmt, nil) == SQLITE_OK {
                if sqlite3_step(stmt) == SQLITE_ROW { mx = sqlite3_column_int64(stmt, 0) }
            }
            sqlite3_finalize(stmt)
            sqlite3_close(db)
            if mx > 0, best == nil || mx > best!.1 {
                best = (path, mx)
            }
        }
        return best?.0
    }

    /// 近 N 日（默认 7 天）每个 provider 的每日 token 总量。
    /// key = provider 标签（"Kimi" / "MiniMax" / ...）；value 索引 0 = 最早一天，末位 = 今天。
    /// 口径与 Windows 端 windows/src/tokens.rs 的 collect_token_series 一致。
    static func collectDailySeries(days: Int = 7) -> [String: [Int64]] {
        let n = max(days, 1)
        let offMs = Int64(TimeZone.current.secondsFromGMT()) * 1000
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let todayIdx = (nowMs + offMs) / 86_400_000
        var out: [String: [Int64]] = [:]

        func push(_ label: String, _ dayIdx: Int64, _ tokens: Int64) {
            guard tokens > 0 else { return }
            let pos = todayIdx - dayIdx          // 0 = 今天
            guard pos >= 0, pos < Int64(n) else { return }
            let idx = n - 1 - Int(pos)            // 最早在前
            var arr = out[label] ?? Array(repeating: 0, count: n)
            arr[idx] += tokens
            out[label] = arr
        }

        let windowStart = (todayIdx - Int64(n) + 1) * 86_400_000 - offMs

        // MCode 账本：一次 SQL 按（本地天, 模型）聚合
        if let path = bestDBPath(), let db = openReadOnly(path) {
            let sql = """
            SELECT ((ts + ?2) / 86400000) AS day, model,
                   SUM(coalesce(input_tokens,0)+coalesce(output_tokens,0)+coalesce(reasoning_tokens,0)+coalesce(cache_read_tokens,0)+coalesce(cache_write_tokens,0))
            FROM local_runtime_token_usage WHERE ts >= ?1 GROUP BY day, model
            """
            var stmt: OpaquePointer?
            if sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK {
                sqlite3_bind_int64(stmt, 1, windowStart)
                sqlite3_bind_int64(stmt, 2, offMs)
                while sqlite3_step(stmt) == SQLITE_ROW {
                    let day = sqlite3_column_int64(stmt, 0)
                    let model = sqlite3_column_text(stmt, 1).map { String(cString: $0) } ?? ""
                    let total = sqlite3_column_int64(stmt, 2)
                    guard total > 0 else { continue }
                    push(providerLabel(fromModel: model), day, total)
                }
            }
            sqlite3_finalize(stmt)
            sqlite3_close(db)
        }

        // Kimi Code 桌面端日志：同一批 usage.record，按本地天聚合
        for (label, dayIdx, tokens) in kimiCodeTokensByDay(startMs: windowStart, offMs: offMs) {
            push(label, dayIdx, tokens)
        }
        return out
    }

    private static func kimiCodeTokensByDay(startMs: Int64, offMs: Int64) -> [(String, Int64, Int64)] {
        var agg: [String: Int64] = [:]
        let root = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".kimi-code/sessions")
        let files = collectWireFiles(in: root, depth: 6)
        for f in files {
            let mtime = (try? f.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate?.timeIntervalSince1970 ?? 0
            if Int64(mtime * 1000) < startMs - 3_600_000 { continue }
            guard let handle = try? FileHandle(forReadingFrom: f) else { continue }
            defer { try? handle.close() }
            var buffer = Data()
            let chunkSize = 64 * 1024
            while true {
                let chunk = (try? handle.read(upToCount: chunkSize)) ?? Data()
                if chunk.isEmpty { break }
                buffer.append(chunk)
                while let nl = buffer.firstIndex(of: 0x0A) {
                    let lineData = buffer.subdata(in: 0..<nl)
                    buffer.removeSubrange(0...nl)
                    processLineByDay(lineData, startMs: startMs, offMs: offMs, into: &agg)
                }
                if buffer.count > 4 * 1024 * 1024 {
                    if let lastNl = buffer.lastIndex(of: 0x0A) { buffer.removeSubrange(0..<lastNl) } else { buffer.removeAll() }
                }
            }
            if !buffer.isEmpty { processLineByDay(buffer, startMs: startMs, offMs: offMs, into: &agg) }
        }
        var out: [(String, Int64, Int64)] = []
        for (key, value) in agg {
            let parts = key.split(separator: "|", maxSplits: 1).map(String.init)
            guard parts.count == 2, let day = Int64(parts[1]) else { continue }
            out.append((parts[0], day, value))
        }
        return out
    }

    private static func processLineByDay(_ data: Data, startMs: Int64, offMs: Int64, into out: inout [String: Int64]) {
        guard data.count > 0, data.range(of: Data("usage.record".utf8)) != nil else { return }
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              obj["type"] as? String == "usage.record",
              obj["usageScope"] as? String == "turn"
        else { return }
        let ts = (obj["time"] as? NSNumber)?.int64Value ?? 0
        guard ts >= startMs, let model = obj["model"] as? String, let u = obj["usage"] as? [String: Any] else { return }
        var sum: Int64 = 0
        for k in ["inputOther", "output", "inputCacheRead", "inputCacheCreation"] {
            sum += (u[k] as? NSNumber)?.int64Value ?? 0
        }
        guard sum > 0 else { return }
        let label = providerLabel(fromModel: model)
        let dayIdx = (ts + offMs) / 86_400_000
        out["\(label)|\(dayIdx)", default: 0] += sum
    }
}

// MARK: - Optional OpenDesign preflight (port of fetch_opendesign from Windows fetch.rs)

enum OpenDesignPreflight {
    private static let base = "https://amr-api.open-design.ai/api"

    // Optional controlKey stored at ~/.minimax/aiQuota/opendesign-control-key (or env OPENDESIGN_CONTROL_KEY).
    // If absent or rejected (401/403), OpenDesign simply stays out of the rings (never fabricates data).
    static func loadControlKey() -> String? {
        if let k = ProcessInfo.processInfo.environment["OPENDESIGN_CONTROL_KEY"]?.trimmingCharacters(in: .whitespacesAndNewlines), !k.isEmpty {
            return k
        }
        let p = NSHomeDirectory() + "/.minimax/aiQuota/opendesign-control-key"
        if let s = try? String(contentsOfFile: p, encoding: .utf8).trimmingCharacters(in: .whitespacesAndNewlines), !s.isEmpty {
            return s
        }
        return nil
    }

    static func fetch() async -> WidgetSubscription? {
        guard let key = loadControlKey() else { return nil }
        guard let curData = await getJSON(base + "/v1/workspaces/current", key: key),
              let wid = (curData["activeWorkspaceId"] as? String) ?? (curData["workspaceId"] as? String) ?? (curData["id"] as? String) ?? ((curData["workspace"] as? [String: Any])?["id"] as? String)
        else { return nil }
        guard let pf = await getJSON(base + "/v1/workspaces/\(wid)/billing/preflight", key: key) else { return nil }

        var windows: [WidgetWindow] = []
        if let plan = pf["codingPlan"] as? [String: Any], let arr = plan["windows"] as? [[String: Any]] {
            for w in arr {
                let dur = num(w["durationSeconds"]) ?? 0
                let limit = num(w["limitCredits"]) ?? 0
                let rem = num(w["remainingCredits"])
                let used = num(w["usedCredits"]) ?? (rem.map { limit - $0 } ?? 0)
                guard limit > 0 else { continue }
                let pct = min(max(used * 100 / limit, 0), 100)
                let resetStr = (w["resetsAt"] as? String) ?? (w["resetAt"] as? String)
                let reset = Formatters.parseISO(resetStr)
                if abs(dur - 18000) < 60 {
                    windows.append(WidgetWindow(key: "fiveHour", label: "5h", used: pct, resetsAt: reset))
                } else if abs(dur - 604800) < 60 {
                    windows.append(WidgetWindow(key: "weekly", label: "周", used: pct, resetsAt: reset))
                }
            }
        }

        var amountText: String? = nil
        if let wallet = await getJSON(base + "/v1/wallet/balance", key: key), let usd = num(wallet["balanceUsd"]) {
            amountText = String(format: "$%.2f", usd)
        } else if let usd = num(pf["balanceUsd"]) {
            amountText = String(format: "$%.2f", usd)
        }

        guard !windows.isEmpty || amountText != nil else { return nil }
        return WidgetSubscription(
            id: "opendesign", title: "OpenDesign", icon: "opendesign", tag: "Go",
            ok: true, error: nil, windows: windows, amountText: amountText, balanceNote: nil, notes: []
        )
    }

    private static func num(_ v: Any?) -> Double? {
        if let d = v as? Double { return d }
        if let n = v as? NSNumber { return n.doubleValue }
        if let s = v as? String { return Double(s) }
        return nil
    }

    private static func getJSON(_ urlStr: String, key: String) async -> [String: Any]? {
        guard let url = URL(string: urlStr) else { return nil }
        var req = URLRequest(url: url, timeoutInterval: 20)
        req.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("DSH-Usage-Widget/2.0", forHTTPHeaderField: "User-Agent")
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              (resp as? HTTPURLResponse)?.statusCode == 200,
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        return obj
    }
}
