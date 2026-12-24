//! 配置读写：读取 config.json、解密凭据、必要时加密写回。
//!
//! 与 Python 版 usage_widget.py 行为一致：
//!   - 磁盘上只保存密文（"dpapi:v1:" + base64）
//!   - 读到明文敏感字段时，在内存加密并原子写回
//!   - 任何以 "dpapi:" 开头的值都必须能解密成功，否则拒绝加载

use crate::dpapi::{decode_secret, encode_secret, ConfigSecurityError, DPAPI_PREFIX};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub const SENSITIVE_KEYS: [&str; 5] = ["apiKey", "accessToken", "refreshToken", "cookie", "controlKey"];
pub const DEFAULT_REFRESH_MS: u64 = 60_000;
pub const REFRESH_MS_MIN: u64 = 5_000;
pub const REFRESH_MS_MAX: u64 = 86_400_000;

/// 配置文件路径：默认与可执行文件同目录；可用环境变量覆盖。
pub fn config_path() -> PathBuf {
    if let Ok(p) = std::env::var("DSH_CONFIG_PATH") {
        return PathBuf::from(p);
    }
    let exe = std::env::current_exe().ok();
    let dir = exe
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    dir.join("config.json")
}

/// 递归加密敏感字段；返回 (新对象, 是否发生变化)。
fn protect_value(value: &Value, key: Option<&str>, changed: &mut bool) -> Result<Value, ConfigSecurityError> {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                out.insert(k.clone(), protect_value(v, Some(k.as_str()), changed)?);
            }
            Ok(Value::Object(out))
        }
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                out.push(protect_value(it, None, changed)?);
            }
            Ok(Value::Array(out))
        }
        Value::String(s) => {
            if let Some(k) = key {
                if SENSITIVE_KEYS.contains(&k) {
                    if s.is_empty() {
                        return Ok(value.clone());
                    }
                    if s.starts_with(DPAPI_PREFIX) {
                        return Ok(value.clone());
                    }
                    if s.starts_with("dpapi:") {
                        return Err(ConfigSecurityError("配置含无法识别的凭据版本".into()));
                    }
                    *changed = true;
                    return Ok(Value::String(encode_secret(s)?));
                }
            }
            Ok(value.clone())
        }
        _ => Ok(value.clone()),
    }
}

/// 递归解密密文；任何 "dpapi:" 开头的值解密失败即拒绝。
fn unprotect_value(value: &Value) -> Result<Value, ConfigSecurityError> {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                out.insert(k.clone(), unprotect_value(v)?);
            }
            Ok(Value::Object(out))
        }
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                out.push(unprotect_value(it)?);
            }
            Ok(Value::Array(out))
        }
        Value::String(s) => {
            if s.starts_with("dpapi:") {
                if !s.starts_with(DPAPI_PREFIX) {
                    return Err(ConfigSecurityError("配置含无法识别的凭据版本".into()));
                }
                return Ok(Value::String(decode_secret(s)?));
            }
            Ok(value.clone())
        }
        _ => Ok(value.clone()),
    }
}

/// 原子写回（临时文件 + rename）。
fn atomic_write(path: &Path, value: &Value) -> Result<(), ConfigSecurityError> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = dir.join(format!(".dsh-config-{}.tmp", std::process::id()));
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    let write_res = (|| -> std::io::Result<()> {
        std::fs::write(&tmp, text.as_bytes())?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(ConfigSecurityError(format!("配置加密写回失败（{:?}）", e.kind())));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(ConfigSecurityError(format!("配置加密写回失败（{:?}）", e.kind())));
    }
    Ok(())
}

/// 读取配置（返回解密后的内存副本）。
pub fn load_config() -> Result<Value, ConfigSecurityError> {
    let path = config_path();
    if !path.exists() {
        return Ok(serde_json::json!({ "subscriptions": [] }));
    }
    let text = std::fs::read_to_string(&path);
    let raw: Value = match text {
        Ok(t) => serde_json::from_str(&t).map_err(|_| ConfigSecurityError("配置读取失败（JSON 解析错误）".into()))?,
        Err(e) => return Err(ConfigSecurityError(format!("配置读取失败（{:?}）", e.kind()))),
    };
    let mut changed = false;
    let protected = protect_value(&raw, None, &mut changed)?;
    if changed {
        atomic_write(&path, &protected)?;
    }
    unprotect_value(&protected)
}

/// 读取配置；失败时返回 (空配置, 错误描述)，绝不抛出。
pub fn load_config_safe() -> (Value, Option<String>) {
    match load_config() {
        Ok(c) => (c, None),
        Err(e) => (serde_json::json!({ "subscriptions": [] }), Some(format!("配置读取失败（{}）", e))),
    }
}

/// 保存配置（总是加密后写回，磁盘上不留明文）。
pub fn save_config(cfg: &Value) -> Result<(), ConfigSecurityError> {
    let mut changed = false;
    let protected = protect_value(cfg, None, &mut changed)?;
    atomic_write(&config_path(), &protected)
}

/// 刷新间隔（毫秒），带上下限。
pub fn refresh_ms(cfg: &Value) -> u64 {
    let v = cfg.get("refreshMs").and_then(|x| x.as_f64());
    match v {
        Some(n) if n.is_finite() && n > 0.0 => (n as u64).clamp(REFRESH_MS_MIN, REFRESH_MS_MAX),
        _ => DEFAULT_REFRESH_MS,
    }
}