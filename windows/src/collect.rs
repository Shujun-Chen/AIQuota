//! 汇总入口：并行抓取所有订阅，排序，产出统一的 Subscription 列表。
//!
//! 与 Python 版 usage_widget.py 的 collect() / order_subscriptions() 对应。

use crate::config::load_config_safe;
use crate::fetch::{fetch_deepseek, fetch_kimi, fetch_opencode, fetch_opendesign, fetch_workbuddy};
use crate::http::str_field;
use crate::mm_credit::fetch_minimax_balance;
use crate::mm_util::{data_dirs, truncate};
use crate::mm_window::fetch_minimax_windows;
use crate::model::{Fetched, Subscription};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// 排序用的 GB2312 声母带（汉字一级区，按拼音排列）。
const PINYIN_BANDS: [(char, u32); 23] = [
    ('A', 0xB0A1), ('B', 0xB0C5), ('C', 0xB2C1), ('D', 0xB4EE),
    ('E', 0xB6EA), ('F', 0xB7A2), ('G', 0xB8C1), ('H', 0xB9FE),
    ('J', 0xBBBA), ('K', 0xBFA6), ('L', 0xC0AC), ('M', 0xC2E8),
    ('N', 0xC4C3), ('O', 0xC5B6), ('P', 0xC5BE), ('Q', 0xC6DA),
    ('R', 0xC8BB), ('S', 0xC8F6), ('T', 0xCBFD), ('W', 0xCDDA),
    ('X', 0xCEF4), ('Y', 0xD1B9), ('Z', 0xD4D1),
];

/// 汉字的 GB2312 声母（一级区按拼音排；非一级区返回 '#'）。
fn gb2312_initial(ch: char) -> char {
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    // GB2312 双字节：先转 GBK 再判断（GBK 的汉字区与 GB2312 一级区兼容）
    let (gbk, had_errors) = {
        let (cow, _, err) = encoding_rs::GBK.encode(s);
        (cow.into_owned(), err)
    };
    if had_errors {
        return '#';
    }
    if gbk.len() != 2 {
        return '#';
    }
    let code = ((gbk[0] as u32) << 8) | gbk[1] as u32;
    if !(0xB0A1..=0xD7F9).contains(&code) {
        return '#';
    }
    let mut out = '#';
    for (letter, start) in PINYIN_BANDS.iter() {
        if code >= *start {
            out = *letter;
        }
    }
    out
}

/// 标题 → 首字母序列。
pub fn initials(title: &str) -> String {
    let mut out = String::new();
    for ch in title.trim().chars() {
        if ch.is_ascii() && ch.is_alphabetic() {
            out.push(ch.to_ascii_uppercase());
        } else if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            out.push(gb2312_initial(ch));
        } else if ch.is_ascii_digit() {
            out.push(ch);
        }
    }
    out
}

/// 排序键：(层级, 首字母序列, 原串)。
pub fn sort_key(title: &str) -> (u8, String, String) {
    let t = title.trim();
    let seq = initials(t);
    if seq.is_empty() {
        return (2, String::new(), t.to_string());
    }
    if seq.starts_with('#') {
        return (1, seq, t.to_string());
    }
    (0, seq, t.to_string())
}

/// 纯余额订阅（成功且只有金额）。
fn is_plain_balance(sub: &Subscription) -> bool {
    if !sub.ok {
        return false;
    }
    if !sub.windows.is_empty() {
        return false;
    }
    sub.balance
        .as_ref()
        .map(|b| b.entries.iter().any(|e| e.total.is_some()))
        .unwrap_or(false)
}

/// 纯余额 kind（不看成败，位置固定）。
fn is_balance_only_kind(sub: &Subscription) -> bool {
    crate::render::BALANCE_ONLY_KINDS.contains(&sub.kind.as_str())
}

/// 用户在 config.json 的 "order" 里指定的订阅次序（可以写 id 或 kind）。
/// 空表示没设置，走默认的标题拼音排序。
pub fn user_order(cfg: &Value) -> Vec<String> {
    cfg.get("order")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// 按用户指定次序排序：列出来的按列表顺序在前，没列出的按默认规则排在后面。
/// 圆环条与弹窗共用这一个顺序，所以两边永远一致。
pub fn order_subscriptions_with(mut data: Vec<Subscription>, order: &[String]) -> Vec<Subscription> {
    if order.is_empty() {
        return order_subscriptions(data);
    }
    data.sort_by(|a, b| {
        let ka = order.iter().position(|o| o == &a.id || o == &a.kind).unwrap_or(usize::MAX);
        let kb = order.iter().position(|o| o == &b.id || o == &b.kind).unwrap_or(usize::MAX);
        ka.cmp(&kb).then_with(|| sort_key(&a.title).cmp(&sort_key(&b.title)))
    });
    data
}

/// 排序：纯余额订阅压到最右，位置不跟成败变。
pub fn order_subscriptions(mut data: Vec<Subscription>) -> Vec<Subscription> {
    let mut rings: Vec<Subscription> = Vec::new();
    let mut tail: Vec<Subscription> = Vec::new();
    for sub in data.drain(..) {
        if is_plain_balance(&sub) || is_balance_only_kind(&sub) {
            tail.push(sub);
        } else {
            rings.push(sub);
        }
    }
    rings.sort_by(|a, b| sort_key(&a.title).cmp(&sort_key(&b.title)));
    tail.sort_by(|a, b| sort_key(&a.title).cmp(&sort_key(&b.title)));
    rings.extend(tail);
    rings
}

/// 抓单个订阅。
fn collect_one(item: &Value, cfg: &Value) -> Option<Subscription> {
    let kind = item.get("kind").and_then(|v| v.as_str())?.to_string();
    let section_name = match kind.as_str() {
        "opencode" => "opencode",
        "kimi-coding" => "kimi",
        "deepseek-balance" => "deepseek",
        "minimax-credits" => "minimax",
        "opendesign-plan" => "opendesign",
        "workbuddy-credits" => "workbuddy",
        _ => return None,
    };
    let section = cfg.get(section_name).cloned().unwrap_or(Value::Null);
    let id = item.get("id").and_then(|v| v.as_str()).unwrap_or(&kind).to_string();
    let title = item.get("title").and_then(|v| v.as_str()).unwrap_or(&kind).to_string();
    let mut sub = Subscription { id, title, kind: kind.clone(), ..Default::default() };
    let result: Result<Fetched, crate::http::FetchError> = match kind.as_str() {
        "opencode" => fetch_opencode(&section),
        "kimi-coding" => fetch_kimi(&section),
        "deepseek-balance" => fetch_deepseek(&section),
        "opendesign-plan" => fetch_opendesign(&section),
        "workbuddy-credits" => fetch_workbuddy(&section),
        "minimax-credits" => {
            let auth_dirs: Vec<String> = section
                .get("authDirs")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let dirs = data_dirs(&auth_dirs);
            // 窗口与积分各自独立降级
            let mut notes: Vec<String> = Vec::new();
            let mut windows = BTreeMap::new();
            let mut model = None;
            let mut source = String::new();
            match fetch_minimax_windows(&section, &dirs) {
                Ok((w, m, s)) => {
                    windows = w;
                    model = m;
                    source = s;
                }
                Err(e) => notes.push(format!("窗口不可用：{}", truncate(&e.0, 120))),
            }
            let mut balance = None;
            match fetch_minimax_balance(&section, &dirs) {
                Ok(b) => balance = b,
                Err(e) => notes.push(format!("积分不可用：{}", truncate(&e.0, 120))),
            }
            if windows.is_empty() && balance.is_none() {
                let msg = if notes.is_empty() { "无可用数据".to_string() } else { notes.join("；") };
                Err(crate::http::FetchError(msg))
            } else {
                Ok(Fetched { windows, balance, source, model, notes })
            }
        }
        _ => return None,
    };
    match result {
        Ok(f) => {
            sub.windows = f.windows;
            sub.balance = f.balance;
            sub.ok = true;
            sub.error = None;
            sub.source = f.source;
            sub.model = f.model;
            sub.notes = f.notes;
        }
        Err(e) => {
            sub.ok = false;
            sub.error = Some(truncate(&e.0, 160));
            sub.source = String::new();
        }
    }
    Some(sub)
}

/// 并行抓取所有订阅并排序。
pub fn collect(cfg: &Value) -> Vec<Subscription> {
    let subs = match cfg.get("subscriptions").and_then(|v| v.as_array()) {
        Some(a) => a.clone(),
        None => return Vec::new(),
    };
    // hidden:true 的订阅不取数、不显示、不占环位（配置段保留，便于以后重新开启）
    let subs: Vec<Value> = subs
        .into_iter()
        .filter(|it| !it.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false))
        .collect();
    if subs.is_empty() {
        return Vec::new();
    }
    let order = user_order(&cfg);
    let cfg = Arc::new(cfg.clone());
    let handles: Vec<_> = subs
        .iter()
        .map(|item| {
            let cfg = Arc::clone(&cfg);
            let item = item.clone();
            std::thread::spawn(move || collect_one(&item, &cfg))
        })
        .collect();
    let mut out: Vec<Subscription> = Vec::new();
    for h in handles {
        if let Ok(Some(s)) = h.join() {
            out.push(s);
        }
    }
    order_subscriptions_with(out, &order)
}

/// 读取配置并抓取（供后台线程使用）。
pub fn collect_with_config() -> (Vec<Subscription>, Option<String>) {
    let (cfg, err) = load_config_safe();
    if let Some(e) = err {
        return (Vec::new(), Some(e));
    }
    (collect(&cfg), None)
}

#[allow(dead_code)]
fn _unused(_: &str) -> Option<String> {
    str_field(&Value::Null, &["x"])
}