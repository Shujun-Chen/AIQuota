//! OpenCode Go: GET /inference/go/v1/usage with a Bearer API key.
//! Windows: 5 小时 (rolling) / 周 (weekly) / 月 (monthly); remaining = 100 - used.

use crate::credentials;
use crate::formatters as fmt;
use crate::http;
use crate::models::{FetchError, ProviderId, QuotaWindow, Snapshot, SnapshotKind};
use crate::providers::field_f64;
use serde_json::Value;

pub fn fetch() -> Result<Snapshot, FetchError> {
    let key = credentials::api_key("opencode-go").ok_or_else(|| FetchError::Missing("未找到 OpenCode 凭证".to_string()))?;
    let data = http::get("https://opencode.ai/inference/go/v1/usage", &key, &[])?;
    let root: Value = serde_json::from_str(&data).map_err(|_| FetchError::Decode("OpenCode 返回格式异常".to_string()))?;
    let usage = root.get("usage").filter(|u| u.is_object()).ok_or_else(|| FetchError::Decode("OpenCode 返回格式异常".to_string()))?;
    build_snapshot(usage)
}

pub fn build_snapshot(usage: &Value) -> Result<Snapshot, FetchError> {
    let defs = [("rolling", "5 小时"), ("weekly", "周"), ("monthly", "月")];
    let mut windows: Vec<QuotaWindow> = Vec::new();
    for (id, label) in defs {
        let Some(window) = usage.get(id).filter(|w| w.is_object()) else { continue };
        let Some(used) = field_f64(window, "percent") else { continue };
        let remaining = (100.0 - used).clamp(0.0, 100.0);
        windows.push(QuotaWindow {
            id: id.to_string(),
            label: label.to_string(),
            remaining,
            resets_at: usage.get(id).and_then(|w| w.get("resetsAt")).and_then(|v| v.as_str()).and_then(fmt::parse_iso),
            display_text: None,
        });
    }
    let primary = crate::providers::lowest(&windows).cloned().ok_or_else(|| FetchError::Decode("OpenCode 未返回可用额度窗口".to_string()))?;
    let subtitle = if primary.label != "5 小时" {
        format!("{}度窗口 · {}", primary.label, fmt::reset_countdown(primary.resets_at))
    } else {
        format!("{}窗口 · {}", primary.label, fmt::reset_countdown(primary.resets_at))
    };
    Ok(Snapshot {
        id: ProviderId::OpenCode,
        kind: SnapshotKind::Remote,
        remaining: Some(primary.remaining),
        windows,
        subtitle,
        detail_lines: Vec::new(),
        local: None,
        error: None,
        amount_text: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn picks_lowest_remaining_window() {
        let usage = json!({
            "rolling": {"status": "ok", "percent": 10.0, "resetsAt": "2099-01-01T00:00:00Z"},
            "weekly": {"status": "ok", "percent": 42.5, "resetsAt": "2099-01-05T00:00:00Z"},
            "monthly": {"status": "ok", "percent": 3.0, "resetsAt": "2099-02-01T00:00:00Z"}
        });
        let s = build_snapshot(&usage).unwrap();
        assert_eq!(s.windows.len(), 3);
        assert!((s.remaining.unwrap() - 57.5).abs() < 1e-9);
        assert_eq!(s.subtitle.split(' ').next(), Some("周度窗口"));
    }

    #[test]
    fn clamps_and_skips_missing() {
        let usage = json!({"rolling": {"percent": 130.0}, "weekly": {"status": "x"}});
        let s = build_snapshot(&usage).unwrap();
        assert_eq!(s.windows.len(), 1);
        assert_eq!(s.windows[0].remaining, 0.0);
    }

    #[test]
    fn no_windows_is_decode_error() {
        let usage = json!({});
        assert!(matches!(build_snapshot(&usage), Err(FetchError::Decode(_))));
    }
}
