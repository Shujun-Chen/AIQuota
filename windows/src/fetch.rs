//! 各订阅的抓取与解析。
//!
//! 与 Python 版 usage_widget.py 的 fetch_* / parse_* 一一对应。

use crate::http::{http_json, is_auth_error, loose_number, num_field, str_field, FetchError};
use crate::model::{Balance, BalanceEntry, Fetched, Win};
use serde_json::Value;
use std::collections::BTreeMap;

// ── OpenCode ──

fn parse_opencode(body: &Value) -> BTreeMap<String, Win> {
    let mut out = BTreeMap::new();
    let usage = match body.get("usage") {
        Some(u) if u.is_object() => u.clone(),
        _ => body.clone(),
    };
    let sources = [
        ("fiveHour", vec!["rolling", "fiveHour"]),
        ("weekly", vec!["weekly"]),
        ("monthly", vec!["monthly"]),
    ];
    for (key, names) in sources {
        let mut src: Option<&Value> = None;
        for n in names {
            if let Some(v) = usage.get(n) {
                if v.is_object() {
                    src = Some(v);
                    break;
                }
            }
        }
        let src = match src {
            Some(s) => s,
            None => continue,
        };
        // usage.percent 是**已用**百分比（官方文档："how much of your usage limits you've used"；
        // 同作者 macOS 版 AIQuota 亦按 used 解读，remaining = 100 - used）。
        // 交叉验证：weekly(7天) 已用 6% ⊂ monthly(30天) 已用 97%，数学自洽；
        // 若反过来当成剩余，则 7 天用量(94%) > 30 天用量(3%)，数学上不成立。
        let mut pct = num_field(src, &["percent", "usagePercent"]);
        let reset = str_field(src, &["resetsAt", "resetAt"]);
        let status = str_field(src, &["status"]).map(|s| s.to_lowercase());
        if pct.is_none() && status.as_deref() == Some("rate-limited") {
            pct = Some(100.0);
        }
        if pct.is_none() && reset.is_none() {
            continue;
        }
        out.insert(
            key.to_string(),
            Win {
                percent: pct,
                used: None,
                limit: None,
                reset_at: reset,
                status,
            },
        );
    }
    out
}

pub fn fetch_opencode(section: &Value) -> Result<Fetched, FetchError> {
    let key = str_field(section, &["apiKey"]).unwrap_or_default();
    if key.trim().is_empty() {
        return Err(FetchError("未配置 API Key".into()));
    }
    let body = http_json(
        "https://opencode.ai/zen/go/v1/usage",
        &[("authorization", &format!("Bearer {}", key))],
        "GET",
        None,
    )?;
    Ok(Fetched {
        windows: parse_opencode(&body),
        balance: None,
        source: "api".into(),
        model: None,
        notes: Vec::new(),
    })
}

// ── Kimi ──

fn parse_kimi(body: &Value) -> BTreeMap<String, Win> {
    let mut out = BTreeMap::new();
    let root = match body {
        Value::Object(m) => {
            let has_ratio = m.contains_key("limit_5h") || m.contains_key("limit_month_total");
            if !has_ratio {
                if let Some(u) = m.get("usages") {
                    if u.is_object() {
                        u.clone()
                    } else {
                        body.clone()
                    }
                } else {
                    body.clone()
                }
            } else {
                body.clone()
            }
        }
        _ => return out,
    };

    // 比例路径
    let ratio_map = [
        ("limit_5h", "fiveHour"),
        ("limit_5H", "fiveHour"),
        ("limit_7d", "weekly"),
        ("limit_month_total", "monthly"),
        ("limit_month", "monthly"),
    ];
    for (src_key, win_key) in ratio_map {
        if out.contains_key(win_key) {
            continue;
        }
        let src = match root.get(src_key) {
            Some(s) if s.is_object() => s,
            _ => continue,
        };
        let r = match num_field(src, &["used_ratio"]) {
            Some(v) => v,
            None => continue,
        };
        let pct = if r <= 1.0 { r * 100.0 } else { r };
        let reset = str_field(src, &["reset_time", "resetTime"]);
        out.insert(
            win_key.to_string(),
            Win { percent: Some(pct), used: None, limit: None, reset_at: reset, status: None },
        );
    }

    // limits 数组路径
    if let Some(Value::Array(limits)) = root.get("limits") {
        for entry in limits {
            let win = match entry.get("window") {
                Some(w) if w.is_object() => w,
                _ => continue,
            };
            let dur = match num_field(win, &["duration"]) {
                Some(d) => d,
                None => continue,
            };
            let unit = str_field(win, &["timeUnit"]).unwrap_or_default().to_uppercase();
            let hours = if unit.contains("HOUR") {
                Some(dur)
            } else if unit.contains("MINUTE") {
                Some(dur / 60.0)
            } else if unit.contains("SECOND") {
                Some(dur / 3600.0)
            } else if unit.contains("DAY") {
                Some(dur * 24.0)
            } else {
                None
            };
            let hours = match hours {
                Some(h) => h,
                None => continue,
            };
            let key = if (4.5..=5.5).contains(&hours) {
                "fiveHour"
            } else if (156.0..=180.0).contains(&hours) {
                "weekly"
            } else if (648.0..=768.0).contains(&hours) {
                "monthly"
            } else {
                continue;
            };
            if out.contains_key(key) {
                continue;
            }
            let detail = match entry.get("detail") {
                Some(d) if d.is_object() => d,
                _ => continue,
            };
            let limit = num_field(detail, &["limit"]);
            let used = num_field(detail, &["used"]);
            let remaining = num_field(detail, &["remaining"]);
            let reset = str_field(detail, &["resetTime", "reset_time"]);
            let pct = match (limit, used) {
                (Some(l), Some(u)) if l > 0.0 => Some(u * 100.0 / l),
                (Some(l), None) if l > 0.0 => remaining.map(|rem| (l - rem) * 100.0 / l),
                _ => None,
            };
            let pct = match pct {
                Some(p) => p,
                None => continue,
            };
            let used_abs = used.or_else(|| limit.zip(remaining).map(|(l, rem)| l - rem));
            out.insert(
                key.to_string(),
                Win { percent: Some(pct), used: used_abs, limit, reset_at: reset, status: None },
            );
        }
    }
    out
}

pub fn fetch_kimi(section: &Value) -> Result<Fetched, FetchError> {
    let key = str_field(section, &["apiKey"]).unwrap_or_default();
    if key.trim().is_empty() {
        return Err(FetchError("未配置 API Key".into()));
    }
    let base = str_field(section, &["baseURL"]).unwrap_or_else(|| "https://api.kimi.com/coding/".into());
    let base = base.trim_end_matches('/');
    let url = if base.ends_with("/v1") {
        format!("{}/usages", base)
    } else {
        format!("{}/v1/usages", base)
    };
    let body = http_json(&url, &[("authorization", &format!("Bearer {}", key))], "GET", None)?;
    Ok(Fetched {
        windows: parse_kimi(&body),
        balance: None,
        source: "api".into(),
        model: None,
        notes: Vec::new(),
    })
}

// ── DeepSeek ──

pub fn fetch_deepseek(section: &Value) -> Result<Fetched, FetchError> {
    let key = str_field(section, &["apiKey"]).unwrap_or_default();
    if key.trim().is_empty() {
        return Err(FetchError("未配置 API Key".into()));
    }
    let body = http_json(
        "https://api.deepseek.com/user/balance",
        &[("authorization", &format!("Bearer {}", key))],
        "GET",
        None,
    )?;
    let mut entries = Vec::new();
    if let Some(Value::Array(infos)) = body.get("balance_infos") {
        for info in infos {
            let total = match num_field(info, &["total_balance"]) {
                Some(t) => t,
                None => continue,
            };
            entries.push(BalanceEntry {
                currency: str_field(info, &["currency"]).unwrap_or_default(),
                total: Some(total),
                granted: num_field(info, &["granted_balance"]),
                topped_up: num_field(info, &["topped_up_balance"]),
            });
        }
    }
    if entries.is_empty() {
        return Err(FetchError("余额接口无有效数据".into()));
    }
    Ok(Fetched {
        windows: BTreeMap::new(),
        balance: Some(Balance { entries, expiry: None }),
        source: "balance".into(),
        model: None,
        notes: Vec::new(),
    })
}

// ── OpenDesign Go（Vela 控制面） ──
//
// 鉴权：设备授权 / 桌面客户端签发的 controlKey（"vela_ctrl_..."），
// 不带 7 天 Cookie 的易过期问题。只读，只请求官方控制面。
const OPENDESIGN_API: &str = "https://amr-api.open-design.ai/api";

fn od_loose(v: &Value) -> Option<f64> {
    crate::http::loose_number(v)
}

/// 解析 preflight：5h / 7d 窗口 + balanceUsd。
fn parse_opendesign_preflight(body: &Value) -> (BTreeMap<String, Win>, Option<f64>) {
    let mut out = BTreeMap::new();
    let bal_usd = od_loose(body.get("balanceUsd").unwrap_or(&Value::Null));
    let plan = body.get("codingPlan");
    if let Some(plan) = plan {
        if let Some(Value::Array(wins)) = plan.get("windows") {
            for win in wins {
                let dur = match od_loose(win.get("durationSeconds").unwrap_or(&Value::Null)) {
                    Some(d) => d,
                    None => continue,
                };
                let key = if (dur - 18000.0).abs() < 60.0 {
                    "fiveHour"
                } else if (dur - 604800.0).abs() < 60.0 {
                    "weekly"
                } else {
                    continue;
                };
                let used = od_loose(win.get("usedCredits").unwrap_or(&Value::Null));
                let limit = od_loose(win.get("limitCredits").unwrap_or(&Value::Null));
                let remaining = od_loose(win.get("remainingCredits").unwrap_or(&Value::Null));
                let used = used.or_else(|| limit.zip(remaining).map(|(l, r)| l - r));
                let (used, limit) = match (used, limit) {
                    (Some(u), Some(l)) if l > 0.0 => (u, l),
                    _ => continue,
                };
                let pct = (used * 100.0 / limit).clamp(0.0, 100.0);
                let reset = crate::http::str_field(win, &["resetsAt", "resetAt"]);
                out.insert(
                    key.to_string(),
                    Win {
                        percent: Some(pct),
                        used: Some(used),
                        limit: Some(limit),
                        reset_at: reset,
                        status: None,
                    },
                );
            }
        }
        if out.is_empty() {
            if let Some(Value::Array(wins)) = plan.get("windows") {
                if let Some(first) = wins.first() {
                    if let Some(d) = od_loose(first.get("durationSeconds").unwrap_or(&Value::Null)) {
                        if let (Some(u), Some(l)) = (
                            od_loose(first.get("usedCredits").unwrap_or(&Value::Null)),
                            od_loose(first.get("limitCredits").unwrap_or(&Value::Null)),
                        ) {
                            if l > 0.0 {
                                out.insert(
                                    "fiveHour".into(),
                                    Win { percent: Some((u * 100.0 / l).clamp(0.0, 100.0)), used: Some(u), limit: Some(l), reset_at: crate::http::str_field(first, &["resetsAt"]), status: None },
                                );
                            }
                        }
                        let _ = d;
                    }
                }
            }
        }
    }
    (out, bal_usd)
}

/// 请求 OpenDesign Go 用量（preflight）+ 钱包余额。
pub fn fetch_opendesign(section: &Value) -> Result<Fetched, FetchError> {
    let ck = str_field(section, &["controlKey"]).unwrap_or_default();
    if ck.trim().is_empty() {
        return Err(FetchError("未授权（缺少 controlKey）".into()));
    }
    let auth = format!("Bearer {}", ck.trim());
    let hdrs = [("authorization", auth.as_str())];
    // 1) 当前工作区 ID
    let cur = crate::http::http_json(&format!("{}/v1/workspaces/current", OPENDESIGN_API), &hdrs, "GET", None)?;
    let wid = crate::http::str_field(&cur, &["activeWorkspaceId", "workspaceId", "id"])
        .or_else(|| cur.get("workspace").and_then(|w| crate::http::str_field(w, &["id", "workspaceId"])))
        .unwrap_or_default();
    if wid.is_empty() {
        return Err(FetchError("无法确定工作区 ID".into()));
    }
    // 2) preflight：5h/7d + balanceUsd
    let pf = crate::http::http_json(
        &format!("{}/v1/workspaces/{}/billing/preflight", OPENDESIGN_API, wid),
        &hdrs,
        "GET",
        None,
    )?;
    let (windows, bal_usd) = parse_opendesign_preflight(&pf);
    if windows.is_empty() && bal_usd.is_none() {
        return Err(FetchError("用量接口未返回窗口数据".into()));
    }
    // 3) 钱包余额（独立端点是最权威口径；失败则退回 preflight.balanceUsd）
    let wallet = crate::http::http_json(&format!("{}/v1/wallet/balance", OPENDESIGN_API), &hdrs, "GET", None)
        .ok()
        .and_then(|b| od_loose(b.get("balanceUsd").unwrap_or(&Value::Null)));
    let final_usd = wallet.or(bal_usd);
    let balance = final_usd.map(|v| {
        Balance {
            entries: vec![BalanceEntry {
                currency: "USD".into(),
                total: Some(v),
                granted: None,
                topped_up: None,
            }],
            expiry: None,
        }
    });
    Ok(Fetched {
        windows,
        balance,
        source: "api".into(),
        model: None,
        notes: Vec::new(),
    })
}
// ── WorkBuddy（腾讯 AI IDE）积分 ──
//
// 凭据来自本机 WorkBuddy 登录信息文件（见 wbauth.rs）：本地解密取 accessToken，
// 既不落 config 明文，也不写日志。
// 接口：POST {domain}/billing/meter/get-user-resource-summary
//   data.TotalCredits = 当前周期剩余积分；data.Packages[] 里是各套餐的额度明细。
// 网关会按 User-Agent 判定来客，所以必须显式带 UA（默认 UA 会被 403 拦下）。

pub fn fetch_workbuddy(section: &Value) -> Result<Fetched, FetchError> {
    let auth = crate::wbauth::load(section).map_err(FetchError)?;
    let url = format!(
        "https://{}{}",
        auth.domain, "/billing/meter/get-user-resource-summary"
    );
    let bearer = format!("Bearer {}", auth.token);
    let body = http_json(
        &url,
        &[
            ("authorization", bearer.as_str()),
            ("x-user-id", auth.uid.as_str()),
            ("x-domain", auth.domain.as_str()),
            ("user-agent", "WorkBuddy/Desktop"),
            ("accept-language", "zh"),
        ],
        "POST",
        Some("{}"),
    )?;
    let data = match body.get("data") {
        Some(d) if d.is_object() => d,
        _ => return Err(FetchError("积分接口无有效数据".into())),
    };
    let remain = match num_field(data, &["TotalCredits"]) {
        Some(v) if v >= 0.0 => v,
        _ => return Err(FetchError("积分接口未返回剩余积分".into())),
    };
    let total: f64 = data
        .get("Packages")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|p| num_field(p, &["CycleTotalCapacity"]))
                .sum()
        })
        .unwrap_or(0.0);
    let plan = str_field(data, &["SubscriptionPackageName"]).unwrap_or_default();
    let mut desc: Vec<String> = Vec::new();
    if !plan.is_empty() {
        desc.push(plan);
    }
    if total > 0.0 {
        desc.push(format!("共 {} 积分", total.round() as i64));
    }
    let notes = if desc.is_empty() {
        Vec::new()
    } else {
        vec![desc.join(" · ")]
    };
    let balance = Balance {
        entries: vec![BalanceEntry {
            currency: "credits".into(),
            total: Some(remain),
            granted: None,
            topped_up: None,
        }],
        expiry: None,
    };
    Ok(Fetched {
        windows: BTreeMap::new(),
        balance: Some(balance),
        source: "api".into(),
        model: None,
        notes,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_percent_is_used_as_is() {
        // 官方 usage.percent 是**已用**百分比：weekly(7天) 6% ⊂ monthly(30天) 97%，自洽。
        // 反过来解读（当成剩余）会导致 7 天用量 > 30 天用量，数学上不成立。
        let body: serde_json::Value = serde_json::from_str(
            r#"{"usage":{"monthly":{"percent":97,"resetsAt":"2027-01-03T01:55:59.000Z","status":"ok"},"rolling":{"percent":2,"resetsAt":"2026-12-28T10:04:34.000Z","status":"ok"},"weekly":{"percent":6,"resetsAt":"2027-01-04T00:00:00.000Z","status":"ok"}}}"#,
        )
        .unwrap();
        let wins = parse_opencode(&body);
        assert_eq!(wins.get("fiveHour").and_then(|w| w.percent), Some(2.0));
        assert_eq!(wins.get("weekly").and_then(|w| w.percent), Some(6.0));
        assert_eq!(wins.get("monthly").and_then(|w| w.percent), Some(97.0));
    }
}