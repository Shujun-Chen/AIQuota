//! GLM has no official remaining-quota API; it is estimated from the local
//! runtime-state SQLite database (last 7 days + all time). Not in the displayed
//! set, but kept so the provider matrix stays complete.

use crate::formatters as fmt;
use crate::models::{FetchError, LocalUsageStats, ProviderId, Snapshot, SnapshotKind};
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;

fn query(path: &str, pattern: &str, since: Option<i64>) -> Result<LocalUsageStats, FetchError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| FetchError::Other("无法打开本地用量数据库".to_string()))?;
    let mut sql = String::from(
        "SELECT COUNT(*), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),          COALESCE(SUM(cache_read_tokens), 0), MAX(ts)          FROM local_runtime_token_usage WHERE lower(model) LIKE ?",
    );
    if since.is_some() {
        sql.push_str(" AND ts >= ?");
    }
    let mut stmt = conn.prepare(&sql).map_err(|_| FetchError::Other("本地用量查询失败".to_string()))?;
    let map_row = |row: &rusqlite::Row| -> rusqlite::Result<LocalUsageStats> {
        let max_ts: i64 = row.get(4)?;
        Ok(LocalUsageStats {
            calls: row.get(0)?,
            input_tokens: row.get(1)?,
            output_tokens: row.get(2)?,
            cache_read_tokens: row.get(3)?,
            last_call: if max_ts > 0 { fmt::from_millis(max_ts) } else { None },
        })
    };
    let result = match since {
        Some(ts) => stmt.query_row(params![pattern, ts], map_row),
        None => stmt.query_row(params![pattern], map_row),
    };
    result.map_err(|_| FetchError::Other("本地用量查询失败".to_string()))
}

pub fn fetch_local_usage(id: ProviderId, pattern: &str) -> Result<Snapshot, FetchError> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let db_path = Path::new(&home).join(".minimax/v2/sqlite/runtime-state.sqlite");
    let db_path = db_path.to_string_lossy().to_string();
    if !Path::new(&db_path).exists() {
        return Err(FetchError::Missing("本地用量数据库不存在".to_string()));
    }
    let cutoff = (chrono::Utc::now().timestamp() - 7 * 86_400) * 1000;
    let recent = query(&db_path, pattern, Some(cutoff))?;
    let total = query(&db_path, pattern, None)?;

    let mut lines: Vec<String> = Vec::new();
    if recent.calls > 0 {
        lines.push(format!("近 7 天 {} 次调用 · {} token", recent.calls, fmt::compact_tokens(recent.total_tokens())));
    } else {
        lines.push("近 7 天无调用".to_string());
    }
    if recent.calls == 0 && total.calls > 0 {
        lines.push(format!("累计 {} 次 · {} token", total.calls, fmt::compact_tokens(total.total_tokens())));
    }
    if recent.cache_read_tokens > 0 && recent.calls > 0 {
        lines.push(format!("含缓存读取 {}", fmt::compact_tokens(recent.cache_read_tokens)));
    }
    lines.push(fmt::last_call(total.last_call));

    Ok(Snapshot {
        id,
        kind: SnapshotKind::Local,
        remaining: None,
        windows: Vec::new(),
        subtitle: "本地实测 · 非官方额度".to_string(),
        detail_lines: lines,
        local: Some(recent),
        error: None,
        amount_text: None,
    })
}
