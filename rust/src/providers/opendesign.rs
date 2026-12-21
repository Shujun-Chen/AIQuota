//! OpenDesign: console workspace coding-plan usage. Kept for completeness even
//! though OpenDesign is no longer in the displayed set (its credentials expired).

use crate::credentials;
use crate::formatters as fmt;
use crate::http;
use crate::models::{FetchError, ProviderId, QuotaWindow, Snapshot, SnapshotKind};
use crate::providers::{as_f64, field_f64, field_str};
use serde_json::Value;

struct WindowDef {
    duration_seconds: i64,
    id: &'static str,
    label: &'static str,
}

const DEFS: [WindowDef; 2] = [
    WindowDef { duration_seconds: 18000, id: "five_hour", label: "5 小时" },
    WindowDef { duration_seconds: 604800, id: "weekly", label: "周" },
];

pub fn fetch() -> Result<Snapshot, FetchError> {
    let config = credentials::open_design().ok_or_else(|| FetchError::Missing("未找到 OpenDesign 控制台凭证".to_string()))?;

    let (bearer, headers): (String, Vec<(&str, &str)>) = if config.mode == "bearer" {
        (config.credential.clone(), Vec::new())
    } else {
        (String::new(), vec![("Cookie", config.credential.as_str())])
    };

    let mut workspace_id = config.workspace_id.clone();
    if workspace_id.is_none() {
        let data = http::get("https://amr-api.open-design.ai/api/v1/workspaces", &bearer, &headers)?;
        let decoded: Value = serde_json::from_str(&data).map_err(|_| FetchError::Decode("OpenDesign 返回格式异常".to_string()))?;
        workspace_id = decoded
            .get("items")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|item| item.get("workspaceId"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
    }
    let workspace_id = workspace_id.ok_or_else(|| FetchError::Decode("OpenDesign 未返回可用工作区".to_string()))?;

    let url = format!("https://amr-api.open-design.ai/api/v1/workspaces/{}/billing/coding-plan-usage", workspace_id);
    let data = http::get(&url, &bearer, &headers)?;
    let decoded: Value = serde_json::from_str(&data).map_err(|_| FetchError::Decode("OpenDesign 返回格式异常".to_string()))?;
    build_snapshot(&decoded)
}

pub fn build_snapshot(decoded: &Value) -> Result<Snapshot, FetchError> {
    let mut windows: Vec<QuotaWindow> = Vec::new();
    let mut limits: Vec<(i64, f64)> = Vec::new();
    for def in DEFS.iter() {
        let found = decoded
            .get("windows")
            .and_then(|v| v.as_array())
            .and_then(|a| a.iter().find(|w| field_f64(w, "durationSeconds").map(|d| d as i64) == Some(def.duration_seconds)));
        let Some(window) = found else { continue };
        let Some(limit) = field_f64(window, "limitCredits").filter(|l| *l > 0.0) else { continue };
        let Some(remaining) = field_f64(window, "remainingCredits") else { continue };
        windows.push(QuotaWindow {
            id: def.id.to_string(),
            label: def.label.to_string(),
            remaining: (remaining / limit * 100.0).clamp(0.0, 100.0),
            resets_at: field_str(window, "resetsAt").and_then(fmt::parse_iso),
            display_text: None,
        });
        limits.push((def.duration_seconds, limit));
    }
    let primary = crate::providers::lowest(&windows).cloned().ok_or_else(|| FetchError::Decode("OpenDesign 未返回可用额度窗口".to_string()))?;

    let mut limit_parts: Vec<String> = Vec::new();
    if let Some((_, v)) = limits.iter().find(|(d, _)| *d == 18000) {
        limit_parts.push(format!("5 小时上限 {}", fmt::credits(*v)));
    }
    if let Some((_, v)) = limits.iter().find(|(d, _)| *d == 604800) {
        limit_parts.push(format!("周上限 {}", fmt::credits(*v)));
    }
    let mut line = limit_parts.join(" · ");
    if let Some(tier) = field_str(decoded, "tier").filter(|t| !t.is_empty()) {
        let mut chars = tier.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let capitalized = format!("{}{}", first, chars.as_str());
        let sep = if line.is_empty() { "" } else { " · " };
        line = format!("{} 档{}", capitalized, format!("{}{}", sep, line));
    }
    let details = if line.is_empty() { Vec::new() } else { vec![line] };

    Ok(Snapshot {
        id: ProviderId::OpenDesign,
        kind: SnapshotKind::Remote,
        remaining: Some(primary.remaining),
        windows,
        subtitle: format!("{}窗口 · {}", primary.label, fmt::reset_countdown(primary.resets_at)),
        detail_lines: details,
        local: None,
        error: None,
        amount_text: None,
    })
}

#[allow(dead_code)]
fn _keep_as_f64() -> Option<f64> {
    as_f64(&Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_credit_strings_to_percent() {
        let decoded = json!({
            "tier": "pro",
            "windows": [
                {"durationSeconds": 18000, "limitCredits": "50000", "remainingCredits": "12500", "resetsAt": "2099-01-01T00:00:00Z"},
                {"durationSeconds": 604800, "limitCredits": 1000, "remainingCredits": 800}
            ]
        });
        let s = build_snapshot(&decoded).unwrap();
        assert_eq!(s.windows.len(), 2);
        assert!((s.windows[0].remaining - 25.0).abs() < 1e-9);
        assert!((s.windows[1].remaining - 80.0).abs() < 1e-9);
        assert_eq!(s.detail_lines[0], "Pro 档 · 5 小时上限 50,000 · 周上限 1,000".replace(",", ""));
    }
}
