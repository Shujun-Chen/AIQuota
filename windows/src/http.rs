//! HTTP 取数与通用解析辅助。
//!
//! 与 Python 版 usage_widget.py 行为一致：错误消息为中文固定文案。

use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

/// 取数专用 Agent：连接 8 秒、读取 15 秒、整体 20 秒。
///
/// 历史坑：之前用的是 ureq 的全局便捷函数，没有任何超时。
/// 某个接口半开连接（对端不回 FIN/RST）时 socket 会一直挂着，
/// 取数线程被永久阻塞，卡片（含今日 Token 统计）从此停止刷新。
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .timeout_write(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
    })
}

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
/// - 超时 20 秒（整体），另加连接 8 秒 / 读取 15 秒。
pub fn http_json(url: &str, headers: &[(&str, &str)], method: &str, body: Option<&str>) -> Result<Value, FetchError> {
    let ag = agent();
    let mut req = match method.to_ascii_uppercase().as_str() {
        "POST" => ag.post(url),
        "PUT" => ag.put(url),
        _ => ag.get(url),
    };
    // 请求级总超时（覆盖响应体读取），防止服务端迟迟不结束响应时永久挂起
    req = req.timeout(Duration::from_secs(20));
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
            // 超时单独给中文文案，悬停卡片里更易读。
            // ureq 的 ErrorKind 没有专门的超时变体，超时表现为 Io + io::ErrorKind::TimedOut。
            let timed_out = matches!(
                t.kind(),
                ureq::ErrorKind::Io | ureq::ErrorKind::ConnectionFailed
            ) && (t.to_string().contains("timed out")
                || t.to_string().contains("timeout")
                || t.to_string().contains("os error 10060"));
            if timed_out {
                Err(FetchError("网络请求超时".into()))
            } else {
                Err(FetchError(format!("网络请求失败（{}）", t.kind())))
            }
        }
    }
}

/// 是否是 401/403 类的鉴权失败。
pub fn is_auth_error(e: &FetchError) -> Option<u16> {
    let rest = e.0.strip_prefix("HTTP ")?;
    rest.parse::<u16>().ok().filter(|c| *c == 401 || *c == 403)
}