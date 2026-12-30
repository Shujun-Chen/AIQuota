//! WorkBuddy（腾讯 AI IDE）本地登录凭据的读取与解密。
//!
//! 凭据文件：`%USERPROFILE%\.workbuddy\auth\workbuddy-desktop.info`
//!
//! 其中 accessToken / refreshToken 等字段用 WorkBuddy 自研的 at-rest 加密
//! （sym-v1：AES-256-GCM + 自定义 AAD）保护。保护密钥由**构建期常量**
//! `atRestSecretKey` 派生：`sha256(常量字符串)`。常量随 WorkBuddy 版本可能变化，
//! 解不开时返回明确的中文错误（提示版本可能已换密钥），不做任何降级猜测。
//!
//! 解出来的令牌只在内存里用一次（请求积分接口），不落盘、不写日志。

use crate::aesgcm::gcm_open;
use crate::sha256::sha256;
use base64::Engine;
use serde_json::Value;
use std::path::PathBuf;

/// WorkBuddy 构建期 at-rest 密钥（应用包内固化的公开常量）。
const AT_REST_SECRET_KEY: &str = "Sik9U5aXhCdwTVEwsEySDOmDoB9r9ntFxHF1fst9LQI=";

/// WorkBuddy 账号会话（只保留用得上的字段）。
pub struct WbAuth {
    pub token: String,
    pub uid: String,
    pub domain: String,
}

fn auth_file_path(section: &Value) -> Option<PathBuf> {
    if let Some(p) = section
        .get("authFile")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var("USERPROFILE").ok()?;
    Some(
        PathBuf::from(home)
            .join(".workbuddy")
            .join("auth")
            .join("workbuddy-desktop.info"),
    )
}

fn b64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

/// AAD 的长度前缀字段：4 字节大端长度 + UTF-8 字节。
fn lp(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut v = (b.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(b);
    v
}

/// sym-v1 / field framing 的 AAD（与 WorkBuddy credential-protection 一致）。
///
/// 结构：`WB-AAD\0` | 0x01 | len("WBEV1") | len("sym-v1") | suite | len(keyId)
///      | framing 标记(2=field) | 无 sequence | final 未定义
pub fn aad_field(key_id: &str) -> Vec<u8> {
    let mut a = Vec::new();
    a.extend_from_slice(b"WB-AAD\0");
    a.push(1);
    a.extend_from_slice(&lp("WBEV1"));
    a.extend_from_slice(&lp("sym-v1"));
    a.extend_from_slice(&1u32.to_be_bytes());
    a.extend_from_slice(&lp(key_id));
    a.push(2);
    a.push(0);
    a.push(0);
    a
}

/// 解开一个 `{"$wbEncrypted":1,"envelope":"..."}` 字段。
fn decrypt_field(v: &Value, protector: &[u8; 32]) -> Option<String> {
    if v.get("$wbEncrypted").and_then(|x| x.as_i64()) != Some(1) {
        return None;
    }
    let envelope = v.get("envelope").and_then(|x| x.as_str())?;
    let raw = b64(envelope)?;
    let env: Value = serde_json::from_slice(&raw).ok()?;
    let key_id = env.get("keyId").and_then(|x| x.as_str())?;
    let nonce = b64(env.get("nonce").and_then(|x| x.as_str())?)?;
    if nonce.len() != 12 {
        return None;
    }
    let mut buf = b64(env.get("ciphertext").and_then(|x| x.as_str())?)?;
    buf.extend_from_slice(&b64(env.get("authTag").and_then(|x| x.as_str())?)?);
    let plain = gcm_open(protector, &nonce, &aad_field(key_id), &buf)?;
    String::from_utf8(plain).ok()
}

/// 读取并解密 WorkBuddy 登录态。
pub fn load(section: &Value) -> Result<WbAuth, String> {
    let path = auth_file_path(section).ok_or("未找到 WorkBuddy 用户目录")?;
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取 WorkBuddy 登录信息失败：{}", e))?;
    let root: Value =
        serde_json::from_str(&raw).map_err(|e| format!("解析 WorkBuddy 登录信息失败：{}", e))?;

    let protector = sha256(AT_REST_SECRET_KEY.as_bytes());
    let token = root
        .pointer("/auth/accessToken")
        .and_then(|v| decrypt_field(v, &protector))
        .ok_or("WorkBuddy 登录令牌解密失败（WorkBuddy 版本可能已更换密钥）")?;
    let uid = root
        .pointer("/account/uid")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let domain = root
        .pointer("/auth/domain")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("www.workbuddy.cn")
        .to_string();
    if uid.is_empty() {
        return Err("WorkBuddy 账号信息缺失（未登录？）".into());
    }
    Ok(WbAuth { token, uid, domain })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aad_matches_reference_bytes() {
        let aad = aad_field("9127dea1b44020a7");
        let hex: String = aad.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(
            hex,
            "57422d41414400010000000557424556310000000673796d2d7631000000010000001039313237646561316234343032306137020000"
        );
    }

    #[test]
    fn protector_key_id_is_stable() {
        let key = sha256(AT_REST_SECRET_KEY.as_bytes());
        let id: String = key.iter().map(|b| format!("{:02x}", b)).collect();
        // sha256(sha256(atRestSecretKey)) 的前 16 个十六进制字符
        let id2 = sha256(&key);
        let hex: String = id2.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(&hex[..16], "9127dea1b44020a7");
        assert_eq!(id.len(), 64);
    }
}
