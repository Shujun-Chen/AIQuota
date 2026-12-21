//! Reads credentials at runtime from local files. No secrets live in source,
//! and nothing is ever written back to the provider credential files.

use crate::models::FetchError;
use base64::Engine;
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

fn home() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".to_string()))
}

fn file(relative: &str) -> PathBuf {
    home().join(relative)
}

fn read_text(relative: &str) -> Option<String> {
    fs::read_to_string(file(relative)).ok()
}

fn read_json(relative: &str) -> Option<Value> {
    let text = read_text(relative)?;
    serde_json::from_str(&text).ok()
}

fn trimmed(v: &str) -> String {
    v.trim().to_string()
}

fn unquote(v: &str) -> String {
    v.trim().trim_matches(|c| c == '"' || c == '\'').to_string()
}

/// Minimal indentation-based YAML lookup for the subset used by ~/.minimax/config.yaml.
pub fn yaml_value(text: &str, path: &[&str]) -> Option<String> {
    let mut stack: Vec<(usize, String)> = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        let Some(colon) = line.find(':') else { continue };
        let indent = raw_line.chars().take_while(|c| *c == ' ').count();
        let key = line[..colon].trim().to_string();
        let value = trimmed(&line[colon + 1..]);
        while let Some((last_indent, _)) = stack.last() {
            if indent <= *last_indent {
                stack.pop();
            } else {
                break;
            }
        }
        stack.push((indent, key));
        if stack.len() == path.len() && stack.iter().zip(path.iter()).all(|((_, k), p)| k == p) {
            if value.is_empty() {
                return None;
            }
            return Some(unquote(&value));
        }
    }
    None
}

/// `custom_provider.<provider>.options.apiKey` from ~/.minimax/config.yaml.
pub fn api_key(provider: &str) -> Option<String> {
    let text = read_text(".minimax/config.yaml")?;
    yaml_value(&text, &["custom_provider", provider, "options", "apiKey"])
}

/// Name of the Kimi custom provider block in ~/.minimax/config.yaml.
pub fn kimi_provider_slug() -> String {
    if let Ok(over) = env::var("AIQUOTA_KIMI_PROVIDER") {
        if !over.trim().is_empty() {
            return over.trim().to_string();
        }
    }
    if let Some(text) = read_text(".minimax/config.yaml") {
        let mut in_custom = false;
        let mut custom_indent = 0usize;
        let mut child_indent: Option<usize> = None;
        let mut current_slug: Option<String> = None;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let indent = raw_line.chars().take_while(|c| *c == ' ').count();
            if !in_custom {
                if line == "custom_provider:" {
                    in_custom = true;
                    custom_indent = indent;
                }
                continue;
            }
            if indent <= custom_indent {
                break;
            }
            if line.ends_with(':') {
                if child_indent.is_none() {
                    child_indent = Some(indent);
                }
                if Some(indent) == child_indent {
                    current_slug = Some(line.trim_end_matches(':').to_string());
                }
            } else if let Some(rest) = line.strip_prefix("name:") {
                let _ = rest;
                if let (Some(slug), Some(child)) = (current_slug.clone(), child_indent) {
                    if indent > child && line.to_lowercase().contains("kimi") {
                        return slug;
                    }
                }
            }
        }
    }
    "provider-kimi".to_string()
}

/// Long-lived OAuth access token for the MiniMax MCode subscription.
pub fn mini_max_token() -> Option<String> {
    let root = read_json(".minimax/auth/prod/cn/mcode-public/auth.json")?;
    let records = root.get("records")?.as_object()?;
    for value in records.values() {
        if let Some(token) = value.get("accessToken").and_then(|v| v.as_str()) {
            return Some(token.to_string());
        }
    }
    None
}

pub struct OpenDesignConfig {
    pub credential: String,
    pub workspace_id: Option<String>,
    pub mode: String,
}

pub fn open_design() -> Option<OpenDesignConfig> {
    let root = read_json(".minimax/aiQuota/opendesign.json")?;
    let credential = root.get("credential")?.as_str()?.to_string();
    if credential.is_empty() {
        return None;
    }
    let workspace_id = root
        .get("workspaceId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let mode = root
        .get("mode")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("cookie")
        .to_string();
    Some(OpenDesignConfig { credential, workspace_id, mode })
}

#[derive(Clone, Debug)]
pub struct KimiKeyEntry {
    pub id: String,
    pub name: Option<String>,
    pub key: String,
}

fn scalar_value(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?;
    let rest = rest.strip_prefix(':')?;
    let value = rest.trim();
    if value.is_empty() {
        return None;
    }
    Some(unquote(value))
}

/// Parses `custom_provider.<provider>.options.apiKeys` from ~/.minimax/config.yaml.
pub fn provider_api_keys(provider: &str) -> Vec<KimiKeyEntry> {
    let Some(text) = read_text(".minimax/config.yaml") else { return Vec::new() };
    let mut entries: Vec<KimiKeyEntry> = Vec::new();
    let mut in_provider = false;
    let mut provider_indent = 0usize;
    let mut in_list = false;
    let mut list_indent = 0usize;
    let mut current_id: Option<String> = None;
    let mut current_name: Option<String> = None;
    let mut current_key: Option<String> = None;

    let flush = |entries: &mut Vec<KimiKeyEntry>, id: &mut Option<String>, name: &mut Option<String>, key: &mut Option<String>| {
        if let (Some(idv), Some(keyv)) = (id.clone(), key.clone()) {
            entries.push(KimiKeyEntry { id: idv, name: name.clone(), key: keyv });
        }
        *id = None;
        *name = None;
        *key = None;
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let indent = raw_line.chars().take_while(|c| *c == ' ').count();
        if !in_provider {
            if line == format!("{}:", provider) {
                in_provider = true;
                provider_indent = indent;
            }
            continue;
        }
        if indent <= provider_indent && !line.starts_with("- ") {
            break;
        }
        if line.starts_with("apiKeys:") {
            in_list = true;
            list_indent = indent;
            continue;
        }
        if !in_list {
            continue;
        }
        if let Some(rest) = line.strip_prefix("- ") {
            flush(&mut entries, &mut current_id, &mut current_name, &mut current_key);
            if let Some(v) = scalar_value(rest.trim(), "id") {
                current_id = Some(v);
            }
            continue;
        }
        if indent <= list_indent {
            in_list = false;
            continue;
        }
        if let Some(v) = scalar_value(line, "id") {
            current_id = Some(v);
        } else if let Some(v) = scalar_value(line, "name") {
            current_name = Some(v);
        } else if let Some(v) = scalar_value(line, "key") {
            current_key = Some(v);
        }
    }
    flush(&mut entries, &mut current_id, &mut current_name, &mut current_key);
    entries
}

fn kimi_config_json() -> Option<Value> {
    read_json(".minimax/aiQuota/kimi.json")
}

/// Optional override that picks which Kimi key the quota report should use.
pub fn kimi_selected_key_id() -> Option<String> {
    let root = kimi_config_json()?;
    let id = root.get("apiKeyId")?.as_str()?;
    let t = trimmed(id);
    if t.is_empty() { None } else { Some(t) }
}

/// Display names for Kimi accounts, keyed by the logged-in account's user_id.
pub fn kimi_account_labels() -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(root) = kimi_config_json() {
        if let Some(labels) = root.get("labels").and_then(|v| v.as_object()) {
            for (k, v) in labels {
                if let Some(s) = v.as_str() {
                    out.insert(k.clone(), s.to_string());
                }
            }
        }
    }
    out
}

/// The Kimi API key path, used when the logged-in session cannot be used.
pub fn kimi_api_key_credential() -> Option<(String, Option<String>)> {
    let slug = kimi_provider_slug();
    let entries = provider_api_keys(&slug);
    if let Some(selected_id) = kimi_selected_key_id() {
        if let Some(hit) = entries.iter().find(|e| e.id == selected_id) {
            return Some((hit.key.clone(), hit.name.clone()));
        }
    }
    if let Some(primary) = api_key(&slug) {
        if !primary.is_empty() {
            let name = entries.iter().find(|e| e.key == primary).and_then(|e| e.name.clone());
            return Some((primary, name));
        }
    }
    if let Some(fallback) = kimi_fallback_token() {
        if !fallback.is_empty() {
            return Some((fallback, None));
        }
    }
    None
}

pub struct KimiOAuth {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub client_id: Option<String>,
    pub expires_at: Option<i64>,
}

pub fn kimi_oauth_credentials() -> Option<KimiOAuth> {
    let root = read_json(".kimi-code/credentials/kimi-code.json")?;
    let access_token = root.get("access_token").and_then(|v| v.as_str()).map(|s| s.to_string());
    let refresh_token = root.get("refresh_token").and_then(|v| v.as_str()).map(|s| s.to_string());
    let expires_at = root.get("expires_at").and_then(|v| v.as_f64()).map(|v| v as i64);
    let client_id = access_token.as_ref().and_then(|t| jwt_payload(t)).and_then(|p| p.get("client_id").and_then(|v| v.as_str()).map(|s| s.to_string()));
    Some(KimiOAuth { access_token, refresh_token, client_id, expires_at })
}

/// Decodes the payload of a JWT (the middle segment) without verifying it.
pub fn jwt_payload(token: &str) -> Option<Value> {
    let segments: Vec<&str> = token.split('.').collect();
    if segments.len() != 3 {
        return None;
    }
    let raw = segments[1].replace('-', "+").replace('_', "/");
    let decoded = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(raw.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(raw.as_bytes()))
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}

/// Short-lived fallback token (15 minute JWT).
pub fn kimi_fallback_token() -> Option<String> {
    let root = read_json(".kimi-code/credentials/kimi-code.json")?;
    root.get("access_token").and_then(|v| v.as_str()).map(|s| s.to_string())
}

/// DeepSeek platform grant token, read from the DSH credential file.
pub fn deep_seek_token() -> Option<String> {
    let text = read_text(".dsh/.credentials.yaml")?;
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.contains("deepseek-account-platform/default:"))?;
    let record_indent = lines[start].chars().take_while(|c| *c == ' ').count();
    for line in lines.iter().skip(start + 1) {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let indent = line.chars().take_while(|c| *c == ' ').count();
        if indent <= record_indent {
            break;
        }
        if let Some(rest) = t.strip_prefix("token:") {
            let value = rest.trim();
            return if value.is_empty() { None } else { Some(value.to_string()) };
        }
    }
    None
}

/// Used by tests: no-credential errors are surfaced with the same text as before.
#[allow(dead_code)]
pub fn missing(text: &str) -> FetchError {
    FetchError::Missing(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaml_lookup_nested() {
        let text = "custom_provider:\n  opencode-go:\n    options:\n      apiKey: sk-test-1\n  provider-kimi:\n    options:\n      apiKey: 'k-2'\n";
        assert_eq!(yaml_value(text, &["custom_provider", "opencode-go", "options", "apiKey"]).as_deref(), Some("sk-test-1"));
        assert_eq!(yaml_value(text, &["custom_provider", "provider-kimi", "options", "apiKey"]).as_deref(), Some("k-2"));
        assert_eq!(yaml_value(text, &["custom_provider", "nope", "options", "apiKey"]), None);
    }

    #[test]
    fn jwt_payload_decodes() {
        // {"user_id":"u1","client_id":"c1"} base64url
        let token = "hdr.eyJ1c2VyX2lkIjoidTEiLCJjbGllbnRfaWQiOiJjMSJ9.sig";
        let p = jwt_payload(token).unwrap();
        assert_eq!(p.get("user_id").unwrap().as_str(), Some("u1"));
        assert_eq!(p.get("client_id").unwrap().as_str(), Some("c1"));
        assert!(jwt_payload("not-a-jwt").is_none());
    }
}
