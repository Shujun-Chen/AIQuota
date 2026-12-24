//! HTTP 取数与通用解析辅助。
//!
//! 与 Python 版 usage_widget.py 行为一致：错误消息为中文固定文案。

use serde_json::Value;

/// 取数错误（中文文案，直接进卡片）。
#[derive(Debug, Clone)]
pub struct FetchError(pub String);

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<String> for FetchError {
    fn from(s: String) -> Self {
        FetchError(s)
    }
}

impl From<&str> for FetchError {
    fn from(s: &str) -> Self {
        FetchError(s.to_string())
    }
}

/// 宽松数字解析：布尔 / 非有限 / 空串都返回 None。
pub fn loose_number(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(_) => None,
        Value::Number(n) => {
            let f = n.as_f64()?;
            if f.is_finite() { Some(f) } else { None }
        }
        Value::String(s) => {
            if s.trim().is_empty() {
                return None;
            }
            match s.trim().parse::<f64>() {
                Ok(f) if f.is_finite() => Some(f),
                _ => None,
            }
        }
        _ => None,
    }
}

/// 从对象里取数字（按多个键依次找）。
pub fn num_field(obj: &Value, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(n) = loose_number(v) {
                return Some(n);
            }
        }
    }
    None
}

/// 从对象里取字符串（按多个键依次找，非字符串则跳过）。
pub fn str_field(obj: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(Value::String(s)) = obj.get(*k) {
            if !s.is_empty() {
                return Some(s.clone());
            }
        }
    }
    None
}

/// 发一个 HTTP 请求并解析 JSON。
///
/// - 非 2xx → 返回带状态码的错误（调用方据此区分 401/403）。
/// - 超时 15 秒。
pub fn http_json(url: &str, headers: &[(&str, &str)], method: &str, body: Option<&str>) -> Result<Value, FetchError> {
    let mut req = match method.to_ascii_uppercase().as_str() {
        "POST" => ureq::post(url),
        "PUT" => ureq::put(url),
        _ => ureq::get(url),
    };
    req = req.set("accept", "application/json");
    req = req.set("user-agent", "DSH-Usage-Widget/2.0");
    for (k, v) in headers {
        req = req.set(*k, *v);
    }
    let resp = if let Some(b) = body {
        req = req.set("content-type", "application/json");
        req.send_string(b)
    } else {
        req.call()
    };
    match resp {
        Ok(r) => {
            let text = r.into_string().map_err(|_| FetchError("响应读取失败".into()))?;
            crate::mm_util::log_line(&format!("HTTP url={} bytes={}", url, text.len()));
            serde_json::from_str(&text).map_err(|_| FetchError("响应不是合法 JSON".into()))
        }
        Err(ureq::Error::Status(code, r)) => {
            Err(FetchError(format!("HTTP {}", code)))
        }
        Err(ureq::Error::Transport(t)) => {
            Err(FetchError(format!("网络请求失败（{}）", t.kind())))
        }
    }
}

/// 是否是 401/403 类的鉴权失败。
pub fn is_auth_error(e: &FetchError) -> Option<u16> {
    let rest = e.0.strip_prefix("HTTP ")?;
    rest.parse::<u16>().ok().filter(|c| *c == 401 || *c == 403)
}