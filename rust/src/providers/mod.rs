//! Per-provider fetch logic. Each provider lives in its own module; this file
//! only dispatches and holds the JSON helpers shared by all of them.

pub mod deepseek;
pub mod kimi;
pub mod local_usage;
pub mod minimax;
pub mod opencode;
pub mod opendesign;

use crate::models::{FetchError, ProviderId, Snapshot};
use serde_json::Value;
use std::collections::HashMap;

pub fn fetch(id: ProviderId) -> Result<Snapshot, FetchError> {
    match id {
        ProviderId::OpenCode => opencode::fetch(),
        ProviderId::Kimi => kimi::fetch(),
        ProviderId::MiniMax => minimax::fetch(),
        ProviderId::Glm => local_usage::fetch_local_usage(ProviderId::Glm, "%glm%"),
        ProviderId::OpenDesign => opendesign::fetch(),
        ProviderId::DeepSeek => deepseek::fetch(),
    }
}

/// Fetches every displayed provider concurrently, shared by the menu bar app
/// (via the CLI) so the panel always sees the same set.
pub fn fetch_all_displayed() -> HashMap<ProviderId, Result<Snapshot, FetchError>> {
    let handles: Vec<_> = ProviderId::DISPLAYED
        .iter()
        .map(|id| {
            let id = *id;
            std::thread::spawn(move || (id, fetch(id)))
        })
        .collect();
    let mut out = HashMap::new();
    for h in handles {
        if let Ok((id, r)) = h.join() {
            out.insert(id, r);
        }
    }
    out
}

/// Lenient number decode: the APIs send amounts either as JSON numbers or as
/// numeric strings ("8.4209210200000000").
pub fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

pub fn field_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(as_i64)
}

pub fn field_f64(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(as_f64)
}

pub fn field_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

/// `min(by:)` over windows: first window with the lowest remaining value.
pub fn lowest<'a>(windows: &'a [crate::models::QuotaWindow]) -> Option<&'a crate::models::QuotaWindow> {
    let mut best: Option<&crate::models::QuotaWindow> = None;
    for w in windows {
        match best {
            Some(b) if b.remaining <= w.remaining => {}
            _ => best = Some(w),
        }
    }
    best
}
