import Foundation
import CryptoKit

// Port of windows/src/wbauth.rs + fetch_workbuddy (windows/src/fetch.rs).
// Reads the local WorkBuddy login file (~/.workbuddy/auth/workbuddy-desktop.info),
// decrypts the at-rest AES-256-GCM accessToken in memory (never logged or persisted),
// and queries the billing resource summary for remaining credits.
enum WorkBuddyProvider {
    // WorkBuddy build-time at-rest secret key (public constant embedded in the app bundle).
    private static let atRestSecretKey = "Sik9U5aXhCdwTVEwsEySDOmDoB9r9ntFxHF1fst9LQI="

    private struct WBAuth {
        let token: String
        let uid: String
        let domain: String
    }

    private static func authFileURL() -> URL? {
        if let override = ProcessInfo.processInfo.environment["WORKBUDDY_AUTH_FILE"], !override.isEmpty {
            return URL(fileURLWithPath: override)
        }
        return URL(fileURLWithPath: NSHomeDirectory())
            .appendingPathComponent(".workbuddy/auth/workbuddy-desktop.info")
    }

    // Length-prefixed AAD field: 4-byte big-endian length + UTF-8 bytes.
    private static func lp(_ s: String) -> Data {
        let bytes = Data(s.utf8)
        var len = UInt32(bytes.count).bigEndian
        var out = Data(bytes: &len, count: 4)
        out.append(bytes)
        return out
    }

    // sym-v1 / field framing AAD (matches WorkBuddy credential-protection).
    private static func aadField(keyId: String) -> Data {
        var a = Data("WB-AAD\0".utf8)
        a.append(1)
        a.append(lp("WBEV1"))
        a.append(lp("sym-v1"))
        var suite = UInt32(1).bigEndian
        a.append(Data(bytes: &suite, count: 4))
        a.append(lp(keyId))
        a.append(contentsOf: [2, 0, 0])
        return a
    }

    private static func decryptField(_ v: Any?, key: SymmetricKey) -> String? {
        guard let obj = v as? [String: Any],
              (obj["$wbEncrypted"] as? NSNumber)?.intValue == 1,
              let envelope = obj["envelope"] as? String,
              let raw = Data(base64Encoded: envelope),
              let env = try? JSONSerialization.jsonObject(with: raw) as? [String: Any],
              let keyId = env["keyId"] as? String,
              let nonceB64 = env["nonce"] as? String,
              let nonce = Data(base64Encoded: nonceB64), nonce.count == 12,
              let ctB64 = env["ciphertext"] as? String,
              let ct = Data(base64Encoded: ctB64),
              let tagB64 = env["authTag"] as? String,
              let tag = Data(base64Encoded: tagB64)
        else { return nil }
        guard let box = try? AES.GCM.SealedBox(nonce: AES.GCM.Nonce(data: nonce), ciphertext: ct, tag: tag),
              let plain = try? AES.GCM.open(box, using: key, authenticating: aadField(keyId: keyId))
        else { return nil }
        return String(data: plain, encoding: .utf8)
    }

    private static func loadAuth() throws -> WBAuth {
        guard let url = authFileURL(),
              let raw = try? Data(contentsOf: url),
              let root = try? JSONSerialization.jsonObject(with: raw) as? [String: Any]
        else { throw NSError(domain: "WorkBuddy", code: 1, userInfo: [NSLocalizedDescriptionKey: "读取 WorkBuddy 登录信息失败"]) }
        let key = SymmetricKey(data: Data(SHA256.hash(data: Data(atRestSecretKey.utf8))))
        let auth = root["auth"] as? [String: Any]
        guard let token = decryptField(auth?["accessToken"], key: key) else {
            throw NSError(domain: "WorkBuddy", code: 2, userInfo: [NSLocalizedDescriptionKey: "WorkBuddy 令牌解密失败（版本密钥可能已更换）"])
        }
        let uid = (root["account"] as? [String: Any])?["uid"] as? String ?? ""
        guard !uid.isEmpty else {
            throw NSError(domain: "WorkBuddy", code: 3, userInfo: [NSLocalizedDescriptionKey: "WorkBuddy 账号信息缺失（未登录？）"])
        }
        let domainRaw = auth?["domain"] as? String ?? ""
        let domain = domainRaw.isEmpty ? "www.workbuddy.cn" : domainRaw
        return WBAuth(token: token, uid: uid, domain: domain)
    }

    static func fetch() async -> WidgetSubscription? {
        guard let authURL = authFileURL(),
              FileManager.default.fileExists(atPath: authURL.path) else {
            return nil // WorkBuddy not installed / never logged in on this Mac
        }
        do {
            let auth = try loadAuth()
            guard let url = URL(string: "https://\(auth.domain)/billing/meter/get-user-resource-summary") else {
                throw NSError(domain: "WorkBuddy", code: 4, userInfo: [NSLocalizedDescriptionKey: "接口地址无效"])
            }
            var req = URLRequest(url: url, timeoutInterval: 20)
            req.httpMethod = "POST"
            req.httpBody = Data("{}".utf8)
            req.setValue("Bearer \(auth.token)", forHTTPHeaderField: "authorization")
            req.setValue(auth.uid, forHTTPHeaderField: "x-user-id")
            req.setValue(auth.domain, forHTTPHeaderField: "x-domain")
            req.setValue("WorkBuddy/Desktop", forHTTPHeaderField: "user-agent")
            req.setValue("zh", forHTTPHeaderField: "accept-language")
            req.setValue("application/json", forHTTPHeaderField: "content-type")

            let (data, resp) = try await URLSession.shared.data(for: req)
            let status = (resp as? HTTPURLResponse)?.statusCode ?? 0
            guard status == 200 else {
                throw NSError(domain: "WorkBuddy", code: status, userInfo: [NSLocalizedDescriptionKey: "积分接口返回 HTTP \(status)"])
            }
            let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
            guard let body = root?["data"] as? [String: Any] else {
                throw NSError(domain: "WorkBuddy", code: 5, userInfo: [NSLocalizedDescriptionKey: "积分接口无有效数据"])
            }
            let remain: Double?
            if let d = body["TotalCredits"] as? Double { remain = d }
            else if let n = body["TotalCredits"] as? NSNumber { remain = n.doubleValue }
            else if let s = body["TotalCredits"] as? String { remain = Double(s) }
            else { remain = nil }
            guard let remain, remain >= 0 else {
                throw NSError(domain: "WorkBuddy", code: 6, userInfo: [NSLocalizedDescriptionKey: "积分接口未返回剩余积分"])
            }

            // Only remaining credits; no redundant plan/total note line (09b4b07).
            let rounded = (remain).rounded()
            let creditsStr = formatThousands(Int64(rounded))
            return WidgetSubscription(
                id: "workbuddy",
                title: "WorkBuddy",
                icon: "workbuddy",
                tag: "",
                ok: true,
                error: nil,
                windows: [],
                amountText: "积分 \(creditsStr)",
                balanceNote: nil,
                notes: []
            )
        } catch {
            let msg = (error as NSError).userInfo[NSLocalizedDescriptionKey] as? String ?? error.localizedDescription
            return WidgetSubscription(
                id: "workbuddy",
                title: "WorkBuddy",
                icon: "workbuddy",
                tag: "",
                ok: false,
                error: msg,
                windows: [],
                amountText: nil,
                balanceNote: nil,
                notes: []
            )
        }
    }

    private static func formatThousands(_ value: Int64) -> String {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.groupingSeparator = ","
        f.maximumFractionDigits = 0
        return f.string(from: NSNumber(value: value)) ?? "\(value)"
    }
}
