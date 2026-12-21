import Foundation
import SQLite3

/// Decodes a JSON value that may arrive either as a number or as a numeric
/// string (the OpenDesign and DeepSeek endpoints both do this).
private struct FlexibleNumber: Decodable {
    let value: Double?

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if let number = try? container.decode(Double.self) {
            value = number
        } else if let text = try? container.decode(String.self) {
            value = Double(text)
        } else {
            value = nil
        }
    }
}

/// All network access, credential lookup and local database aggregation.
enum Providers {
    // MARK: - Entry point

    static func fetch(_ id: ProviderID) async -> Result<Snapshot, FetchError> {
        do {
            let snapshot: Snapshot
            switch id {
            case .opencode: snapshot = try await fetchOpenCode()
            case .kimi: snapshot = try await fetchKimi()
            case .minimax: snapshot = try await fetchMiniMax()
            case .glm: snapshot = try fetchLocalUsage(id, pattern: "%glm%")
            case .opendesign: snapshot = try await fetchOpenDesign()
            case .deepseek: snapshot = try await fetchDeepSeek()
            }
            return .success(snapshot)
        } catch let error as FetchError {
            return .failure(error)
        } catch {
            return .failure(.other(error.localizedDescription))
        }
    }

    /// Fetches every displayed provider concurrently. Shared by the menu bar app
    /// and the standalone CLI so both assemble the same result dictionary.
    static func fetchAllDisplayed() async -> [ProviderID: Result<Snapshot, FetchError>] {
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

    // MARK: - OpenCode Go

    private struct OpenCodeResponse: Decodable {
        struct Window: Decodable {
            let status: String?
            let percent: Double?
            let resetsAt: String?
        }
        struct Usage: Decodable {
            let rolling: Window?
            let weekly: Window?
            let monthly: Window?
        }
        let usage: Usage
    }

    private static func fetchOpenCode() async throws -> Snapshot {
        guard let key = Credentials.apiKey(provider: "opencode-go") else {
            throw FetchError.missing("未找到 OpenCode 凭证")
        }
        let data = try await HTTP.get("https://opencode.ai/inference/go/v1/usage", bearer: key)
        guard let decoded = try? JSONDecoder().decode(OpenCodeResponse.self, from: data) else {
            throw FetchError.decode("OpenCode 返回格式异常")
        }

        let definitions: [(String, String, OpenCodeResponse.Window?)] = [
            ("rolling", "5 小时", decoded.usage.rolling),
            ("weekly", "周", decoded.usage.weekly),
            ("monthly", "月", decoded.usage.monthly)
        ]
        var windows: [QuotaWindow] = []
        for (key, label, window) in definitions {
            guard let window, let used = window.percent else { continue }
            let remaining = min(max(100 - used, 0), 100)
            windows.append(QuotaWindow(
                id: key,
                label: label,
                remaining: remaining,
                resetsAt: parseISO(window.resetsAt)
            ))
        }
        guard let primary = windows.min(by: { $0.remaining < $1.remaining }) else {
            throw FetchError.decode("OpenCode 未返回可用额度窗口")
        }

        var subtitle = "\(primary.label)窗口 · \(Formatters.resetCountdown(primary.resetsAt))"
        if primary.label != "5 小时" {
            subtitle = "\(primary.label)度窗口 · \(Formatters.resetCountdown(primary.resetsAt))"
        }

        return Snapshot(
            id: .opencode,
            kind: .remote,
            remaining: primary.remaining,
            windows: windows,
            subtitle: subtitle,
            detailLines: [],
            local: nil,
            error: nil,
            isStale: false,
            updatedAt: Date()
        )
    }

    // MARK: - Kimi

    private struct KimiResponse: Decodable {
        struct Window: Decodable {
            let duration: Int?
            let timeUnit: String?
        }
        struct Detail: Decodable {
            let limit: String?
            let remaining: String?
            let resetTime: String?
        }
        struct Limit: Decodable {
            let window: Window?
            let detail: Detail?
        }
        /// One window entry from `usages`: used ratio (0...1) plus reset time.
        struct UsageWindow: Decodable {
            let usedRatio: Double?
            let resetTime: String?

            enum CodingKeys: String, CodingKey {
                case usedRatio = "used_ratio"
                case resetTime = "reset_time"
            }

            /// Remaining percentage, clamped to 0...100.
            var remaining: Double? {
                guard let usedRatio else { return nil }
                return min(max(100 - usedRatio * 100, 0), 100)
            }

            var resetsAt: Date? { Providers.parseISO(resetTime) }
        }
        struct WalletUsages: Decodable {
            let limit5h: UsageWindow?
            /// Weekly window: only plan accounts (e.g. the Moderato tier) return it.
            let limit7d: UsageWindow?
            let limitMonthTotal: UsageWindow?
            let limitMonthCode: UsageWindow?

            enum CodingKeys: String, CodingKey {
                case limit5h = "limit_5h"
                case limit7d = "limit_7d"
                case limitMonthTotal = "limit_month_total"
                case limitMonthCode = "limit_month_code"
            }

            var isEmpty: Bool {
                limit5h == nil && limit7d == nil && limitMonthTotal == nil && limitMonthCode == nil
            }
        }
        struct BoosterWallet: Decodable {
            let usages: WalletUsages?
        }
        /// The live endpoint puts the full window set at the top level; `booster_wallet.usages`
        /// is accepted as a compatibility fallback. `booster_wallet`'s other fields are ignored.
        let limits: [Limit]?
        let usages: WalletUsages?
        let boosterWallet: BoosterWallet?

        enum CodingKeys: String, CodingKey {
            case limits
            case usages
            case boosterWallet = "booster_wallet"
        }

        var walletUsages: WalletUsages? {
            if let usages, !usages.isEmpty { return usages }
            if let nested = boosterWallet?.usages, !nested.isEmpty { return nested }
            return nil
        }
    }

    /// Access token of the currently logged-in Kimi Code account.
    ///
    /// The stored access token lives 15 minutes; when it is close to expiry the
    /// refresh token is exchanged for a new one (form-encoded POST). The credential
    /// file belongs to the Kimi Code desktop app and is not written back here — the
    /// app refreshes and rewrites it on its own.
    private static func kimiOAuthAccessToken() async -> String? {
        guard let oauth = Credentials.kimiOAuthCredentials() else { return nil }
        if let token = oauth.accessToken, !token.isEmpty {
            if let expiresAt = oauth.expiresAt, expiresAt > Date().addingTimeInterval(60) {
                return token
            }
        }
        guard let refreshToken = oauth.refreshToken, !refreshToken.isEmpty,
              let clientId = oauth.clientId, !clientId.isEmpty else { return nil }

        do {
            let data = try await HTTP.postForm("https://auth.kimi.com/api/oauth/token", fields: [
                "grant_type": "refresh_token",
                "client_id": clientId,
                "refresh_token": refreshToken
            ])
            guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let token = root["access_token"] as? String,
                  !token.isEmpty else { return nil }
            return token
        } catch {
            return nil
        }
    }

    private static func fetchKimi() async throws -> Snapshot {
        // The logged-in Kimi Code account wins; the API key is the fallback so the
        // card still has numbers when the session cannot be refreshed.
        if let token = await kimiOAuthAccessToken(),
           let snapshot = try? await fetchKimiSnapshot(bearer: token, accountName: kimiAccountName(for: token)) {
            return snapshot
        }
        guard let credential = Credentials.kimiAPIKeyCredential() else {
            throw FetchError.missing("未找到 Kimi 凭证")
        }
        return try await fetchKimiSnapshot(bearer: credential.key, accountName: credential.name)
    }

    /// Display name for the logged-in account, looked up by its user_id.
    private static func kimiAccountName(for token: String) -> String? {
        guard let userId = Credentials.jwtPayload(token)?["user_id"] as? String else { return nil }
        return Credentials.kimiAccountLabels()[userId]
    }

    private static func fetchKimiSnapshot(bearer: String, accountName: String?) async throws -> Snapshot {
        let data = try await HTTP.get("https://api.kimi.com/coding/v1/usages", bearer: bearer)
        guard let decoded = try? JSONDecoder().decode(KimiResponse.self, from: data),
              let windows = buildKimiWindows(decoded),
              let primary = windows.min(by: { $0.remaining < $1.remaining }) else {
            throw FetchError.decode("Kimi 未返回可用额度窗口")
        }

        return Snapshot(
            id: .kimi,
            kind: .remote,
            remaining: primary.remaining,
            windows: windows,
            subtitle: "\(primary.label)窗口 · \(Formatters.resetCountdown(primary.resetsAt))",
            detailLines: accountName.map { ["账号 \($0)"] } ?? [],
            local: nil,
            error: nil,
            isStale: false,
            updatedAt: Date()
        )
    }

    /// Window assembly for Kimi. `usages` (all windows) wins when present;
    /// otherwise the legacy `limits` array is used as a fallback. Returns nil only
    /// when neither source yields a window.
    private static func buildKimiWindows(_ decoded: KimiResponse) -> [QuotaWindow]? {
        var windows: [QuotaWindow] = []
        if let usages = decoded.walletUsages {
            // Fixed order; missing windows are skipped (no placeholders).
            // Plan accounts return 5 小时 + 周, boost accounts return 5 小时 + 两个月度窗口.
            let definitions: [(String, String, KimiResponse.UsageWindow?)] = [
                ("limit_5h", "5 小时", usages.limit5h),
                ("limit_7d", "周", usages.limit7d),
                ("limit_month_total", "月总量", usages.limitMonthTotal),
                ("limit_month_code", "月代码", usages.limitMonthCode)
            ]
            for (id, label, window) in definitions {
                guard let remaining = window?.remaining else { continue }
                windows.append(QuotaWindow(
                    id: id,
                    label: label,
                    remaining: remaining,
                    resetsAt: window?.resetsAt
                ))
            }
        } else if let limits = decoded.limits, !limits.isEmpty {
            for (index, limit) in limits.enumerated() {
                guard let detail = limit.detail,
                      let limitValue = Double(detail.limit ?? ""), limitValue > 0,
                      let remainingValue = Double(detail.remaining ?? "") else { continue }
                let percent = min(max(remainingValue / limitValue * 100, 0), 100)
                windows.append(QuotaWindow(
                    id: "w\(index)",
                    label: windowLabel(limit.window),
                    remaining: percent,
                    resetsAt: parseISO(detail.resetTime)
                ))
            }
        }
        return windows.isEmpty ? nil : windows
    }

    private static func windowLabel(_ window: KimiResponse.Window?) -> String {
        guard let window, let duration = window.duration else { return "周期" }
        switch window.timeUnit {
        case "TIME_UNIT_MINUTE":
            if duration >= 60 {
                let hours = duration / 60
                return hours == 24 ? "24 小时" : "\(hours) 小时"
            }
            return "\(duration) 分钟"
        case "TIME_UNIT_HOUR": return "\(duration) 小时"
        case "TIME_UNIT_DAY": return "\(duration) 天"
        default: return "\(duration) 分钟"
        }
    }

    // MARK: - MiniMax

    private struct MiniMaxMembership: Decodable {
        struct Summary: Decodable {
            let total_remaining_amount: String?
            let purchased_remaining_amount: String?
            let free_remaining_amount: String?
        }
        let has_token_plan: Bool?
        let subscription_type: String?
        let is_pro_builder: Bool?
        let op_credit_summary: Summary?
        let token_plan_tier: String?
        let token_plan_expires_at: Int64?
        let op_group_id: String?
    }

    /// Coding-plan subscription usage. One entry per model; only `general` is rendered.
    private struct MiniMaxSubscription: Decodable {
        struct ModelRemains: Decodable {
            let model_name: String?
            let remains_time: Int64?
            let weekly_remains_time: Int64?
            let current_interval_total_count: Int64?
            let current_interval_usage_count: Int64?
            let current_weekly_total_count: Int64?
            let current_weekly_usage_count: Int64?
            let current_interval_status: Int?
            let current_weekly_status: Int?
            let current_interval_remaining_percent: Double?
            let current_weekly_remaining_percent: Double?
        }
        struct BaseResp: Decodable {
            let status_code: Int?
        }
        let model_remains: [ModelRemains]?
        let base_resp: BaseResp?
    }

    private struct MiniMaxCredits: Decodable {
        struct Item: Decodable {
            let granted_amount: String?
            let remaining_amount: String?
            let expire_at_ms: Int64?
            let credit_type: Int?
        }
        let details: [Item]?
    }

    /// Builds the two subscription windows from the `general` entry.
    /// `*_remaining_percent` is authoritative. Fallback: the `*_usage_count` fields
    /// carry the **remaining** count on this endpoint (matches the official client),
    /// so remaining = usage_count / total_count, not the usual used-count maths.
    /// Status 3 means unlimited, which the panel cannot express, so the window is skipped.
    private static func buildMiniMaxSubscriptionWindows(_ entry: MiniMaxSubscription.ModelRemains) -> [QuotaWindow] {
        func remainingPercent(_ explicit: Double?, total: Int64?, usage: Int64?) -> Double? {
            if let explicit { return min(max(explicit, 0), 100) }
            guard let total, total > 0, let usage else { return nil }
            return min(max(Double(usage) / Double(total) * 100, 0), 100)
        }

        let now = Date()
        var windows: [QuotaWindow] = []

        if entry.current_interval_status != 3,
           let percent = remainingPercent(
               entry.current_interval_remaining_percent,
               total: entry.current_interval_total_count,
               usage: entry.current_interval_usage_count
           ) {
            windows.append(QuotaWindow(
                id: "subscription_5h",
                label: "5 小时",
                remaining: percent,
                resetsAt: entry.remains_time.map { now.addingTimeInterval(Double($0) / 1000) }
            ))
        }

        if entry.current_weekly_status != 3,
           let percent = remainingPercent(
               entry.current_weekly_remaining_percent,
               total: entry.current_weekly_total_count,
               usage: entry.current_weekly_usage_count
           ) {
            windows.append(QuotaWindow(
                id: "subscription_weekly",
                label: "周",
                remaining: percent,
                resetsAt: entry.weekly_remains_time.map { now.addingTimeInterval(Double($0) / 1000) }
            ))
        }

        return windows
    }

    private static func fetchMiniMax() async throws -> Snapshot {
        guard let token = Credentials.miniMaxToken() else {
            throw FetchError.missing("未找到 MiniMax 凭证")
        }

        var membership: MiniMaxMembership?
        var credits: MiniMaxCredits?
        var firstError: FetchError?

        do {
            let data = try await HTTP.post(
                "https://agent.minimax.cn/matrix/api/v1/commerce/get_membership_info",
                bearer: token,
                json: [:]
            )
            membership = try? JSONDecoder().decode(MiniMaxMembership.self, from: data)
            if membership == nil { firstError = .decode("MiniMax 会员接口返回格式异常") }
        } catch let error as FetchError {
            firstError = error
        }

        // Subscription windows are an enhancement: any failure here just leaves the
        // pool-only card of v8 untouched, so no error is propagated.
        var subscriptionWindows: [QuotaWindow] = []
        if let groupID = membership?.op_group_id, !groupID.isEmpty,
           membership?.has_token_plan == true {
            let url = "https://www.minimaxi.com/v1/api/openplatform/coding_plan/remains?business=Agent&device_platform=desktop"
            let data = try? await HTTP.get(url, bearer: token, headers: ["X-Group-Id": groupID])
            if let data, let decoded = try? JSONDecoder().decode(MiniMaxSubscription.self, from: data),
               decoded.base_resp?.status_code == 0,
               let general = decoded.model_remains?.first(where: { $0.model_name == "general" }) {
                subscriptionWindows = buildMiniMaxSubscriptionWindows(general)
            }
        }

        do {
            let data = try await HTTP.get(
                "https://agent.minimax.cn/minimax-cloud/api/v1/credit/details?page=1&page_size=100",
                bearer: token
            )
            credits = try? JSONDecoder().decode(MiniMaxCredits.self, from: data)
        } catch {
            // Credit details are optional decoration; membership stays authoritative.
        }

        guard membership != nil || credits?.details?.isEmpty == false else {
            throw firstError ?? .decode("MiniMax 无可用数据")
        }

        let items = credits?.details ?? []
        let granted = items.compactMap { Double($0.granted_amount ?? "") }.reduce(0, +)
        let remainingSum = items.compactMap { Double($0.remaining_amount ?? "") }.reduce(0, +)
        let percent: Double? = granted > 0 ? min(max(remainingSum / granted * 100, 0), 100) : nil

        let total = Double(membership?.op_credit_summary?.total_remaining_amount ?? "") ?? remainingSum
        let free = Double(membership?.op_credit_summary?.free_remaining_amount ?? "") ?? 0
        let purchased = Double(membership?.op_credit_summary?.purchased_remaining_amount ?? "") ?? 0

        let upcoming = items
            .compactMap { item -> (Date, Double)? in
                guard let ms = item.expire_at_ms, let value = Double(item.remaining_amount ?? ""), value > 0 else { return nil }
                return (Date(timeIntervalSince1970: Double(ms) / 1000), value)
            }
            .filter { $0.0 > Date() }
            .sorted { $0.0 < $1.0 }
            .first

        // Fixed order: 5 小时 → 周 → 积分. Missing subscription windows are skipped,
        // never replaced with placeholders.
        var windows: [QuotaWindow] = subscriptionWindows
        if let percent {
            // 积分是金额不是百分比：只给数字，不画进度条。
            windows.append(
                QuotaWindow(
                    id: "pool",
                    label: "积分",
                    remaining: percent,
                    resetsAt: upcoming?.0,
                    displayText: Formatters.credits(total)
                )
            )
        }

        var chips: [String] = []
        chips.append("可用 \(Formatters.credits(total)) 积分")
        if let upcoming {
            chips.append("\(Formatters.shortDate(upcoming.0))到期的 \(Formatters.credits(upcoming.1)) 积分")
        }
        if membership?.has_token_plan == true { chips.append("含 Token Plan") }

        var details: [String] = []
        if free > 0 || purchased > 0 {
            details.append("赠送 \(Formatters.credits(free)) · 付费 \(Formatters.credits(purchased))")
        }
        if membership?.has_token_plan == true, let tier = membership?.token_plan_tier, !tier.isEmpty {
            var line = "订阅 \(tier) 套餐"
            if let ms = membership?.token_plan_expires_at {
                let expiry = Date(timeIntervalSince1970: Double(ms) / 1000)
                line += " · 到期 \(Formatters.shortDate(expiry))"
            }
            details.insert(line, at: 0)
        }

        // All-window minimum, including the pool. When the subscription fetch fails the
        // subscriptionWindows array is empty and this reduces to the pool value (v8 behaviour).
        let primary = windows.min(by: { $0.remaining < $1.remaining })

        let subtitle: String
        if let primary, primary.id != "pool" {
            subtitle = "\(primary.label)窗口 · \(Formatters.resetCountdown(primary.resetsAt))"
        } else if let upcoming {
            subtitle = "积分 · 最近到期 \(Formatters.shortDate(upcoming.0))"
        } else {
            subtitle = "积分 · 余额"
        }

        return Snapshot(
            id: .minimax,
            kind: .remote,
            remaining: primary?.remaining,
            windows: windows,
            subtitle: subtitle,
            detailLines: details + [chips.joined(separator: " · ")],
            local: nil,
            error: nil,
            isStale: false,
            updatedAt: Date()
        )
    }

    // MARK: - OpenDesign

    private struct OpenDesignWorkspaces: Decodable {
        struct Item: Decodable {
            let workspaceId: String?
        }
        let items: [Item]?
    }

    private struct OpenDesignCodingPlan: Decodable {
        /// Credits arrive as JSON strings ("50000"); accept numbers too for robustness.
        struct Window: Decodable {
            let durationSeconds: Int?
            let usedCredits: Double?
            let limitCredits: Double?
            let remainingCredits: Double?
            let resetsAt: String?

            enum CodingKeys: String, CodingKey {
                case durationSeconds, usedCredits, limitCredits, remainingCredits, resetsAt
            }

            init(from decoder: Decoder) throws {
                let c = try decoder.container(keyedBy: CodingKeys.self)
                durationSeconds = try? c.decode(Int.self, forKey: .durationSeconds)
                usedCredits = (try? c.decode(FlexibleNumber.self, forKey: .usedCredits))?.value
                limitCredits = (try? c.decode(FlexibleNumber.self, forKey: .limitCredits))?.value
                remainingCredits = (try? c.decode(FlexibleNumber.self, forKey: .remainingCredits))?.value
                resetsAt = try? c.decode(String.self, forKey: .resetsAt)
            }
        }
        let workspaceId: String?
        let generatedAt: String?
        let eligible: Bool?
        let tier: String?
        let windows: [Window]?
    }

    private static func fetchOpenDesign() async throws -> Snapshot {
        guard let config = Credentials.openDesign() else {
            throw FetchError.missing("未找到 OpenDesign 控制台凭证")
        }

        let headers: [String: String]
        let bearer: String
        switch config.mode {
        case "bearer":
            headers = [:]
            bearer = config.credential
        default:
            headers = ["Cookie": config.credential]
            bearer = ""
        }

        var workspaceId = config.workspaceId
        if workspaceId == nil {
            let data = try await HTTP.get("https://amr-api.open-design.ai/api/v1/workspaces",
                                          bearer: bearer, headers: headers)
            let decoded = try? JSONDecoder().decode(OpenDesignWorkspaces.self, from: data)
            workspaceId = decoded?.items?.first?.workspaceId
        }
        guard let workspaceId else {
            throw FetchError.decode("OpenDesign 未返回可用工作区")
        }

        let url = "https://amr-api.open-design.ai/api/v1/workspaces/\(workspaceId)/billing/coding-plan-usage"
        let data = try await HTTP.get(url, bearer: bearer, headers: headers)
        guard let decoded = try? JSONDecoder().decode(OpenDesignCodingPlan.self, from: data) else {
            throw FetchError.decode("OpenDesign 返回格式异常")
        }

        // Fixed order: 5 小时 → 周. Missing windows are skipped, never replaced.
        let definitions: [(Int, String, String)] = [
            (18000, "five_hour", "5 小时"),
            (604800, "weekly", "周")
        ]
        var windows: [QuotaWindow] = []
        var limits: [Int: Double] = [:]
        for (duration, id, label) in definitions {
            guard let window = decoded.windows?.first(where: { $0.durationSeconds == duration }),
                  let limit = window.limitCredits, limit > 0,
                  let remaining = window.remainingCredits else { continue }
            windows.append(QuotaWindow(
                id: id,
                label: label,
                remaining: min(max(remaining / limit * 100, 0), 100),
                resetsAt: parseISO(window.resetsAt)
            ))
            limits[duration] = limit
        }
        guard let primary = windows.min(by: { $0.remaining < $1.remaining }) else {
            throw FetchError.decode("OpenDesign 未返回可用额度窗口")
        }

        var limitParts: [String] = []
        let fiveHourLimit = limits[18000]
        let weeklyLimit = limits[604800]
        if let fiveHourLimit { limitParts.append("5 小时上限 \(Formatters.credits(fiveHourLimit))") }
        if let weeklyLimit { limitParts.append("周上限 \(Formatters.credits(weeklyLimit))") }

        var line = limitParts.joined(separator: " · ")
        if let tier = decoded.tier, !tier.isEmpty {
            let capitalized = tier.prefix(1).uppercased() + tier.dropFirst()
            line = "\(capitalized) 档" + (line.isEmpty ? "" : " · \(line)")
        }
        let details = line.isEmpty ? [] : [line]

        return Snapshot(
            id: .opendesign,
            kind: .remote,
            remaining: primary.remaining,
            windows: windows,
            subtitle: "\(primary.label)窗口 · \(Formatters.resetCountdown(primary.resetsAt))",
            detailLines: details,
            local: nil,
            error: nil,
            isStale: false,
            updatedAt: Date()
        )
    }

    // MARK: - DeepSeek

    /// Response of platform.deepseek.com/api/v0/users/get_user_summary.
    /// Amounts arrive as decimal strings ("8.4209210200000000").
    private struct DeepSeekSummary: Decodable {
        struct Wallet: Decodable {
            let currency: String?
            /// Wallets carry "balance"; cost entries carry "amount".
            let balance: FlexibleNumber?
            let amount: FlexibleNumber?
        }
        struct Data_: Decodable {
            struct BizData: Decodable {
                let normal_wallets: [Wallet]?
                let bonus_wallets: [Wallet]?
                let total_costs: [Wallet]?
            }
            let biz_data: BizData?
        }
        let data: Data_?
    }

    /// DeepSeek account balance. The platform WAF rejects requests without a
    /// browser User-Agent, so the UA is set explicitly alongside the DSH grant.
    private static func fetchDeepSeek() async throws -> Snapshot {
        guard let token = Credentials.deepSeekToken() else {
            throw FetchError.missing("未找到 DeepSeek 平台凭证")
        }

        let url = "https://platform.deepseek.com/api/v0/users/get_user_summary"
        let headers = [
            "x-dsh-auth-token": token,
            "User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36"
        ]
        let data = try await HTTP.get(url, bearer: "", headers: headers)
        let decoded = try JSONDecoder().decode(DeepSeekSummary.self, from: data)
        guard let biz = decoded.data?.biz_data else {
            throw FetchError.decode("DeepSeek 未返回账户数据")
        }

        let wallets = (biz.normal_wallets ?? []) + (biz.bonus_wallets ?? [])
        guard !wallets.isEmpty else {
            throw FetchError.decode("DeepSeek 未返回钱包数据")
        }

        // One currency per account in practice; sum the balances of each currency.
        var balanceByCurrency: [String: Double] = [:]
        for wallet in wallets {
            let currency = wallet.currency ?? "CNY"
            balanceByCurrency[currency, default: 0] += wallet.balance?.value ?? 0
        }
        guard let (currency, balance) = balanceByCurrency.first else {
            throw FetchError.decode("DeepSeek 钱包数据为空")
        }

        // "first" on a dictionary is not deterministic when an account holds more
        // than one currency; prefer CNY, otherwise use the first sorted currency.
        let chosenCurrency = balanceByCurrency["CNY"] != nil
            ? "CNY"
            : balanceByCurrency.keys.sorted().first ?? currency
        let chosenBalance = balanceByCurrency[chosenCurrency] ?? balance
        let symbol = chosenCurrency == "CNY" ? "元" : chosenCurrency
        let amount = Formatters.amount(chosenBalance, currency: symbol)

        var details: [String] = []
        if let cost = biz.total_costs?.first, let value = cost.amount?.value ?? cost.balance?.value {
            details.append("累计消耗 \(Formatters.amount(value, currency: symbol))")
        }

        return Snapshot(
            id: .deepseek,
            kind: .remote,
            remaining: nil,
            windows: [],
            subtitle: "账户余额",
            detailLines: details,
            local: nil,
            error: nil,
            isStale: false,
            updatedAt: Date(),
            amountText: amount
        )
    }

    // MARK: - Local usage (GLM)

    private static func fetchLocalUsage(_ id: ProviderID, pattern: String) throws -> Snapshot {
        let dbPath = Credentials.file(".minimax/v2/sqlite/runtime-state.sqlite").path
        guard FileManager.default.fileExists(atPath: dbPath) else {
            throw FetchError.missing("本地用量数据库不存在")
        }

        let cutoff = Int64((Date().timeIntervalSince1970 - 7 * 86_400) * 1000)
        let recent = try LocalUsageDB.query(path: dbPath, pattern: pattern, since: cutoff)
        let total = try LocalUsageDB.query(path: dbPath, pattern: pattern, since: nil)

        var lines = [
            recent.calls > 0
                ? "近 7 天 \(recent.calls) 次调用 · \(Formatters.compactTokens(recent.totalTokens)) token"
                : "近 7 天无调用"
        ]
        if recent.calls == 0, total.calls > 0 {
            lines.append("累计 \(total.calls) 次 · \(Formatters.compactTokens(total.totalTokens)) token")
        }
        if recent.cacheReadTokens > 0, recent.calls > 0 {
            lines.append("含缓存读取 \(Formatters.compactTokens(recent.cacheReadTokens))")
        }
        lines.append(Formatters.lastCall(total.lastCall))

        return Snapshot(
            id: id,
            kind: .local,
            remaining: nil,
            windows: [],
            subtitle: "本地实测 · 非官方额度",
            detailLines: lines,
            local: recent,
            error: nil,
            isStale: false,
            updatedAt: Date()
        )
    }

    // MARK: - Helpers

    private static func parseISO(_ string: String?) -> Date? {
        guard let string else { return nil }
        let withFraction = ISO8601DateFormatter()
        withFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = withFraction.date(from: string) { return date }
        let plain = ISO8601DateFormatter()
        plain.formatOptions = [.withInternetDateTime]
        return plain.date(from: string)
    }
}

// MARK: - Local SQLite aggregation

enum LocalUsageDB {
    static func query(path: String, pattern: String, since: Int64?) throws -> LocalUsageStats {
        var handle: OpaquePointer?
        guard sqlite3_open_v2(path, &handle, SQLITE_OPEN_READONLY, nil) == SQLITE_OK, let handle else {
            defer { sqlite3_close(handle) }
            throw FetchError.other("无法打开本地用量数据库")
        }
        defer { sqlite3_close(handle) }

        var sql = """
        SELECT COUNT(*),
               COALESCE(SUM(input_tokens), 0),
               COALESCE(SUM(output_tokens), 0),
               COALESCE(SUM(cache_read_tokens), 0),
               MAX(ts)
        FROM local_runtime_token_usage
        WHERE lower(model) LIKE ?
        """
        if since != nil { sql += " AND ts >= ?" }

        var statement: OpaquePointer?
        guard sqlite3_prepare_v2(handle, sql, -1, &statement, nil) == SQLITE_OK, let statement else {
            throw FetchError.other("本地用量查询失败")
        }
        defer { sqlite3_finalize(statement) }

        sqlite3_bind_text(statement, 1, pattern, -1, unsafeBitCast(-1, to: sqlite3_destructor_type.self))
        if let since { sqlite3_bind_int64(statement, 2, since) }

        guard sqlite3_step(statement) == SQLITE_ROW else {
            throw FetchError.other("本地用量查询失败")
        }

        let calls = Int(sqlite3_column_int64(statement, 0))
        let input = Int(sqlite3_column_int64(statement, 1))
        let output = Int(sqlite3_column_int64(statement, 2))
        let cache = Int(sqlite3_column_int64(statement, 3))
        let maxTS = sqlite3_column_int64(statement, 4)

        return LocalUsageStats(
            calls: calls,
            inputTokens: input,
            outputTokens: output,
            cacheReadTokens: cache,
            lastCall: maxTS > 0 ? Date(timeIntervalSince1970: Double(maxTS) / 1000) : nil
        )
    }
}

// MARK: - HTTP

enum FetchError: Error {
    case missing(String)
    case http(Int, String)
    case decode(String)
    case network(String)
    case other(String)

    var message: String {
        switch self {
        case .missing(let text): return text
        case .http(let status, _):
            switch status {
            case 401: return "认证失败 (401)，凭据已失效"
            case 403: return "请求被拒绝 (403)"
            case 404: return "接口不存在 (404)"
            case 429: return "请求过于频繁 (429)"
            case 500...599: return "服务端错误 (\(status))"
            default: return "请求失败 (\(status))"
            }
        case .decode(let text): return text
        case .network: return "网络不可达"
        case .other(let text): return text
        }
    }
}

enum HTTP {
    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 20
        config.timeoutIntervalForResource = 30
        return URLSession(configuration: config)
    }()

    private static let userAgents = [
        "AIQuota/1.0 (Macintosh; arm64 macOS)",
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"
    ]

    static func get(_ urlString: String, bearer: String, headers: [String: String] = [:]) async throws -> Data {
        try await send(urlString, method: "GET", bearer: bearer, body: nil, headers: headers)
    }

    static func post(_ urlString: String, bearer: String, json: [String: Any]) async throws -> Data {
        let body = try JSONSerialization.data(withJSONObject: json)
        return try await send(urlString, method: "POST", bearer: bearer, body: body, headers: [:])
    }

    /// Form-encoded POST. The Kimi OAuth token endpoint only accepts
    /// `application/x-www-form-urlencoded`; a JSON body comes back as
    /// `unsupported_grant_type`.
    static func postForm(_ urlString: String, fields: [String: String]) async throws -> Data {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        let body = fields
            .map { key, value in
                let encoded = value.addingPercentEncoding(withAllowedCharacters: allowed) ?? value
                return "\(key)=\(encoded)"
            }
            .joined(separator: "&")
            .data(using: .utf8)
        return try await send(
            urlString,
            method: "POST",
            bearer: "",
            body: body,
            headers: ["Content-Type": "application/x-www-form-urlencoded"]
        )
    }

    private static func send(
        _ urlString: String,
        method: String,
        bearer: String,
        body: Data?,
        headers: [String: String]
    ) async throws -> Data {
        guard let url = URL(string: urlString) else { throw FetchError.other("无效接口地址") }

        var lastError: FetchError = .network("网络不可达")
        for userAgent in userAgents {
            var request = URLRequest(url: url)
            request.httpMethod = method
            request.timeoutInterval = 20
            // Cookie-authenticated endpoints skip this header; only set it when a token exists.
            if !bearer.isEmpty {
                request.setValue("Bearer \(bearer)", forHTTPHeaderField: "Authorization")
            }
            request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
            // Custom headers (e.g. X-Group-Id) may override the defaults below.
            for (field, value) in headers { request.setValue(value, forHTTPHeaderField: field) }
            if headers["Accept"] == nil {
                request.setValue("application/json", forHTTPHeaderField: "Accept")
            }
            if body != nil {
                request.httpBody = body
                // A caller-provided Content-Type (e.g. form-encoded) wins over JSON.
                if headers["Content-Type"] == nil {
                    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
                }
            }

            do {
                let (data, response) = try await session.data(for: request)
                guard let http = response as? HTTPURLResponse else {
                    throw FetchError.network("无 HTTP 响应")
                }
                if (200...299).contains(http.statusCode) { return data }
                let snippet = String(data: data.prefix(160), encoding: .utf8) ?? ""
                let error = FetchError.http(http.statusCode, snippet)
                // A 403 is often an edge/WAF rejection; retry once with the alternate UA.
                if http.statusCode == 403 {
                    lastError = error
                    continue
                }
                throw error
            } catch let error as FetchError {
                if case .http(403, _) = error { lastError = error; continue }
                throw error
            } catch {
                lastError = .network(error.localizedDescription)
                continue
            }
        }
        throw lastError
    }
}
