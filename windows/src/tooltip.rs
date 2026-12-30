//! tooltip 内容构建：把订阅数据变成结构化卡片模型。
//!
//! 与 Python 版 usage_widget.py 的 build_tooltip 对应。

use crate::model::{Subscription, TipBlock, TipModel, TipRow, TokenStats};
use crate::tokens::TokenSeries;

const LABEL: [(&str, &str); 3] = [
    ("fiveHour", "5h"),
    ("weekly", "周"),
    ("monthly", "月"),
];

/// 百分比格式化：整数不带小数，否则两位。
pub fn fmt_pct(p: Option<f64>) -> String {
    let p = match p {
        Some(v) => v,
        None => return "-".into(),
    };
    let r = (p * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}%", r.round() as i64)
    } else {
        format!("{}%", r)
    }
}

/// 千分位数字。
pub fn fmt_num(n: f64, nd: usize) -> String {
    let s = format!("{:.*}", nd, n);
    let neg = s.starts_with('-');
    let body = if neg { &s[1..] } else { &s[..] };
    let (int_part, frac) = match body.split_once('.') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (body.to_string(), None),
    };
    let mut grouped = String::new();
    let digits: Vec<char> = int_part.chars().collect();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(*c);
    }
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(f) = frac {
        out.push('.');
        out.push_str(&f);
    }
    out
}

/// 解析 ISO 时间（Z 或 +00:00），返回毫秒时间戳。
fn parse_iso_ms(s: &str) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse::<i64>().ok() };
    let y = num(0, 4)?;
    let mo = num(5, 7)? as u32;
    let d = num(8, 10)? as u32;
    let h = num(11, 13)?;
    let mi = num(14, 16)?;
    let se = num(17, 19)?;
    let days = days_from_civil(y, mo, d);
    let mut secs = days * 86_400 + h * 3600 + mi * 60 + se;
    let rest = &s[19..];
    if rest.starts_with('+') || rest.starts_with('-') {
        if rest.len() >= 6 {
            let sign = if rest.starts_with('+') { 1 } else { -1 };
            let oh: i64 = rest[1..3].parse().ok()?;
            let om: i64 = rest[4..6].parse().ok()?;
            secs -= sign * (oh * 3600 + om * 60);
        }
    }
    Some(secs * 1000)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// 距现在的提示文案。
pub fn reset_hint(iso: &str) -> String {
    let target = match parse_iso_ms(iso) {
        Some(t) => t,
        None => return String::new(),
    };
    let now = crate::mm_util::now_ms();
    let diff = target - now;
    if diff <= 0 {
        return "已重置".into();
    }
    let mins = diff / 60_000;
    let days = mins / 1440;
    let hours = (mins % 1440) / 60;
    let m = mins % 60;
    // 紧凑写法：去掉重复的「后重置」废字，宽度减半，降低视觉噪音
    if days > 0 {
        if hours > 0 {
            return format!("{}天{}时", days, hours);
        }
        return format!("{}天", days);
    }
    if hours > 0 {
        if m > 0 {
            return format!("{}时{}分", hours, m);
        }
        return format!("{}时", hours);
    }
    format!("{}分", m)
}

/// 本地日期格式化（YYYY-MM-DD）。
pub fn stamp_date(ms: i64) -> String {
    let secs = ms / 1000 + crate::mm_util::local_offset_seconds(ms / 1000);
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// 窗口行的 key 顺序：ORDER 优先，其余追加。
fn window_keys(sub: &Subscription) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for k in crate::render::ORDER.iter() {
        if sub.windows.contains_key(*k) {
            keys.push((*k).to_string());
        }
    }
    for k in sub.windows.keys() {
        if !crate::render::ORDER.contains(&k.as_str()) {
            keys.push(k.clone());
        }
    }
    keys
}

/// 窗口标签。
fn window_label(key: &str) -> String {
    for (name, label) in LABEL.iter() {
        if *name == key {
            return label.to_string();
        }
    }
    key.to_string()
}

/// 订阅 kind → Token 统计里的 provider 标签（用于取 7 日折线数据）。
fn provider_for_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "kimi-coding" => Some("Kimi"),
        "opendesign-plan" => Some("OpenDesign"),
        "opencode" | "opencode-go" => Some("OpenCode"),
        "minimax-credits" | "minimax" => Some("MiniMax"),
        _ => None,
    }
}

/// 订阅 kind → 官方图标 kind（与本体徽章一致）。
fn icon_for_kind(kind: &str) -> &'static str {
    match kind {
        "kimi-coding" => "kimi-coding",
        "opendesign-plan" => "opendesign-plan",
        "deepseek-balance" | "deepseek" => "deepseek-balance",
        "opencode" | "opencode-go" => "opencode",
        "minimax-credits" | "minimax" => "minimax-credits",
        _ => "",
    }
}

/// 窗口已用百分比显示：整数不带小数，非整数保留一位小数（如 60.6% / 28.1%），
/// 避免 60.64% 这类小数位数参差导致数字列跳动。
fn fmt_win_pct(p: Option<f64>) -> String {
    match p {
        None => "—".into(),
        Some(v) => {
            let r = (v * 10.0).round() / 10.0;
            if (r - r.round()).abs() < 1e-6 {
                format!("{}%", r.round() as i64)
            } else {
                format!("{:.1}%", r)
            }
        }
    }
}

/// 紧凑倒计时：去掉汉字单位，用 4天3h / 1h24m / 45m 的短格式。
fn compact_reset(iso: &str) -> String {
    let s = reset_hint(iso);
    if s.is_empty() || s == "已重置" {
        return s;
    }
    s.replace("天", "d")
        .replace("时", "h")
        .replace("分", "m")
}

/// Token 数紧凑写法：统一精度，避免 6510.6万 这类过长数字。
fn fmt_tok(n: i64) -> String {
    let f = n as f64;
    if f >= 1e8 {
        return format!("{:.2}亿", f / 1e8);
    }
    if f >= 1e4 {
        let v = f / 1e4;
        if v >= 1000.0 {
            return format!("{:.0}万", v);
        }
        return format!("{:.1}万", v);
    }
    format!("{}", n)
}

/// 构建 tooltip 模型。
pub fn build_tooltip(
    data: &[Subscription],
    error: Option<&str>,
    last_fetch: Option<i64>,
    tokens: Option<&TokenStats>,
    series: &TokenSeries,
) -> TipModel {
    let mut model = TipModel::default();
    if let Some(e) = error {
        model.blocks.push(TipBlock {
            title: "读取失败".into(),
            kind: "normal".into(),
            lines: vec![e.chars().take(160).collect()],
            ..Default::default()
        });
    } else if data.is_empty() {
        model.blocks.push(TipBlock {
            title: "未配置订阅".into(),
            kind: "normal".into(),
            lines: vec!["编辑 config.json".into()],
            ..Default::default()
        });
    } else {
        for sub in data {
            let mut block = TipBlock {
                title: sub.title.clone(),
                icon: icon_for_kind(&sub.kind).to_string(),
                kind: "normal".into(),
                subtitle: String::new(),
                headline: String::new(),
                headline_used: None,
                rows: vec![],
                lines: vec![],
                series: provider_for_kind(&sub.kind)
                    .and_then(|p| series.get(p).cloned())
                    .unwrap_or_default(),
            };
            if let Some(e) = &sub.error {
                let msg: String = e.chars().take(140).collect();
                block.lines.push(format!("获取失败：{}", msg));
                model.blocks.push(block);
                continue;
            }

            for key in window_keys(sub) {
                let win = match sub.windows.get(&key) {
                    Some(w) => w,
                    None => continue,
                };
                let used = win.percent.map(|p| p.clamp(0.0, 100.0));
                let limited = win.status.as_deref() == Some("rate-limited");
                let note = if limited {
                    "已限流".into()
                } else if let Some(r) = &win.reset_at {
                    compact_reset(r)
                } else {
                    String::new()
                };
                if used.map(|u| u > block.headline_used.unwrap_or(-1.0)).unwrap_or(false) {
                    block.headline_used = used;
                    block.headline = fmt_win_pct(used);
                }
                block.rows.push(TipRow {
                    label: window_label(&key),
                    value: fmt_win_pct(used),
                    note,
                    used,
                    fill: used,
                    is_group: false,
                });
            }

            // 余额：纯余额订阅放标题右侧琥珀色数字；带窗口的订阅放独立行并统一右对齐数值列
            let mut cash_bits: Vec<String> = Vec::new();
            if let Some(bal) = &sub.balance {
                for en in &bal.entries {
                    let total = match en.total {
                        Some(t) => t,
                        None => continue,
                    };
                    if en.currency == "credits" {
                        if block.subtitle.is_empty() {
                            block.subtitle = format!("积分 {}", fmt_num(total, 0));
                        }
                        if let Some(ex) = &bal.expiry {
                            let mut parts: Vec<String> = Vec::new();
                            if ex.expiring_near > 0.0 {
                                parts.push(format!("30 天内到期 {} 积分", fmt_num(ex.expiring_near, 0)));
                            }
                            if let Some(e) = ex.earliest {
                                let full = stamp_date(e);
                                let short = full.get(5..).unwrap_or(&full);
                                parts.push(format!("最近 {}", short));
                            }
                            if !parts.is_empty() {
                                block.lines.push(parts.join(" · "));
                            }
                        }
                    } else {
                        let cur = match en.currency.as_str() {
                            "CNY" => "¥",
                            "USD" => "$",
                            _ => "",
                        };
                        cash_bits.push(format!("{}{}", cur, fmt_num(total, 2)));
                    }
                }
            }
            if !cash_bits.is_empty() {
                let txt = cash_bits.join(" / ");
                if block.rows.is_empty() && block.subtitle.is_empty() {
                    block.subtitle = format!("余额 {}", txt);
                } else {
                    for c in cash_bits {
                        block.rows.push(TipRow {
                            label: "余额".into(),
                            value: c,
                            note: String::new(),
                            used: None,
                            fill: None,
                            is_group: false,
                        });
                    }
                }
            }

            for note in &sub.notes {
                let msg: String = note.chars().take(140).collect();
                block.lines.push(msg);
            }
            // 纯余额订阅（无窗口、无备注、只有金额）：改为独立的底部余额条展示
            if !block.rows.iter().any(|r| r.fill.is_some()) && !block.subtitle.is_empty() && !block.icon.is_empty() {
                // 没有额度窗口、只有金额/积分：走卡片底部的紧凑条目，不占大胶囊。
                // （有错误备注的余额类也归到这里，备注以小字列在条目下方）
                block.kind = "balance".into();
            }
            model.blocks.push(block);
        }

        // 今日 Token 块：总量在标题右侧；下面按「调用端 → 模型/供应商」两级分组，
        // 备注列显示占总量的百分比，数值列统一右对齐。
        if let Some(t) = tokens {
            if t.total > 0 {
                let mut rows: Vec<TipRow> = Vec::new();
                for g in &t.groups {
                    if g.subtotal <= 0 {
                        continue;
                    }
                    rows.push(TipRow {
                        label: g.source.clone(),
                        value: fmt_tok(g.subtotal),
                        note: format!("{:.0}%", g.subtotal as f64 / t.total as f64 * 100.0),
                        used: None,
                        fill: None,
                        is_group: true,
                    });
                    for (label, n) in &g.items {
                        if *n <= 0 {
                            continue;
                        }
                        rows.push(TipRow {
                            label: label.clone(),
                            value: fmt_tok(*n),
                            note: format!("{:.0}%", *n as f64 / t.total as f64 * 100.0),
                            used: None,
                            fill: None,
                            is_group: false,
                        });
                    }
                }
                model.blocks.push(TipBlock {
                    title: "今日 Token".into(),
                    icon: String::new(),
                    kind: "token".into(),
                    subtitle: String::new(),
                    headline: fmt_tok(t.total),
                    headline_used: None,
                    rows,
                    lines: Vec::new(),
                    series: Vec::new(),
                });
            }
        }
    }

    if let Some(ts) = last_fetch {
        let secs = ts / 1000 + crate::mm_util::local_offset_seconds(ts / 1000);
        let rem = secs.rem_euclid(86_400);
        let hh = rem / 3600;
        let mi = (rem % 3600) / 60;
        model.footer = format!("更新于 {:02}:{:02}", hh, mi);
    }
    model
}