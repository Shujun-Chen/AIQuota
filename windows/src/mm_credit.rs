//! MiniMax 积分与到期批次。
//!
//! 与 Python 版 usage_widget.py 的 parse_minimax_membership / parse_minimax_lots /
//! summarize_lots 对应。

use crate::http::{http_json, num_field, str_field, FetchError};
use crate::mm_util::{mcode_token, now_ms};
use crate::model::{Balance, BalanceEntry, Expiry, Lot};
use serde_json::Value;
use std::path::PathBuf;

// ── MiniMax 积分与到期批次 ──

/// 解析会员接口返回的积分余额。
pub(crate) fn parse_minimax_membership(body: &Value) -> Option<(f64, Option<f64>, Option<f64>)> {
    let data = match body.get("data") {
        Some(d) if d.is_object() => d.clone(),
        _ => Value::Object(Default::default()),
    };
    let workspaces = body
        .get("workspaces")
        .and_then(|w| w.as_array())
        .cloned()
        .or_else(|| data.get("workspaces").and_then(|w| w.as_array()).cloned());
    let mut node = Value::Object(Default::default());
    if let Some(list) = workspaces {
        for w in list.iter() {
            if let Some(t) = num_field(w, &["workspace_type"]) {
                if t == 0.0 {
                    node = w.clone();
                    break;
                }
            }
        }
        if node.as_object().map(|o| o.is_empty()).unwrap_or(true) {
            node = data.clone();
        }
    } else {
        node = data.clone();
    }
    let summary = node
        .get("op_credit_summary")
        .cloned()
        .or_else(|| data.get("op_credit_summary").cloned())
        .or_else(|| body.get("op_credit_summary").cloned());
    let summary = summary.unwrap_or(Value::Object(Default::default()));
    let total = num_field(&summary, &["total_remaining_amount"]);
    let total = match total {
        Some(t) => Some(t),
        None => num_field(&node, &["total_remaining_amount"]).or_else(|| num_field(&data, &["total_remaining_amount"])),
    }?;
    Some((total, num_field(&summary, &["free_remaining_amount"]), num_field(&summary, &["purchased_remaining_amount"])))
}

/// 解析到期批次列表。
pub(crate) fn parse_minimax_lots(body: &Value) -> Vec<Lot> {
    let raw = body
        .get("details")
        .and_then(|d| d.as_array())
        .cloned()
        .or_else(|| {
            body.get("data")
                .and_then(|d| d.get("details"))
                .and_then(|d| d.as_array())
                .cloned()
        });
    let raw = match raw {
        Some(r) => r,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for row in raw.iter() {
        let remaining = match num_field(row, &["remaining_amount"]) {
            Some(r) => r,
            None => continue,
        };
        let expire = match num_field(row, &["expire_at_ms"]) {
            Some(e) => e as i64,
            None => continue,
        };
        if remaining <= 0.0 {
            continue;
        }
        out.push(Lot {
            remaining,
            expire_at_ms: expire,
            granted: num_field(row, &["granted_amount"]),
            credit_type: str_field(row, &["credit_type"]),
        });
    }
    out
}

/// 汇总到期批次。
pub(crate) fn summarize_lots(lots: &[Lot], now: i64) -> Expiry {
    const DAY: i64 = 86_400_000;
    let mut exp = Expiry::default();
    let mut granted_sum = 0.0f64;
    let mut valid: Vec<&Lot> = Vec::new();
    for lot in lots {
        if lot.expire_at_ms <= now {
            continue;
        }
        valid.push(lot);
        let delta = lot.expire_at_ms - now;
        if delta <= 7 * DAY {
            exp.expiring_soon += lot.remaining;
        }
        if delta <= 30 * DAY {
            exp.expiring_near += lot.remaining;
        }
        match exp.earliest {
            Some(e) if e <= lot.expire_at_ms => {}
            _ => exp.earliest = Some(lot.expire_at_ms),
        }
        if let Some(g) = lot.granted {
            if g > 0.0 {
                granted_sum += g;
            }
        }
    }
    exp.lot_count = valid.len();
    let mut sorted = valid.clone();
    sorted.sort_by_key(|l| l.expire_at_ms);
    exp.upcoming = sorted.iter().take(5).map(|l| (*l).clone()).collect();
    exp.granted_total = if granted_sum > 0.0 { Some(granted_sum) } else { None };
    exp
}

/// 抓 MiniMax 积分（+ 到期批次，批次失败不影响积分显示）。
pub fn fetch_minimax_balance(section: &Value, dirs: &[PathBuf]) -> Result<Option<Balance>, FetchError> {
    let token = str_field(section, &["accessToken"]).unwrap_or_default();
    let token = token.trim().to_string();
    let token = if token.is_empty() {
        match mcode_token(dirs) {
            Some(t) => t,
            None => {
                return Err(FetchError("未找到 MiniMax Code 登录态，也未填 minimax.accessToken".into()));
            }
        }
    } else {
        token
    };
    let host = str_field(section, &["host"]).unwrap_or_else(|| "https://agent.minimax.cn".into());
    let host = host.trim_end_matches('/');
    let auth = vec![("authorization", format!("Bearer {}", token))];
    let refs: Vec<(&str, &str)> = auth.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let url = format!("{}/matrix/api/v1/commerce/get_membership_info", host);
    let body = http_json(&url, &refs, "POST", Some("{}"))?;
    let (total, free, purchased) = match parse_minimax_membership(&body) {
        Some(v) => v,
        None => return Err(FetchError("会员接口返回不可识别".into())),
    };
    // 到期批次：失败就忽略（积分照常显示）
    let expiry = {
        let lots_url = format!("{}/minimax-cloud/api/v1/credit/details?page_number=1&page_size=100", host);
        match http_json(&lots_url, &refs, "GET", None) {
            Ok(b) => Some(summarize_lots(&parse_minimax_lots(&b), now_ms())),
            Err(_) => None,
        }
    };
    Ok(Some(Balance {
        entries: vec![BalanceEntry {
            currency: "credits".into(),
            total: Some(total),
            granted: free,
            topped_up: purchased,
        }],
        expiry,
    }))
}