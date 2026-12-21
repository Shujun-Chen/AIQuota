import Foundation

/// Reads credentials at runtime from local files. No secrets live in source.
enum Credentials {
    /// Name of the Kimi custom provider block in ~/.minimax/config.yaml.
    ///
    /// Resolution order: environment override `AIQUOTA_KIMI_PROVIDER` -> the first
    /// `custom_provider` block whose display `name` mentions Kimi -> "provider-kimi".
    static var kimiProviderSlug: String {
        let override = ProcessInfo.processInfo.environment["AIQUOTA_KIMI_PROVIDER"] ?? ""
        if !override.isEmpty { return override }
        if let text = try? String(contentsOf: file(".minimax/config.yaml"), encoding: .utf8) {
            var inCustom = false
            var customIndent = 0
            // Indent of the direct children of custom_provider, detected from the
            // first child key so the scan works for any indentation width.
            var childIndent: Int?
            var currentSlug: String?
            for rawLine in text.components(separatedBy: .newlines) {
                let line = rawLine.trimmingCharacters(in: .whitespaces)
                guard !line.isEmpty, !line.hasPrefix("#") else { continue }
                let indent = rawLine.prefix(while: { $0 == " " }).count
                if !inCustom {
                    if line == "custom_provider:" { inCustom = true; customIndent = indent }
                    continue
                }
                if indent <= customIndent { break }
                if line.hasSuffix(":") {
                    if childIndent == nil { childIndent = indent }
                    if indent == childIndent { currentSlug = String(line.dropLast()) }
                } else if line.hasPrefix("name:"), let slug = currentSlug,
                          let child = childIndent, indent > child {
                    if line.lowercased().contains("kimi") { return slug }
                }
            }
        }
        return "provider-kimi"
    }
    static let home = FileManager.default.homeDirectoryForCurrentUser

    static func file(_ relativePath: String) -> URL {
        home.appendingPathComponent(relativePath)
    }

    /// `custom_provider.<provider>.options.apiKey` from ~/.minimax/config.yaml.
    static func apiKey(provider: String) -> String? {
        let url = file(".minimax/config.yaml")
        guard let text = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        return yamlValue(text, path: ["custom_provider", provider, "options", "apiKey"])
    }

    /// Minimal indentation-based YAML lookup for the subset used by this config.
    static func yamlValue(_ text: String, path: [String]) -> String? {
        var stack: [(indent: Int, key: String)] = []

        for rawLine in text.components(separatedBy: .newlines) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty, !line.hasPrefix("#"), !line.hasPrefix("-") else { continue }
            guard let colon = line.firstIndex(of: ":") else { continue }

            let indent = rawLine.prefix(while: { $0 == " " }).count
            let key = String(line[..<colon]).trimmingCharacters(in: .whitespaces)
            let value = String(line[line.index(after: colon)...]).trimmingCharacters(in: .whitespaces)

            while let last = stack.last, indent <= last.indent {
                stack.removeLast()
            }
            stack.append((indent, key))

            if stack.map(\.key) == path {
                guard !value.isEmpty else { return nil }
                return value.trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
            }
        }
        return nil
    }

    /// Long-lived OAuth access token for the MiniMax MCode subscription.
    static func miniMaxToken() -> String? {
        let url = file(".minimax/auth/prod/cn/mcode-public/auth.json")
        guard
            let data = try? Data(contentsOf: url),
            let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let records = root["records"] as? [String: Any]
        else { return nil }

        for value in records.values {
            if let record = value as? [String: Any], let token = record["accessToken"] as? String {
                return token
            }
        }
        return nil
    }

    /// OpenDesign console config: full cookie credential, optional workspace id, auth mode.
    /// Returns nil when the file is unreadable or the credential is empty; the caller
    /// turns that into a missing-credential error.
    static func openDesign() -> (credential: String, workspaceId: String?, mode: String)? {
        let url = file(".minimax/aiQuota/opendesign.json")
        guard
            let data = try? Data(contentsOf: url),
            let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let credential = root["credential"] as? String, !credential.isEmpty
        else { return nil }

        let workspaceId = (root["workspaceId"] as? String).flatMap { $0.isEmpty ? nil : $0 }
        let mode = (root["mode"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? "cookie"
        return (credential, workspaceId, mode)
    }

    /// One entry of a custom provider's `apiKeys` list.
    struct KimiKeyEntry {
        let id: String
        let name: String?
        let key: String
    }

    /// Parses `custom_provider.<provider>.options.apiKeys` from ~/.minimax/config.yaml.
    ///
    /// The scalar-path reader above only resolves one value, so the list is scanned
    /// line by line: a `- ` item starts a new entry, the indented `id` / `name` /
    /// `key` lines below it fill that entry. Entries without an id or a key are dropped.
    static func providerAPIKeys(provider: String) -> [KimiKeyEntry] {
        let url = file(".minimax/config.yaml")
        guard let text = try? String(contentsOf: url, encoding: .utf8) else { return [] }

        var entries: [KimiKeyEntry] = []
        var inProvider = false
        var providerIndent = 0
        var inList = false
        var listIndent = 0
        var currentID: String?
        var currentName: String?
        var currentKey: String?

        func flush() {
            if let id = currentID, let key = currentKey {
                entries.append(KimiKeyEntry(id: id, name: currentName, key: key))
            }
            currentID = nil
            currentName = nil
            currentKey = nil
        }

        for rawLine in text.components(separatedBy: .newlines) {
            let line = rawLine.trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty, !line.hasPrefix("#") else { continue }
            let indent = rawLine.prefix(while: { $0 == " " }).count

            if !inProvider {
                guard line == "\(provider):" else { continue }
                inProvider = true
                providerIndent = indent
                continue
            }
            // Dedent back to the provider's own level ends this provider block.
            if indent <= providerIndent && !line.hasPrefix("- ") { break }

            if line.hasPrefix("apiKeys:") {
                inList = true
                listIndent = indent
                continue
            }
            guard inList else { continue }

            if line.hasPrefix("- ") {
                flush()
                let rest = String(line.dropFirst(2)).trimmingCharacters(in: .whitespaces)
                if let value = scalarValue(rest, key: "id") { currentID = value }
                continue
            }
            // Left the list (another key under options:) — stop collecting.
            if indent <= listIndent {
                inList = false
                continue
            }
            if let value = scalarValue(line, key: "id") {
                currentID = value
            } else if let value = scalarValue(line, key: "name") {
                currentName = value
            } else if let value = scalarValue(line, key: "key") {
                currentKey = value
            }
        }
        flush()
        return entries
    }

    /// Reads one `key: value` scalar off a config line, stripping surrounding quotes.
    private static func scalarValue(_ line: String, key: String) -> String? {
        guard line.hasPrefix(key + ":") else { return nil }
        let value = line.dropFirst(key.count + 1).trimmingCharacters(in: .whitespaces)
        guard !value.isEmpty else { return nil }
        return value.trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
    }

    /// Optional override that picks which Kimi key the quota report should use.
    /// File: ~/.minimax/aiQuota/kimi.json, content `{"apiKeyId": "<key-id>"}`.
    static func kimiSelectedKeyId() -> String? {
        guard let data = try? Data(contentsOf: file(".minimax/aiQuota/kimi.json")),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let id = root["apiKeyId"] as? String
        else { return nil }
        let trimmed = id.trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? nil : trimmed
    }

    /// Display names for Kimi accounts, keyed by the logged-in account's user_id.
    /// Same file as `kimiSelectedKeyId`: `{"labels": {"<user_id>": "<name>"}}`.
    static func kimiAccountLabels() -> [String: String] {
        guard let data = try? Data(contentsOf: file(".minimax/aiQuota/kimi.json")),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let labels = root["labels"] as? [String: String]
        else { return [:] }
        return labels
    }

    /// The Kimi API key path, used when the logged-in session cannot be used.
    ///
    /// Priority: the id named in ~/.minimax/aiQuota/kimi.json (if that id exists in the
    /// provider's apiKeys list) → the provider's primary `options.apiKey` → the
    /// short-lived OAuth token as last resort.
    static func kimiAPIKeyCredential() -> (key: String, name: String?)? {
        let entries = providerAPIKeys(provider: kimiProviderSlug)
        if let selectedId = kimiSelectedKeyId(),
           let hit = entries.first(where: { $0.id == selectedId }) {
            return (hit.key, hit.name)
        }
        if let primary = apiKey(provider: kimiProviderSlug), !primary.isEmpty {
            return (primary, entries.first(where: { $0.key == primary })?.name)
        }
        if let fallback = kimiFallbackToken(), !fallback.isEmpty {
            return (fallback, nil)
        }
        return nil
    }

    /// The Kimi Code desktop login state.
    ///
    /// The access token lives 15 minutes; the desktop app refreshes and rewrites the
    /// file itself every ~15 minutes, so the refresh token in it stays usable.
    struct KimiOAuth {
        let accessToken: String?
        let refreshToken: String?
        let clientId: String?
        let userId: String?
        let expiresAt: Date?
    }

    static func kimiOAuthCredentials() -> KimiOAuth? {
        let url = file(".kimi-code/credentials/kimi-code.json")
        guard let data = try? Data(contentsOf: url),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }

        let accessToken = root["access_token"] as? String
        let refreshToken = root["refresh_token"] as? String
        let expiresAt = (root["expires_at"] as? NSNumber).map { Date(timeIntervalSince1970: $0.doubleValue) }
        let claims = accessToken.flatMap { jwtPayload($0) }
        return KimiOAuth(
            accessToken: accessToken,
            refreshToken: refreshToken,
            clientId: claims?["client_id"] as? String,
            userId: claims?["user_id"] as? String,
            expiresAt: expiresAt
        )
    }

    /// Decodes the payload of a JWT (the middle segment) without verifying it.
    static func jwtPayload(_ token: String) -> [String: Any]? {
        let segments = token.split(separator: ".", omittingEmptySubsequences: false)
        guard segments.count == 3 else { return nil }
        var payload = String(segments[1])
        payload += String(repeating: "=", count: (4 - payload.count % 4) % 4)
        let base64 = payload
            .replacingOccurrences(of: "-", with: "+")
            .replacingOccurrences(of: "_", with: "/")
        guard let data = Data(base64Encoded: base64) else { return nil }
        return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    }

    /// Short-lived fallback token (15 minute JWT). Used only when the config key is missing.
    static func kimiFallbackToken() -> String? {
        let url = file(".kimi-code/credentials/kimi-code.json")
        guard
            let data = try? Data(contentsOf: url),
            let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let token = root["access_token"] as? String
        else { return nil }
        return token
    }

    /// DeepSeek platform grant token, read from the DSH credential file.
    ///
    /// The token is issued for platform.deepseek.com and is sent as the
    /// `x-dsh-auth-token` header (not as a bearer token). It rotates with the
    /// DSH login, so it is re-read on every fetch instead of being cached.
    static func deepSeekToken() -> String? {
        let url = file(".dsh/.credentials.yaml")
        guard let text = try? String(contentsOf: url, encoding: .utf8) else { return nil }

        let lines = text.components(separatedBy: .newlines)
        guard let start = lines.firstIndex(where: { $0.contains("deepseek-account-platform/default:") }) else {
            return nil
        }

        func indent(of line: String) -> Int {
            line.prefix(while: { $0 == " " }).count
        }
        let recordIndent = indent(of: lines[start])

        for line in lines[(start + 1)...] {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.isEmpty { continue }
            if indent(of: line) <= recordIndent { break }
            if trimmed.hasPrefix("token:") {
                let value = trimmed.dropFirst("token:".count).trimmingCharacters(in: .whitespaces)
                return value.isEmpty ? nil : value
            }
        }
        return nil
    }
}
