//! MiniMax 窗口抓取与解析。
//!
//! 与 Python 版 usage_widget.py 的 parse_minimax_remains / _minimax_window 对应。

use crate::http::{http_json, is_auth_error, num_field, str_field, FetchError};
use crate::mm_util::{duration_iso, epoch_iso, mcode_token, now_ms};
use crate::model::Win;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 单个窗口字段 → Win。
fn minimax_window(row: &Value, prefix: &str, now: i64) -> Option<Win> {
    let total = num_field(row, &[&format!("current_{}_total_count", prefix)]);
    let remaining = num_field(row, &[&format!("current_{}_usage_count", prefix)]);
    let remaining_pct = num_field(row, &[&format!("current_{}_remaining_percent", prefix)]);
    let status = str_field(row, &[&format!("current_{}_status", prefix)]);
    let end_key = if prefix == "interval" { "end_time" } else { "weekly_end_time" };
    let rel_key = if prefix == "interval" { "remains_time" } else { "weekly_remains_time" };
    let end_raw = num_field(row, &[end_key]);
    let rel_raw = num_field(row, &[rel_key]);

    let limit = total.filter(|t| *t > 0.0);
    let mut percent: Option<f64> = None;
    let mut used_abs: Option<f64> = None;
    if let Some(rp) = remaining_pct {
        percent = Some(100.0 - rp);
        if let (Some(l), Some(r)) = (limit, remaining) {
            used_abs = Some((l - r).max(0.0));
        }
    } else if let (Some(l), Some(r)) = (limit, remaining) {
        let used = (l - r).max(0.0);
        percent = Some(used * 100.0 / l);
        used_abs = Some(used);
    }
    let percent = percent?;
    let percent = percent.clamp(0.0, 100.0);

    let reset_at = match end_raw {
        Some(v) if v > 0.0 => {
            let ms = if v >= 1e11 { v as i64 } else { (v * 1000.0) as i64 };
            epoch_iso(ms)
        }
        _ => None,
    };
    let reset_at = match reset_at {
        Some(s) => Some(s),
        None => rel_raw.and_then(|r| duration_iso(r, now)),
    };

    Some(Win { percent: Some(percent), used: used_abs, limit, reset_at, status })
}

/// 解析窗口接口返回。
fn parse_minimax_remains(body: &Value, now: i64) -> Result<(BTreeMap<String, Win>, Option<String>), FetchError> {
    if !body.is_object() {
        return Err(FetchError("窗口接口返回不可识别".into()));
    }
    let code = body
        .get("base_resp")
        .and_then(|b| num_field(b, &["status_code"]))
        .or_else(|| num_field(body, &["status_code"]));
    if let Some(c) = code {
        if c != 0.0 {
            if c as i64 == 1004 {
                return Err(FetchError("订阅 API Key 鉴权失败（status 1004）".into()));
            }
            return Err(FetchError(format!("窗口接口返回业务错误（status {}）", c as i64)));
        }
    }
    let rows = match body.get("model_remains") {
        Some(Value::Array(a)) => a.clone(),
        _ => return Err(FetchError("窗口接口未返回 model_remains".into())),
    };
    if rows.is_empty() {
        return Err(FetchError("窗口接口未返回 model_remains".into()));
    }
    // general 行优先，其余按原序
    let is_general = |r: &Value| {
        r.get("model_name")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_lowercase() == "general")
            .unwrap_or(false)
    };
    let mut ordered: Vec<&Value> = rows.iter().filter(|r| is_general(r)).collect();
    for r in rows.iter() {
        if !is_general(r) {
            ordered.push(r);
        }
    }
    for row in ordered {
        let mut windows = BTreeMap::new();
        if let Some(w) = minimax_window(row, "interval", now) {
            windows.insert("fiveHour".to_string(), w);
        }
        if let Some(w) = minimax_window(row, "weekly", now) {
            windows.insert("weekly".to_string(), w);
        }
        if !windows.is_empty() {
            let model = row.get("model_name").and_then(|v| v.as_str()).map(|s| s.to_string());
            return Ok((windows, model));
        }
    }
    Err(FetchError("窗口接口未返回可识别的窗口数据".into()))
}

/// 抓 MiniMax 窗口。返回 (窗口, 模型名, 来源标识)。
pub fn fetch_minimax_windows(section: &Value, dirs: &[PathBuf]) -> Result<(BTreeMap<String, Win>, Option<String>, String), FetchError> {
    let api_key = str_field(section, &["apiKey"]).unwrap_or_default();
    let api_key = api_key.trim().to_string();
    if !api_key.is_empty() {
        let auth = vec![("authorization", format!("Bearer {}", api_key))];
        let refs: Vec<(&str, &str)> = auth.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let urls = [
            "https://api.minimax.chat/v1/token_plan/remains",
            "https://api.minimaxi.chat/v1/token_plan/remains",
        ];
        let mut last: Option<FetchError> = None;
        for (i, url) in urls.iter().enumerate() {
            match http_json(url, &refs, "GET", None) {
                Ok(body) => {
                    let (w, m) = parse_minimax_remains(&body, now_ms())?;
                    return Ok((w, m, "api-key".into()));
                }
                Err(e) => {
                    if let Some(code) = is_auth_error(&e) {
                        return Err(FetchError(format!("订阅 API Key 鉴权失败（HTTP {}）", code)));
                    }
                    if i == 0 {
                        last = Some(e);
                    }
                }
            }
        }
        return Err(last.unwrap_or_else(|| FetchError("窗口接口请求失败".into())));
    }

    let token = match mcode_token(dirs) {
        Some(t) => t,
        None => {
            return Err(FetchError("未找到 MiniMax Code 登录态，也未填 minimax.apiKey".into()))
        }
    };
    let auth = vec![("authorization", format!("Bearer {}", token))];
    let refs: Vec<(&str, &str)> = auth.iter().map(|(k, v)| (*k, v.as_str())).collect();
    match http_json(
        "https://api.minimax.chat/v1/api/openplatform/coding_plan/remains",
        &refs,
        "GET",
        None,
    ) {
        Ok(b) => {
            let (w, m) = parse_minimax_remains(&b, now_ms())?;
            Ok((w, m, "mcode-session".into()))
        }
        Err(e) => {
            if let Some(code) = is_auth_error(&e) {
                return Err(FetchError(format!("登录态已失效（HTTP {}）", code)));
            }
            Err(e)
        }
    }
}