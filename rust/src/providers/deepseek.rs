//! DeepSeek: account balance from platform.deepseek.com (the platform WAF rejects
//! requests without a browser User-Agent, so the UA is set explicitly alongside
//! the x-dsh-auth-token header).

use crate::credentials;
use crate::formatters as fmt;
use crate::http;
use crate::models::{FetchError, ProviderId, Snapshot, SnapshotKind};
use crate::providers::field_f64;
use serde_json::Value;
use std::collections::BTreeMap;

const CHROME_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

pub fn fetch() -> Result<Snapshot, FetchError> {
    let token = credentials::deep_seek_token().ok_or_else(|| FetchError::Missing("未找到 DeepSeek 平台凭证".to_string()))?;
    let data = http::get(
        "https://platform.deepseek.com/api/v0/users/get_user_summary",
        "",
        &[("x-dsh-auth-token", &token), ("User-Agent", CHROME_UA)],
    )?;
    let root: Value = serde_json::from_str(&data).map_err(|_| FetchError::Decode("DeepSeek 返回格式异常".to_string()))?;
    build_snapshot(&root)
}

pub fn build_snapshot(root: &Value) -> Result<Snapshot, FetchError> {
    let biz = root.pointer("/data/biz_data").filter(|b| b.is_object()).ok_or_else(|| FetchError::Decode("DeepSeek 未返回账户数据".to_string()))?;
    let mut wallets: Vec<&Value> = Vec::new();
    for key in ["normal_wallets", "bonus_wallets"] {
        if let Some(arr) = biz.get(key).and_then(|v| v.as_array()) {
            wallets.extend(arr.iter());
        }
    }
    if wallets.is_empty() {
        return Err(FetchError::Decode("DeepSeek 未返回钱包数据".to_string()));
    }

    // One currency per account in practice; sum the balances of each currency.
    let mut balance_by_currency: BTreeMap<String, f64> = BTreeMap::new();
    for wallet in &wallets {
        let currency = wallet.get("currency").and_then(|v| v.as_str()).unwrap_or("CNY").to_string();
        let balance = field_f64(wallet, "balance").unwrap_or(0.0);
        *balance_by_currency.entry(currency).or_insert(0.0) += balance;
    }
    // Prefer CNY; otherwise the first sorted currency (BTreeMap keeps keys sorted).
    let chosen_currency = if balance_by_currency.contains_key("CNY") {
        "CNY".to_string()
    } else {
        balance_by_currency.keys().next().cloned().unwrap_or_else(|| "CNY".to_string())
    };
    let chosen_balance = balance_by_currency.get(&chosen_currency).copied().unwrap_or(0.0);
    let symbol = if chosen_currency == "CNY" { "元".to_string() } else { chosen_currency.clone() };
    let amount = fmt::amount(chosen_balance, &symbol);

    let mut details: Vec<String> = Vec::new();
    if let Some(cost) = biz.get("total_costs").and_then(|v| v.as_array()).and_then(|a| a.first()) {
        if let Some(value) = field_f64(cost, "amount").or_else(|| field_f64(cost, "balance")) {
            details.push(format!("累计消耗 {}", fmt::amount(value, &symbol)));
        }
    }

    Ok(Snapshot {
        id: ProviderId::DeepSeek,
        kind: SnapshotKind::Remote,
        remaining: None,
        windows: Vec::new(),
        subtitle: "账户余额".to_string(),
        detail_lines: details,
        local: None,
        error: None,
        amount_text: Some(amount),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sums_wallets_and_prefers_cny() {
        let root = json!({"data": {"biz_data": {
            "normal_wallets": [{"currency": "CNY", "balance": "8.4209210200000000"}],
            "bonus_wallets": [{"currency": "CNY", "balance": "1.5"}],
            "total_costs": [{"amount": "12.0"}]
        }}});
        let s = build_snapshot(&root).unwrap();
        assert_eq!(s.amount_text.as_deref(), Some("9.92 元"));
        assert_eq!(s.subtitle, "账户余额");
        assert_eq!(s.detail_lines[0], "累计消耗 12.00 元");
    }

    #[test]
    fn missing_biz_data_is_decode_error() {
        assert!(matches!(build_snapshot(&json!({})), Err(FetchError::Decode(_))));
    }
}
