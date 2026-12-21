//! HTTP helper: 20 s request timeout, two User-Agent identities (a 403 from an
//! edge/WAF is retried once with the browser UA), JSON/form bodies, strict
//! status-code error mapping.

use crate::models::FetchError;
use std::time::Duration;

const USER_AGENTS: [&str; 2] = [
    "AIQuota/1.0 (Macintosh; arm64 macOS)",
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
];

fn send(method: &str, url: &str, bearer: &str, body: Option<&str>, headers: &[(&str, &str)], content_type: Option<&str>) -> Result<String, FetchError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build();
    let mut last: FetchError = FetchError::Network("网络不可达".to_string());
    for ua in USER_AGENTS {
        let mut req = agent.request(method, url).set("User-Agent", ua);
        if !bearer.is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", bearer));
        }
        let mut has_accept = false;
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("Accept") {
                has_accept = true;
            }
            req = req.set(k, v);
        }
        if !has_accept {
            req = req.set("Accept", "application/json");
        }
        let result = if let Some(b) = body {
            let ct = content_type.unwrap_or("application/json");
            req.set("Content-Type", ct).send_string(b)
        } else {
            req.call()
        };
        match result {
            Ok(resp) => {
                return resp.into_string().map_err(|e| FetchError::Network(e.to_string()));
            }
            Err(ureq::Error::Status(code, resp)) => {
                let snippet: String = resp.into_string().unwrap_or_default().chars().take(160).collect();
                if code == 403 {
                    last = FetchError::Http(code as u16, snippet);
                    continue;
                }
                return Err(FetchError::Http(code as u16, snippet));
            }
            Err(e) => {
                last = FetchError::Network(e.to_string());
                continue;
            }
        }
    }
    Err(last)
}

pub fn get(url: &str, bearer: &str, headers: &[(&str, &str)]) -> Result<String, FetchError> {
    send("GET", url, bearer, None, headers, None)
}

/// JSON POST with an empty object body (the MiniMax membership endpoint).
pub fn post_json(url: &str, bearer: &str) -> Result<String, FetchError> {
    send("POST", url, bearer, Some("{}"), &[], None)
}

/// Form-encoded POST (the Kimi OAuth token endpoint only accepts this).
pub fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<String, FetchError> {
    let body: String = fields
        .iter()
        .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    send("POST", url, "", Some(&body), &[], Some("application/x-www-form-urlencoded"))
}

fn form_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_encoding() {
        assert_eq!(form_encode("a b&c"), "a%20b%26c");
        assert_eq!(form_encode("grant_type"), "grant_type");
    }
}
