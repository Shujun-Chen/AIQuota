//! MiniMax: Coding Plan subscription windows (5 小时 / 周), credits pool and
//! membership info. Membership is authoritative; credit details are optional
//! decoration; subscription windows are an enhancement that never raises errors.

use crate::credentials;
use crate::formatters as fmt;
use crate::http;
use crate::models::{FetchError, ProviderId, QuotaWindow, Snapshot, SnapshotKind};
use crate::providers::{as_f64, field_f64, field_str};
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

fn remaining_percent(explicit: Option<f64>, total: Option<i64>, usage: Option<i64>) -> Option<f64> {
    if let Some(e) = explicit {
        return Some(e.clamp(0.0, 100.0));
    }
    let (total, usage) = (total?, usage?);
    if total <= 0 {
        return None;
    }
    Some(((usage as f64 / total as f64) * 100.0).clamp(0.0, 100.0))
}

/// Builds the two subscription windows from the `general` entry.
/// `*_remaining_percent` is authoritative. Fallback: the `*_usage_count` fields
/// carry the remaining count on this endpoint, so remaining = usage / total.
/// Status 3 means unlimited, which the panel cannot express, so it is skipped.
fn build_subscription_windows(entry: &Value) -> Vec<QuotaWindow> {
    let now = Utc::now();
    let mut windows: Vec<QuotaWindow> = Vec::new();
    if entry.get("current_interval_status").and_then(|v| v.as_i64()) != Some(3) {
        if let Some(percent) = remaining_percent(
            field_f64(entry, "current_interval_remaining_percent"),
            entry.get("current_interval_total_count").and_then(|v| v.as_i64()),
            entry.get("current_interval_usage_count").and_then(|v| v.as_i64()),
        ) {
            windows.push(QuotaWindow {
                id: "subscription_5h".to_string(),
                label: "5 小时".to_string(),
                remaining: percent,
                resets_at: entry.get("remains_time").and_then(|v| v.as_i64()).and_then(|ms| Some(now + Duration::milliseconds(ms))),
                display_text: None,
            });
        }
    }
    if entry.get("current_weekly_status").and_then(|v| v.as_i64()) != Some(3) {
        if let Some(percent) = remaining_percent(
            field_f64(entry, "current_weekly_remaining_percent"),
            entry.get("current_weekly_total_count").and_then(|v| v.as_i64()),
            entry.get("current_weekly_usage_count").and_then(|v| v.as_i64()),
        ) {
            windows.push(QuotaWindow {
                id: "subscription_weekly".to_string(),
                label: "周".to_string(),
                remaining: percent,
                resets_at: entry.get("weekly_remains_time").and_then(|v| v.as_i64()).and_then(|ms| Some(now + Duration::milliseconds(ms))),
                display_text: None,
            });
        }
    }
    windows
}

pub fn fetch() -> Result<Snapshot, FetchError> {
    let token = credentials::mini_max_token().ok_or_else(|| FetchError::Missing("未找到 MiniMax 凭证".to_string()))?;

    let mut membership: Option<Value> = None;
    let mut credits: Option<Value> = None;
    let mut first_error: Option<FetchError> = None;

    match http::post_json("https://agent.minimax.cn/matrix/api/v1/commerce/get_membership_info", &token) {
        Ok(data) => {
            membership = serde_json::from_str::<Value>(&data).ok();
            if membership.is_none() {
                first_error = Some(FetchError::Decode("MiniMax 会员接口返回格式异常".to_string()));
            }
        }
        Err(e) => first_error = Some(e),
    }

    let mut subscription_windows: Vec<QuotaWindow> = Vec::new();
    if let Some(m) = &membership {
        let group_id = field_str(m, "op_group_id").unwrap_or("");
        let has_token_plan = m.get("has_token_plan").and_then(|v| v.as_bool()).unwrap_or(false);
        if !group_id.is_empty() && has_token_plan {
            let url = "https://www.minimaxi.com/v1/api/openplatform/coding_plan/remains?business=Agent&device_platform=desktop";
            if let Ok(data) = http::get(url, &token, &[("X-Group-Id", group_id)]) {
                if let Ok(decoded) = serde_json::from_str::<Value>(&data) {
                    let status_ok = decoded.pointer("/base_resp/status_code").and_then(|v| v.as_i64()) == Some(0);
                    if status_ok {
                        if let Some(general) = decoded
                            .get("model_remains")
                            .and_then(|v| v.as_array())
                            .and_then(|a| a.iter().find(|x| field_str(x, "model_name") == Some("general")))
                        {
                            subscription_windows = build_subscription_windows(general);
                        }
                    }
                }
            }
        }
    }

    if let Ok(data) = http::get("https://agent.minimax.cn/minimax-cloud/api/v1/credit/details?page=1&page_size=100", &token, &[]) {
        credits = serde_json::from_str::<Value>(&data).ok();
    }

    let items: Vec<&Value> = credits
        .as_ref()
        .and_then(|c| c.get("details"))
        .and_then(|d| d.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();

    if membership.is_none() && items.is_empty() {
        return Err(first_error.unwrap_or_else(|| FetchError::Decode("MiniMax 无可用数据".to_string())));
    }

    let granted: f64 = items.iter().filter_map(|i| field_f64(i, "granted_amount")).sum();
    let remaining_sum: f64 = items.iter().filter_map(|i| field_f64(i, "remaining_amount")).sum();
    let percent: Option<f64> = if granted > 0.0 {
        Some(((remaining_sum / granted) * 100.0).clamp(0.0, 100.0))
    } else {
        None
    };

    let summary = |key: &str| -> Option<f64> {
        membership.as_ref().and_then(|m| m.pointer(&format!("/op_credit_summary/{}", key))).and_then(as_f64)
    };
    let total = summary("total_remaining_amount").unwrap_or(remaining_sum);
    let free = summary("free_remaining_amount").unwrap_or(0.0);
    let purchased = summary("purchased_remaining_amount").unwrap_or(0.0);

    let now = Utc::now();
    let upcoming: Option<(DateTime<Utc>, f64)> = items
        .iter()
        .filter_map(|item| {
            let ms = item.get("expire_at_ms").and_then(|v| v.as_i64())?;
            let value = field_f64(item, "remaining_amount")?;
            if !(value > 0.0) {
                return None;
            }
            let d = fmt::from_millis(ms)?;
            Some((d, value))
        })
        .filter(|(d, _)| *d > now)
        .min_by(|a, b| a.0.cmp(&b.0));

    // Fixed order: 5 小时 → 周 → 积分. Missing windows are skipped, never replaced.
    let mut windows: Vec<QuotaWindow> = subscription_windows;
    if let Some(p) = percent {
        windows.push(QuotaWindow {
            id: "pool".to_string(),
            label: "积分".to_string(),
            remaining: p,
            resets_at: upcoming.map(|u| u.0),
            display_text: Some(fmt::credits(total)),
        });
    }

    let mut chips: Vec<String> = vec![format!("可用 {} 积分", fmt::credits(total))];
    if let Some((date, value)) = &upcoming {
        chips.push(format!("{}到期的 {} 积分", fmt::short_date(&date.with_timezone(&chrono::Local)), fmt::credits(*value)));
    }
    if membership.as_ref().and_then(|m| m.get("has_token_plan")).and_then(|v| v.as_bool()) == Some(true) {
        chips.push("含 Token Plan".to_string());
    }

    let mut details: Vec<String> = Vec::new();
    if free > 0.0 || purchased > 0.0 {
        details.push(format!("赠送 {} · 付费 {}", fmt::credits(free), fmt::credits(purchased)));
    }
    let has_plan = membership.as_ref().and_then(|m| m.get("has_token_plan")).and_then(|v| v.as_bool()) == Some(true);
    if has_plan {
        if let Some(tier) = membership.as_ref().and_then(|m| m.get("token_plan_tier")).and_then(|v| v.as_str()).filter(|t| !t.is_empty()) {
            let mut line = format!("订阅 {} 套餐", tier);
            if let Some(ms) = membership.as_ref().and_then(|m| m.get("token_plan_expires_at")).and_then(|v| v.as_i64()) {
                if let Some(expiry) = fmt::from_millis(ms) {
                    line.push_str(&format!(" · 到期 {}", fmt::short_date(&expiry.with_timezone(&chrono::Local))));
                }
            }
            details.insert(0, line);
        }
    }

    let primary = crate::providers::lowest(&windows).cloned();
    let subtitle = match &primary {
        Some(p) if p.id != "pool" => format!("{}窗口 · {}", p.label, fmt::reset_countdown(p.resets_at)),
        _ => match upcoming {
            Some((d, _)) => format!("积分 · 最近到期 {}", fmt::short_date(&d.with_timezone(&chrono::Local))),
            None => "积分 · 余额".to_string(),
        },
    };

    let mut detail_lines = details;
    detail_lines.push(chips.join(" · "));

    Ok(Snapshot {
        id: ProviderId::MiniMax,
        kind: SnapshotKind::Remote,
        remaining: primary.map(|p| p.remaining),
        windows,
        subtitle,
        detail_lines,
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
    fn subscription_windows_use_explicit_percent() {
        let entry = json!({
            "current_interval_status": 1,
            "current_interval_remaining_percent": 80.0,
            "current_interval_total_count": 100,
            "current_interval_usage_count": 20,
            "remains_time": 3600000,
            "current_weekly_status": 3,
            "current_weekly_remaining_percent": 10.0
        });
        let w = build_subscription_windows(&entry);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].id, "subscription_5h");
        assert_eq!(w[0].remaining, 80.0);
    }

    #[test]
    fn fallback_uses_usage_count_as_remaining() {
        let entry = json!({
            "current_interval_status": 1,
            "current_interval_total_count": 200,
            "current_interval_usage_count": 50
        });
        let w = build_subscription_windows(&entry);
        assert_eq!(w.len(), 1);
        assert!((w[0].remaining - 25.0).abs() < 1e-9);
    }

    #[test]
    fn unlimited_status_is_skipped() {
        let entry = json!({
            "current_interval_status": 1,
            "current_interval_remaining_percent": 50.0
        });
        assert_eq!(build_subscription_windows(&entry).len(), 1);
    }
}
