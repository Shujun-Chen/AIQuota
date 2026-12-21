//! Kimi: tries the Kimi Code desktop OAuth session first (refreshing the access
//! token with the refresh token when it is close to expiry), then falls back to
//! a locally configured API key. GET https://api.kimi.com/coding/v1/usages

use crate::credentials;
use crate::formatters as fmt;
use crate::http;
use crate::models::{FetchError, ProviderId, QuotaWindow, Snapshot, SnapshotKind};
use crate::providers::{field_f64, field_i64, field_str};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Access token of the currently logged-in Kimi Code account. The credential
/// file belongs to the Kimi Code desktop app and is not written back here.
fn oauth_access_token() -> Option<String> {
    let oauth = credentials::kimi_oauth_credentials()?;
    if let Some(token) = oauth.access_token.as_ref().filter(|t| !t.is_empty()) {
        if let Some(expires_at) = oauth.expires_at {
            if expires_at > now_secs() + 60 {
                return Some(token.clone());
            }
        }
    }
    let refresh = oauth.refresh_token.as_ref().filter(|t| !t.is_empty())?.clone();
    let client_id = oauth.client_id.as_ref().filter(|t| !t.is_empty())?.clone();
    let data = http::post_form(
        "https://auth.kimi.com/api/oauth/token",
        &[("grant_type", "refresh_token"), ("client_id", &client_id), ("refresh_token", &refresh)],
    )
    .ok()?;
    let root: Value = serde_json::from_str(&data).ok()?;
    let token = root.get("access_token")?.as_str()?;
    if token.is_empty() { None } else { Some(token.to_string()) }
}

fn account_name_for(token: &str) -> Option<String> {
    let payload = credentials::jwt_payload(token)?;
    let user_id = payload.get("user_id")?.as_str()?;
    credentials::kimi_account_labels().get(user_id).cloned()
}

pub fn fetch() -> Result<Snapshot, FetchError> {
    if let Some(token) = oauth_access_token() {
        let name = account_name_for(&token);
        if let Ok(snapshot) = fetch_snapshot(&token, name.as_deref()) {
            return Ok(snapshot);
        }
    }
    let credential = credentials::kimi_api_key_credential().ok_or_else(|| FetchError::Missing("未找到 Kimi 凭证".to_string()))?;
    fetch_snapshot(&credential.0, credential.1.as_deref())
}

fn fetch_snapshot(bearer: &str, account_name: Option<&str>) -> Result<Snapshot, FetchError> {
    let data = http::get("https://api.kimi.com/coding/v1/usages", bearer, &[])?;
    let decoded: Value = serde_json::from_str(&data).map_err(|_| FetchError::Decode("Kimi 返回格式异常".to_string()))?;
    let windows = build_windows(&decoded).ok_or_else(|| FetchError::Decode("Kimi 未返回可用额度窗口".to_string()))?;
    let primary = crate::providers::lowest(&windows).cloned().ok_or_else(|| FetchError::Decode("Kimi 未返回可用额度窗口".to_string()))?;
    Ok(Snapshot {
        id: ProviderId::Kimi,
        kind: SnapshotKind::Remote,
        remaining: Some(primary.remaining),
        windows,
        subtitle: format!("{}窗口 · {}", primary.label, fmt::reset_countdown(primary.resets_at)),
        detail_lines: account_name.map(|n| vec![format!("账号 {}", n)]).unwrap_or_default(),
        local: None,
        error: None,
        amount_text: None,
    })
}

fn wallet_usages(decoded: &Value) -> Option<&Value> {
    let is_empty = |u: &Value| {
        ["limit_5h", "limit_7d", "limit_month_total", "limit_month_code"]
            .iter()
            .all(|k| u.get(*k).map(|v| v.is_null()).unwrap_or(true))
    };
    if let Some(usages) = decoded.get("usages").filter(|u| u.is_object()) {
        if !is_empty(usages) {
            return Some(usages);
        }
    }
    if let Some(nested) = decoded.pointer("/booster_wallet/usages").filter(|u| u.is_object()) {
        if !is_empty(nested) {
            return Some(nested);
        }
    }
    None
}

fn usage_window_remaining(w: &Value) -> Option<(f64, Option<chrono::DateTime<chrono::Utc>>)> {
    let ratio = field_f64(w, "used_ratio")?;
    let remaining = (100.0 - ratio * 100.0).clamp(0.0, 100.0);
    let resets = field_str(w, "reset_time").and_then(fmt::parse_iso);
    Some((remaining, resets))
}

fn window_label(window: Option<&Value>) -> String {
    let Some(w) = window else { return "周期".to_string() };
    let Some(duration) = field_i64(w, "duration") else { return "周期".to_string() };
    match field_str(w, "timeUnit") {
        Some("TIME_UNIT_MINUTE") => {
            if duration >= 60 {
                let hours = duration / 60;
                if hours == 24 { "24 小时".to_string() } else { format!("{} 小时", hours) }
            } else {
                format!("{} 分钟", duration)
            }
        }
        Some("TIME_UNIT_HOUR") => format!("{} 小时", duration),
        Some("TIME_UNIT_DAY") => format!("{} 天", duration),
        _ => format!("{} 分钟", duration),
    }
}

/// Window assembly: `usages` (all windows) wins when present; otherwise the
/// legacy `limits` array is used as a fallback.
pub fn build_windows(decoded: &Value) -> Option<Vec<QuotaWindow>> {
    let mut windows: Vec<QuotaWindow> = Vec::new();
    if let Some(usages) = wallet_usages(decoded) {
        let defs = [
            ("limit_5h", "5 小时"),
            ("limit_7d", "周"),
            ("limit_month_total", "月总量"),
            ("limit_month_code", "月代码"),
        ];
        for (id, label) in defs {
            let Some(w) = usages.get(id).filter(|v| v.is_object()) else { continue };
            let Some((remaining, resets_at)) = usage_window_remaining(w) else { continue };
            windows.push(QuotaWindow {
                id: id.to_string(),
                label: label.to_string(),
                remaining,
                resets_at,
                display_text: None,
            });
        }
    } else if let Some(limits) = decoded.get("limits").and_then(|v| v.as_array()) {
        if !limits.is_empty() {
            for (index, limit) in limits.iter().enumerate() {
                let Some(detail) = limit.get("detail").filter(|d| d.is_object()) else { continue };
                let limit_value = field_f64(detail, "limit").unwrap_or(0.0);
                let Some(remaining_value) = field_f64(detail, "remaining") else { continue };
                if !(limit_value > 0.0) { continue; }
                let percent = (remaining_value / limit_value * 100.0).clamp(0.0, 100.0);
                windows.push(QuotaWindow {
                    id: format!("w{}", index),
                    label: window_label(limit.get("window")),
                    remaining: percent,
                    resets_at: field_str(detail, "resetTime").and_then(fmt::parse_iso),
                    display_text: None,
                });
            }
        }
    }
    if windows.is_empty() { None } else { Some(windows) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn usages_windows_take_priority() {
        let d = json!({
            "usages": {
                "limit_5h": {"used_ratio": 0.25, "reset_time": "2099-01-01T00:00:00Z"},
                "limit_7d": {"used_ratio": 0.9, "reset_time": "2099-01-07T00:00:00Z"},
                "limit_month_total": null
            }
        });
        let w = build_windows(&d).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].id, "limit_5h");
        assert!((w[0].remaining - 75.0).abs() < 1e-9);
        assert!((w[1].remaining - 10.0).abs() < 1e-9);
    }

    #[test]
    fn booster_wallet_fallback_and_legacy_limits() {
        let d = json!({
            "usages": {},
            "booster_wallet": {"usages": {"limit_month_code": {"used_ratio": 0.5}}}
        });
        let w = build_windows(&d).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].label, "月代码");

        let legacy = json!({
            "limits": [
                {"window": {"duration": 300, "timeUnit": "TIME_UNIT_MINUTE"},
                 "detail": {"limit": "100", "remaining": "40", "resetTime": "2099-01-01T00:00:00Z"}},
                {"window": {"duration": 1, "timeUnit": "TIME_UNIT_DAY"},
                 "detail": {"limit": "10", "remaining": "10"}}
            ]
        });
        let w = build_windows(&legacy).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].label, "5 小时");
        assert!((w[0].remaining - 40.0).abs() < 1e-9);
        assert_eq!(w[1].label, "1 天");
    }

    #[test]
    fn empty_is_none() {
        assert!(build_windows(&json!({})).is_none());
    }
}
