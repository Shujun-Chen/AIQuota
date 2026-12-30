//! 今日 Token 统计：读 MCode 自己的 SQLite 账本。
//!
//! 与 Python 版 usage_widget.py 的 collect_daily_tokens 对应：
//!   - 候选库 <dataDir>/v2/sqlite/runtime-state.sqlite，按 max(ts) 选最新活跃库
//!   - 口径 = input + output + reasoning + cache_read + cache_write（含缓存读写）
//!   - model 前缀映射到订阅标签

use crate::mm_util::{data_dirs, now_ms};
use crate::model::{TokenGroup, TokenStats};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::PathBuf;

const MCODE_TOKEN_PROVIDERS: [(&str, &str); 6] = [
    ("minimax", "MiniMax"),
    ("opencode-go", "OpenCode"),
    ("opencode", "OpenCode"),
    ("provider-a88a42", "Kimi"),
    ("kimi-code", "Kimi"),
    ("opendesign", "OpenDesign"),
];

/// model 前缀 → provider。
fn model_provider(model: &str) -> String {
    let s = model.trim();
    let s = s.strip_prefix("custom_provider:").unwrap_or(s);
    let head = match s.split('/').next() {
        Some(h) => h,
        None => s,
    };
    if head.is_empty() {
        "未知".to_string()
    } else {
        head.to_string()
    }
}

/// provider → 显示标签。
fn provider_label(provider: &str) -> String {
    for (k, v) in MCODE_TOKEN_PROVIDERS {
        if provider == k {
            return v.to_string();
        }
    }
    if provider.is_empty() {
        "其它".to_string()
    } else {
        provider.to_string()
    }
}

/// 候选账本库路径。
fn candidate_dbs(dirs: &[PathBuf]) -> Vec<PathBuf> {
    dirs.iter()
        .map(|d| d.join("v2").join("sqlite").join("runtime-state.sqlite"))
        .filter(|p| p.exists())
        .collect()
}

/// 只读打开账本，并把 SQLite 页缓存限制在 256 KB（默认 2~8 MB 对小挂件太浪费）。
fn open_ro(dsn: &str) -> Option<Connection> {
    let conn = Connection::open_with_flags(dsn, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI).ok()?;
    let _ = conn.execute_batch("PRAGMA cache_size = -256;");
    Some(conn)
}

/// 选出最新活跃的账本（max(ts) 最大者）。
fn pick_db(dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut best: Option<(i64, PathBuf)> = None;
    for p in candidate_dbs(dirs) {
        let dsn = format!("file:{}?mode=ro", p.to_string_lossy().replace('\\', "/"));
        let conn = match open_ro(&dsn) {
            Some(c) => c,
            None => continue,
        };
        let mx: Option<i64> = conn
            .query_row("select max(ts) from local_runtime_token_usage", [], |r| r.get(0))
            .ok()
            .flatten();
        let mx = match mx {
            Some(v) => v,
            None => continue,
        };
        if best.as_ref().map(|(v, _)| mx > *v).unwrap_or(true) {
            best = Some((mx, p.clone()));
        }
    }
    best.map(|(_, p)| p)
}

/// 今天 0 点的毫秒时间戳（本地时区）。
fn day_start_ms() -> i64 {
    let secs = now_ms() / 1000;
    let off = crate::mm_util::local_offset_seconds(secs);
    let local_secs = secs + off;
    let local_day = local_secs.div_euclid(86_400);
    (local_day * 86_400 - off) * 1000
}

/// 递归收集 Kimi Code 会话日志（wire.jsonl）。
fn collect_wire_files(dir: &std::path::Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth == 0 {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_wire_files(&p, out, depth - 1);
        } else if p.file_name().map(|n| n == "wire.jsonl").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// 统计 Kimi Code 桌面端的 token 用量，按 (provider 标签, 本地日) 分桶
/// （只读 `~/.kimi-code` 下 wire.jsonl）。
///
/// 口径：`usage.record` 且 `usageScope == "turn"` 的逐次记录
/// （session 为汇总、prediction 为预测，计入会重复）。
/// 流式逐行读取，避免整份 10MB+ 日志读入内存。
fn kimi_code_tokens_by_day(start_ms: i64) -> HashMap<(String, i64), i64> {
    let mut out: HashMap<(String, i64), i64> = HashMap::new();
    let home = match std::env::var("USERPROFILE") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => return out,
    };
    let root = home.join(".kimi-code").join("sessions");
    let mut files: Vec<PathBuf> = Vec::new();
    collect_wire_files(&root, &mut files, 6);
    for f in files {
        let meta = match std::fs::metadata(&f) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        // 一小时内有改动才可能含今日新记录
        if mtime < start_ms - 3_600_000 {
            continue;
        }
        let file = match std::fs::File::open(&f) {
            Ok(x) => x,
            Err(_) => continue,
        };
        let mut reader = std::io::BufReader::with_capacity(64 * 1024, file);
        let mut line = String::new();
        loop {
            line.clear();
            match std::io::BufRead::read_line(&mut reader, &mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(_) => break,
            }
            if !line.contains("usage.record") {
                if line.capacity() > 1024 * 1024 {
                    line = String::new();
                }
                continue;
            }
            let v: serde_json::Value = match serde_json::from_str(&line) {
                Ok(x) => x,
                Err(_) => {
                    if line.capacity() > 1024 * 1024 {
                        line = String::new();
                    }
                    continue;
                }
            };
            if line.capacity() > 1024 * 1024 {
                line = String::new();
            }
            if v.get("type").and_then(|x| x.as_str()) != Some("usage.record") {
                continue;
            }
            if v.get("usageScope").and_then(|x| x.as_str()) != Some("turn") {
                continue;
            }
            let ts = v.get("time").and_then(|x| x.as_i64()).unwrap_or(0);
            if ts < start_ms {
                continue;
            }
            let model = match v.get("model").and_then(|x| x.as_str()) {
                Some(m) => m,
                None => continue,
            };
            let u = match v.get("usage") {
                Some(u) => u,
                None => continue,
            };
            let n: i64 = ["inputOther", "output", "inputCacheRead", "inputCacheCreation"]
                .iter()
                .map(|k| u.get(*k).and_then(|x| x.as_i64()).unwrap_or(0))
                .sum();
            if n <= 0 {
                continue;
            }
            let label = provider_label(&model_provider(model));
            let day = local_day_index(ts);
            *out.entry((label, day)).or_insert(0) += n;
        }
    }
    out
}

/// Kimi Code 今日 token（按 provider 标签汇总）。
fn kimi_code_daily_tokens(start_ms: i64) -> HashMap<String, i64> {
    let today = local_day_index(start_ms);
    let mut out: HashMap<String, i64> = HashMap::new();
    for ((label, day), n) in kimi_code_tokens_by_day(start_ms) {
        if day == today {
            *out.entry(label).or_insert(0) += n;
        }
    }
    out
}

/// 本地日序号：(ts + 时区偏移) / 一天毫秒。
fn local_day_index(ts_ms: i64) -> i64 {
    let off_ms = crate::mm_util::local_offset_seconds(ts_ms / 1000) * 1000;
    (ts_ms + off_ms).div_euclid(86_400_000)
}

/// 每个 provider 的每日用量序列（按天，最早在前）。
pub type TokenSeries = HashMap<String, Vec<f64>>;

/// 折线图数据：近 days 天每天的 token 用量（provider 标签 → 每日序列）。
///
/// 数据来源与「今日 Token 明细」一致：MCode 自己的 SQLite 账本 + Kimi Code 桌面端日志。
/// 某天没有用量记 0（有那天就画那天的 0，不留空）。
pub fn collect_token_series(days: i64, auth_dirs: &[String]) -> TokenSeries {
    let n = days.max(1) as usize;
    let today = local_day_index(now_ms());
    let off_ms = crate::mm_util::local_offset_seconds(now_ms() / 1000) * 1000;
    let mut out: TokenSeries = HashMap::new();
    {
        let mut push = |label: &str, day: i64, tokens: i64| {
            if tokens <= 0 {
                return;
            }
            let pos = today - day; // 0 = 今天
            if pos < 0 || pos >= days {
                return;
            }
            let idx = (days - 1 - pos) as usize; // 最早在前
            let e = out.entry(label.to_string()).or_insert_with(|| vec![0.0; n]);
            e[idx] += tokens as f64;
        };
        // MCode 账本：一次 SQL 按 (天, 模型) 聚合，有 ts 索引，毫秒级
        if let Some(db) = pick_db(&data_dirs(auth_dirs)) {
            let dsn = format!("file:{}?mode=ro", db.to_string_lossy().replace('\\', "/"));
            if let Some(conn) = open_ro(&dsn) {
                let start = (today - days + 1) * 86_400_000 - off_ms;
                let sql = concat!(
                    "select ((ts + ?2) / 86400000) as day, model, sum(coalesce(input_tokens,0)+coalesce(output_tokens,0)",
                    "+coalesce(reasoning_tokens,0)+coalesce(cache_read_tokens,0)",
                    "+coalesce(cache_write_tokens,0)) from local_runtime_token_usage ",
                    "where ts >= ?1 group by day, model"
                );
                if let Ok(mut stmt) = conn.prepare(sql) {
                    if let Ok(rows) = stmt.query_map([start, off_ms], |r| {
                        let day: i64 = r.get(0)?;
                        let model: String = r.get(1)?;
                        let total: Option<i64> = r.get(2)?;
                        Ok((day, model, total.unwrap_or(0)))
                    }) {
                        for row in rows.flatten() {
                            let (day, model, total) = row;
                            if total <= 0 {
                                continue;
                            }
                            let label = provider_label(&model_provider(&model));
                            push(&label, day, total);
                        }
                    }
                }
            }
        }
        // Kimi Code 桌面端日志
        let start_ms = (today - days + 1) * 86_400_000 - off_ms;
        for ((label, day), tokens) in kimi_code_tokens_by_day(start_ms) {
            push(&label, day, tokens);
        }
    }
    out.retain(|_, v| v.iter().any(|x| *x > 0.0));
    out
}

fn mcode_total(per: &HashMap<String, i64>) -> i64 {
    per.values().filter(|n| **n > 0).sum()
}

/// 统计今日 token。
pub fn collect_daily_tokens(auth_dirs: &[String]) -> Option<TokenStats> {
    let dirs = data_dirs(auth_dirs);
    let db = pick_db(&dirs)?;
    let dsn = format!("file:{}?mode=ro", db.to_string_lossy().replace('\\', "/"));
    let conn = open_ro(&dsn)?;
    let start = day_start_ms();
    let sql = concat!(
        "select model, sum(coalesce(input_tokens,0)+coalesce(output_tokens,0)",
        "+coalesce(reasoning_tokens,0)+coalesce(cache_read_tokens,0)",
        "+coalesce(cache_write_tokens,0)) from local_runtime_token_usage ",
        "where ts >= ?1 group by model"
    );
    let mut stmt = conn.prepare(sql).ok()?;
    let rows = stmt.query_map([start], |r| {
        let model: String = r.get(0)?;
        let total: Option<i64> = r.get(1)?;
        Ok((model, total.unwrap_or(0)))
    }).ok()?;
    let mut mcode_per: HashMap<String, i64> = HashMap::new();
    let mut total_all: i64 = 0;
    for row in rows.flatten() {
        let (model, n) = row;
        if n <= 0 {
            continue;
        }
        let label = provider_label(&model_provider(&model));
        *mcode_per.entry(label).or_insert(0) += n;
        total_all += n;
    }
    // Kimi Code 桌面端单独成组（~/.kimi-code/.../wire.jsonl）
    let kimi_per = kimi_code_daily_tokens(start);
    let kimi_total: i64 = kimi_per.values().filter(|n| **n > 0).sum();
    total_all += kimi_total;
    if total_all <= 0 {
        return None;
    }
    let mut groups: Vec<TokenGroup> = Vec::new();
    if mcode_total(&mcode_per) > 0 {
        let mut items: Vec<(String, i64)> = mcode_per.into_iter().filter(|(_, n)| *n > 0).collect();
        items.sort_by(|a, b| b.1.cmp(&a.1));
        let subtotal = items.iter().map(|(_, n)| *n).sum();
        groups.push(TokenGroup { source: "MCode".into(), items, subtotal });
    }
    if kimi_total > 0 {
        let mut items: Vec<(String, i64)> = kimi_per.into_iter().filter(|(_, n)| *n > 0).collect();
        items.sort_by(|a, b| b.1.cmp(&a.1));
        groups.push(TokenGroup { source: "Kimi Code".into(), items, subtotal: kimi_total });
    }
    groups.sort_by(|a, b| b.subtotal.cmp(&a.subtotal));
    Some(TokenStats { total: total_all, groups })
}

/// token 数紧凑写法：亿 / 万。
pub fn fmt_tokens(n: i64) -> String {
    let f = n as f64;
    if f >= 1e8 {
        return format!("{:.2}亿", f / 1e8);
    }
    if f >= 1e4 {
        return format!("{:.1}万", f / 1e4);
    }
    format!("{}", n)
}