//! aiquota-cli — one line of JSON on stdout with every displayed provider
//! (OpenCode Go, Kimi, MiniMax, DeepSeek). One provider failing never hides the
//! others: it is emitted with its id/name and an `error` string.

mod credentials;
mod formatters;
mod http;
mod json;
mod models;
mod providers;

use chrono::{SecondsFormat, Utc};
use json::Json;
use models::{FetchError, ProviderId, Snapshot};

fn iso(d: chrono::DateTime<Utc>) -> String {
    d.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn provider_json(s: &Snapshot) -> Json {
    let windows: Vec<Json> = s
        .windows
        .iter()
        .map(|w| {
            Json::Obj(vec![
                ("id".to_string(), Json::Str(w.id.clone())),
                ("label".to_string(), Json::Str(w.label.clone())),
                ("remaining".to_string(), Json::Num(w.remaining)),
                ("resetsAt".to_string(), match w.resets_at { Some(d) => Json::Str(iso(d)), None => Json::Null }),
                ("resetText".to_string(), Json::Str(formatters::reset_countdown(w.resets_at))),
                ("displayText".to_string(), json::str_field(w.display_text.as_deref())),
            ])
        })
        .collect();

    Json::Obj(vec![
        ("id".to_string(), Json::Str(s.id.raw().to_string())),
        ("name".to_string(), Json::Str(s.id.display_name().to_string())),
        ("remaining".to_string(), json::num_field(s.remaining)),
        ("amountText".to_string(), json::str_field(s.amount_text.as_deref())),
        ("subtitle".to_string(), Json::Str(s.subtitle.clone())),
        ("detailLines".to_string(), Json::Arr(s.detail_lines.iter().map(|d| Json::Str(d.clone())).collect())),
        ("error".to_string(), json::str_field(s.error.as_deref())),
        ("windows".to_string(), Json::Arr(windows)),
    ])
}

fn failed_provider_json(id: ProviderId, error: &str) -> Json {
    Json::Obj(vec![
        ("id".to_string(), Json::Str(id.raw().to_string())),
        ("name".to_string(), Json::Str(id.display_name().to_string())),
        ("remaining".to_string(), Json::Null),
        ("amountText".to_string(), Json::Null),
        ("subtitle".to_string(), Json::Str(String::new())),
        ("detailLines".to_string(), Json::Arr(Vec::new())),
        ("error".to_string(), Json::Str(error.to_string())),
        ("windows".to_string(), Json::Arr(Vec::new())),
    ])
}

fn build_output(generated_at: chrono::DateTime<Utc>, results: &std::collections::HashMap<ProviderId, Result<Snapshot, FetchError>>) -> Json {
    let mut providers: Vec<Json> = Vec::new();
    for id in ProviderId::DISPLAYED {
        match results.get(&id) {
            Some(Ok(snapshot)) => providers.push(provider_json(snapshot)),
            Some(Err(error)) => providers.push(failed_provider_json(id, &error.message())),
            None => providers.push(failed_provider_json(id, "未获取到结果")),
        }
    }
    Json::Obj(vec![
        ("generatedAt".to_string(), Json::Str(iso(generated_at))),
        ("providers".to_string(), Json::Arr(providers)),
    ])
}

fn main() {
    let generated_at = Utc::now();
    let results = providers::fetch_all_displayed();
    let root = build_output(generated_at, &results);
    println!("{}", root.text());
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{QuotaWindow, SnapshotKind};
    use std::collections::HashMap;

    #[test]
    fn output_shape_keeps_order_and_two_decimals() {
        let mut results: HashMap<ProviderId, Result<Snapshot, FetchError>> = HashMap::new();
        results.insert(
            ProviderId::OpenCode,
            Ok(Snapshot {
                id: ProviderId::OpenCode,
                kind: SnapshotKind::Remote,
                remaining: Some(98.5),
                windows: vec![QuotaWindow {
                    id: "rolling".to_string(),
                    label: "5 小时".to_string(),
                    remaining: 98.5,
                    resets_at: None,
                    display_text: None,
                }],
                subtitle: "5 小时窗口 · 重置时间未知".to_string(),
                detail_lines: Vec::new(),
                local: None,
                error: None,
                amount_text: None,
            }),
        );
        results.insert(ProviderId::Kimi, Err(FetchError::Missing("未找到 Kimi 凭证".to_string())));
        let out = build_output(Utc::now(), &results);
        let text = out.text();
        assert!(text.contains("\"generatedAt\":\"20"));
        assert!(text.contains("\"remaining\":98.50"));
        assert!(text.contains("\"id\":\"opencode\",\"name\":\"OpenCode Go\""));
        // Displayed order is fixed regardless of HashMap order.
        let kimi_pos = text.find("\"id\":\"kimi\"").unwrap();
        let minimax_pos = text.find("\"id\":\"minimax\"").unwrap();
        let deepseek_pos = text.find("\"id\":\"deepseek\"").unwrap();
        assert!(kimi_pos < minimax_pos && minimax_pos < deepseek_pos);
        // Failed provider keeps id/name and carries the error text.
        assert!(text.contains("\"error\":\"未找到 Kimi 凭证\""));
    }
}
