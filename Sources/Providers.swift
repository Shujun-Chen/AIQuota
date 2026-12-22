import Foundation

/// Decodes a JSON value that may arrive either as a number or as a numeric string.
fileprivate struct FlexibleNumber: Decodable {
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

/// All network access and credential lookup for the four displayed providers.
enum Providers {
    // MARK: - Entry point

    static func fetch(_ id: ProviderID) async -> Result<Snapshot, FetchError> {
        do {
            let snapshot: Snapshot
            switch id {
            case .opencode: snapshot = try await fetchOpenCode()
            case .kimi: snapshot = try await fetchKimi()
            case .minimax: snapshot = try await fetchMiniMax()
            case .deepseek: snapshot = try await fetchDeepSeek()
            }
            return .success(snapshot)
        } catch let error as FetchError {
            return .failure(error)
        } catch is CancellationError {
            return .failure(.network("已取消"))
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
                resetsAt: Formatters.parseISO(window.resetsAt)
            ))
        }
        guard let primary = windows.min(by: { $0.remaining < $1.remaining }) else {
            throw FetchError.decode("OpenCode 未返回可用额度窗口")
        }

        let windowWord = primary.label == "月" ? "月度窗口" : "\(primary.label)窗口"
        let subtitle = "\(windowWord) · \(Formatters.resetCountdown(primary.resetsAt))"

        return Snapshot(
            id: .opencode,
            remaining: primary.remaining,
            windows: windows,
            subtitle: subtitle,
            detailLines: [],
            error: nil,
            isStale: false,
            updatedAt: Date(),
            amountText: nil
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
        struct UsageWindow: Decodable {
            let usedRatio: Double?
            let resetTime: String?

            enum CodingKeys: String, CodingKey {
                case usedRatio = "used_ratio"
                case resetTime = "reset_time"
            }

            var remaining: Double? {
                guard let usedRatio else { return nil }
                return min(max(100 - usedRatio * 100, 0), 100)
            }

            var resetsAt: Date? { Formatters.parseISO(resetTime) }
        }
        struct WalletUsages: Decodable {
            let limit5h: UsageWindow?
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

    /// Access token of the currently logged-in Kimi Code account. The stored access
    /// token lives 15 minutes; the desktop app refreshes the credential file itself,
    /// and the OAuth refresh token is used when the access token has expired.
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
        if let token = await kimiOAuthAccessToken(),
           let snapshot = try? await fetchKimiSnapshot(bearer: token, accountName: kimiAccountName(for: token)) {
            return snapshot
        }
        guard let credential = Credentials.kimiAPIKeyCredential() else {
            throw FetchError.missing("未找到 Kimi 凭证")
        }
        return try await fetchKimiSnapshot(bearer: credential.key, accountName: credential.name)
    }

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
            remaining: primary.remaining,
            windows: windows,
            subtitle: "\(primary.label)窗口 · \(Formatters.resetCountdown(primary.resetsAt))",
            detailLines: accountName.map { ["账号 \($0)"] } ?? [],
            error: nil,
            isStale: false,
            updatedAt: Date(),
            amountText: nil
        )
    }

    private static func buildKimiWindows(_ decoded: KimiResponse) -> [QuotaWindow]? {
        var windows: [QuotaWindow] = []
        if let usages = decoded.walletUsages {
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
                    resetsAt: Formatters.parseISO(detail.resetTime)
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
            let free_remaining_amount: String?
            let purchased_remaining_amount: String?
        }
        let has_token_plan: Bool?
        let op_credit_summary: Summary?
        let token_plan_tier: String?
        let token_plan_expires_at: Int64?
        let op_group_id: String?
    }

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
        }
        let details: [Item]?
    }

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

    private static func fetchMiniMaxCredits(token: String) async -> MiniMaxCredits? {
        do {
            let data = try await HTTP.get(
                "https://agent.minimax.cn/minimax-cloud/api/v1/credit/details?page=1&page_size=100",
                bearer: token
            )
            return try? JSONDecoder().decode(MiniMaxCredits.self, from: data)
        } catch {
            return nil
        }
    }

    private static func fetchMiniMax() async throws -> Snapshot {
        guard let token = Credentials.miniMaxToken() else {
            throw FetchError.missing("未找到 MiniMax 凭证")
        }

        async let creditsFetch = fetchMiniMaxCredits(token: token)

        var membership: MiniMaxMembership?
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
        } catch {
            firstError = .network("网络不可达")
        }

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

        let credits = await creditsFetch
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
            .min { $0.0 < $1.0 }

        var windows: [QuotaWindow] = subscriptionWindows
        if let percent {
            windows.append(QuotaWindow(
                id: "pool",
                label: "积分",
                remaining: percent,
                resetsAt: upcoming?.0,
                displayText: Formatters.credits(total)
            ))
        }

        // Detail lines only carry info not already shown in the window rows above.
        var details: [String] = []
        if membership?.has_token_plan == true, let tier = membership?.token_plan_tier, !tier.isEmpty {
            var line = "\(tier) 套餐"
            if let ms = membership?.token_plan_expires_at {
                line += " · \(Formatters.shortDate(Date(timeIntervalSince1970: Double(ms) / 1000)))到期"
            }
            details.append(line)
        }
        if free > 0, purchased > 0 {
            details.append("赠送 \(Formatters.credits(free)) · 付费 \(Formatters.credits(purchased))")
        }
        if let upcoming, !subscriptionWindows.isEmpty {
            details.append("积分到期 \(Formatters.shortDate(upcoming.0))（\(Formatters.credits(upcoming.1))）")
        }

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
            remaining: primary?.remaining,
            windows: windows,
            subtitle: subtitle,
            detailLines: details,
            error: nil,
            isStale: false,
            updatedAt: Date(),
            amountText: nil
        )
    }

    // MARK: - DeepSeek

    private struct DeepSeekSummary: Decodable {
        struct Wallet: Decodable {
            let currency: String?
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

    private static func fetchDeepSeek() async throws -> Snapshot {
        guard let token = Credentials.deepSeekToken() else {
            throw FetchError.missing("未找到 DeepSeek 平台凭证")
        }

        let headers = [
            "x-dsh-auth-token": token,
            "User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36"
        ]
        let data = try await HTTP.get(
            "https://platform.deepseek.com/api/v0/users/get_user_summary",
            bearer: "",
            headers: headers
        )
        let decoded = try JSONDecoder().decode(DeepSeekSummary.self, from: data)
        guard let biz = decoded.data?.biz_data else {
            throw FetchError.decode("DeepSeek 未返回账户数据")
        }

        let wallets = (biz.normal_wallets ?? []) + (biz.bonus_wallets ?? [])
        guard !wallets.isEmpty else {
            throw FetchError.decode("DeepSeek 未返回钱包数据")
        }

        var balanceByCurrency: [String: Double] = [:]
        for wallet in wallets {
            let currency = wallet.currency ?? "CNY"
            balanceByCurrency[currency, default: 0] += wallet.balance?.value ?? 0
        }
        guard !balanceByCurrency.isEmpty else {
            throw FetchError.decode("DeepSeek 钱包数据为空")
        }

        // Prefer CNY when present; otherwise pick deterministically.
        let currency = balanceByCurrency["CNY"] != nil
            ? "CNY"
            : balanceByCurrency.keys.sorted().first!
        let balance = balanceByCurrency[currency] ?? 0
        let symbol = currency == "CNY" ? "元" : currency
        let amount = Formatters.amount(balance, currency: symbol)

        var details: [String] = []
        if let cost = biz.total_costs?.first, let value = cost.amount?.value ?? cost.balance?.value {
            details.append("累计消耗 \(Formatters.amount(value, currency: symbol))")
        }

        return Snapshot(
            id: .deepseek,
            remaining: nil,
            windows: [],
            subtitle: "账户余额",
            detailLines: details,
            error: nil,
            isStale: false,
            updatedAt: Date(),
            amountText: amount
        )
    }
}

// MARK: - Errors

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
        case .network(let text): return text
        case .other(let text): return text
        }
    }
}

// MARK: - HTTP

enum HTTP {
    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        // No response or cookie caches: a resident menu bar app gains nothing from
        // caching quota JSON and avoids holding responses in memory between refreshes.
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.httpShouldSetCookies = false
        config.httpMaximumConnectionsPerHost = 6
        config.timeoutIntervalForRequest = 15
        config.timeoutIntervalForResource = 25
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
        for (index, userAgent) in userAgents.enumerated() {
            try Task.checkCancellation()

            var request = URLRequest(url: url)
            request.httpMethod = method
            request.timeoutInterval = 15
            request.cachePolicy = .reloadIgnoringLocalCacheData
            if !bearer.isEmpty {
                request.setValue("Bearer \(bearer)", forHTTPHeaderField: "Authorization")
            }
            request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
            for (field, value) in headers { request.setValue(value, forHTTPHeaderField: field) }
            if headers["Accept"] == nil {
                request.setValue("application/json", forHTTPHeaderField: "Accept")
            }
            if let body {
                request.httpBody = body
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
                // Only an edge/WAF 403 warrants retrying with the browser User-Agent.
                // Timeouts and offline errors fail fast instead of doubling the wait.
                if http.statusCode == 403, index + 1 < userAgents.count {
                    lastError = error
                    continue
                }
                throw error
            } catch is CancellationError {
                throw CancellationError()
            } catch let error as FetchError {
                throw error
            } catch let urlError as URLError where urlError.code == .cancelled {
                throw CancellationError()
            } catch let urlError as URLError where urlError.code == .timedOut {
                throw FetchError.network("请求超时")
            } catch {
                throw FetchError.network("网络不可达")
            }
        }
        throw lastError
    }
}
