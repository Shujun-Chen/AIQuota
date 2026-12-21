//! Number / time formatting, identical to the Swift panel helpers.
//! All user-facing strings are in Chinese because the panel and CLI have always shown them that way.

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike, Utc};

pub fn percent(value: f64) -> String {
    format!("{}%", value.round() as i64)
}

pub fn compact_tokens(n: i64) -> String {
    if n >= 100_000_000 {
        format!("{:.2} 亿", n as f64 / 100_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1} 万", n as f64 / 10_000.0)
    } else if n >= 1_000 {
        format!("{:.1} 千", n as f64 / 1_000.0)
    } else {
        format!("{}", n)
    }
}

pub fn credits(value: f64) -> String {
    if value >= 1.0 {
        format!("{}", value.round() as i64)
    } else {
        format!("{:.2}", value)
    }
}

/// Money amount with a currency suffix, e.g. 「8.42 元」.
pub fn amount(value: f64, currency: &str) -> String {
    format!("{:.2} {}", value, currency)
}

pub fn clock(date: &DateTime<Local>) -> String {
    format!("{:02}:{:02}", date.hour(), date.minute())
}

pub fn short_date(date: &DateTime<Local>) -> String {
    let now = Local::now();
    if date.year() == now.year() {
        format!("{} 月 {} 日", date.month(), date.day())
    } else {
        format!("{} 年 {} 月 {} 日", date.year(), date.month(), date.day())
    }
}

fn to_local(date: &DateTime<Utc>) -> DateTime<Local> {
    date.with_timezone(&Local)
}

/// Chinese countdown such as 「明天 08:15 重置」「3 天后重置」.
pub fn reset_countdown(date: Option<DateTime<Utc>>) -> String {
    let Some(date) = date else { return "重置时间未知".to_string() };
    let now = Local::now();
    let d = to_local(&date);
    let seconds = d.signed_duration_since(now).num_seconds();
    if seconds <= 0 {
        return "即将重置".to_string();
    }
    if seconds < 60 {
        return "1 分钟内重置".to_string();
    }
    if seconds < 3600 {
        return format!("{} 分钟后重置", seconds / 60);
    }
    let today = now.date_naive();
    if d.date_naive() == today {
        return format!("今天 {} 重置", clock(&d));
    }
    if d.date_naive() == today + chrono::Duration::days(1) {
        return format!("明天 {} 重置", clock(&d));
    }
    if seconds < 7 * 86_400 {
        return format!("{} 天后重置", (seconds as f64 / 86_400.0).ceil() as i64);
    }
    format!("{}重置", short_date(&d))
}

pub fn last_call(date: Option<DateTime<Utc>>) -> String {
    let Some(date) = date else { return "暂无调用".to_string() };
    let now = Local::now();
    let d = to_local(&date);
    let today = now.date_naive();
    if d.date_naive() == today {
        return format!("最近调用 今天 {}", clock(&d));
    }
    if d.date_naive() == today - chrono::Duration::days(1) {
        return format!("最近调用 昨天 {}", clock(&d));
    }
    format!("最近调用 {} {}", short_date(&d), clock(&d))
}

/// Parse an ISO-8601 timestamp (with or without fractional seconds).
pub fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.with_timezone(&Utc));
    }
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .and_then(|n| Utc.from_local_datetime(&n).single())
}

/// Epoch milliseconds to UTC datetime.
pub fn from_millis(ms: i64) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(ms).single()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_tokens_matches_swift() {
        assert_eq!(compact_tokens(999), "999");
        assert_eq!(compact_tokens(1500), "1.5 千");
        assert_eq!(compact_tokens(25000), "2.5 万");
        assert_eq!(compact_tokens(370_000_000), "3.70 亿");
    }

    #[test]
    fn credits_rounds_large_values() {
        assert_eq!(credits(1234.6), "1235");
        assert_eq!(credits(0.5), "0.50");
    }

    #[test]
    fn amount_has_two_decimals() {
        assert_eq!(amount(8.4209, "元"), "8.42 元");
        assert_eq!(amount(100.0, "USD"), "100.00 USD");
    }

    #[test]
    fn countdown_handles_missing_and_past() {
        assert_eq!(reset_countdown(None), "重置时间未知");
        let past = Utc::now() - chrono::Duration::seconds(5);
        assert_eq!(reset_countdown(Some(past)), "即将重置");
    }

    #[test]
    fn parse_iso_accepts_fraction_and_plain() {
        assert!(parse_iso("2026-12-05T02:40:00Z").is_some());
        assert!(parse_iso("2026-12-05T02:40:00.123Z").is_some());
        assert!(parse_iso("2026-12-05T02:40:00+08:00").is_some());
        assert!(parse_iso("garbage").is_none());
    }
}
