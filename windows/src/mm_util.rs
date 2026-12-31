//! MiniMax 通用工具：时间换算、数据目录发现、登录态读取。
//!
//! 与 Python 版 usage_widget.py 的 _minimax_* 辅助函数对应。

use std::path::{Path, PathBuf};

/// 当前时间（毫秒）。
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 毫秒时间戳 → UTC ISO 字符串（Z 结尾）。
pub fn epoch_iso(ms: i64) -> Option<String> {
    if ms <= 0 {
        return None;
    }
    let secs = ms / 1000;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    Some(format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, hh, mm, ss))
}

/// 天数 → (年, 月, 日)（Howard Hinnant 算法）。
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

/// (年,月,日) → 距 1970-01-01 的天数（Howard Hinnant 算法）。
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// SYSTEMTIME → 纪元秒（把墙上时间当作 UTC 解析）。
fn systime_to_secs(t: &windows::Win32::Foundation::SYSTEMTIME) -> i64 {
    let days = days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64);
    days * 86_400 + (t.wHour as i64) * 3600 + (t.wMinute as i64) * 60 + t.wSecond as i64
}

/// 本地时区相对 UTC 的偏移秒数（GetLocalTime 与 GetSystemTime 的差值，含夏令时）。
pub fn local_offset_seconds(_utc_secs: i64) -> i64 {
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    unsafe {
        let lt = GetLocalTime();
        let ut = GetSystemTime();
        systime_to_secs(&lt) - systime_to_secs(&ut)
    }
}

fn home_dir() -> PathBuf {
    std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

fn normalize(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('\\', "/")
}

/// 读用户级环境变量（HKCU\Environment）。
///
/// 挂件由计划任务启动，可能没继承到最新的用户环境变量，
/// 所以进程环境里取不到时再读注册表。
fn read_user_env(name: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, REG_VALUE_TYPE, RRF_RT_REG_SZ};
    let subkey: Vec<u16> = "Environment".encode_utf16().chain(std::iter::once(0)).collect();
    let value: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 2048];
    let mut len: u32 = (buf.len() * 2) as u32;
    let mut kind: REG_VALUE_TYPE = REG_VALUE_TYPE(0);
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            Some(&mut kind as *mut REG_VALUE_TYPE),
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut len as *mut u32),
        )
    };
    if status != WIN32_ERROR(0) {
        return None;
    }
    let n = ((len as usize).saturating_sub(2)) / 2;
    let s = String::from_utf16_lossy(&buf[..n]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// CLI 用的数据目录（MAVIS_DATA_DIR / MINIMAX_DATA_DIR）：
/// 里面是 CLI 自己的账本与登录态。
///
/// 桌面端的 dataDir 跟着项目走（指针文件里的 localRuntimeDataParentDir），
/// CLI 可能被固定到另一个目录；把这些目录也纳入统计范围，
/// 桌面端换项目时 CLI 的用量照样进得来。
fn env_data_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for name in ["MAVIS_DATA_DIR", "MINIMAX_DATA_DIR"] {
        let mut vals: Vec<String> = Vec::new();
        if let Ok(v) = std::env::var(name) {
            vals.push(v);
        }
        if let Some(v) = read_user_env(name) {
            vals.push(v);
        }
        for v in vals {
            let v = v.trim();
            if v.is_empty() {
                continue;
            }
            let p = PathBuf::from(v);
            if !out.iter().any(|x| normalize(x) == normalize(&p)) {
                out.push(p);
            }
        }
    }
    out
}
/// 数据目录候选：默认根 + dataDir 指针 + 环境变量目录 + 手工 authDirs。
pub fn data_dirs(auth_dirs: &[String]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    {
        let mut push = |p: PathBuf| {
            let key = normalize(&p);
            if !out.iter().any(|x| normalize(x) == key) {
                out.push(p);
            }
        };
        let home = home_dir();
        push(home.join(".minimax"));
        push(home.join(".mavis"));

        let appdata = match std::env::var("APPDATA") {
            Ok(v) if !v.is_empty() => PathBuf::from(v),
            _ => home.join("AppData").join("Roaming"),
        };
        let pointer = appdata.join("MiniMax").join("minimax-agent-cn-config.json");
        if let Ok(text) = std::fs::read_to_string(&pointer) {
            if let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) {
                let cfg = match doc.get("config") {
                    Some(c) if c.is_object() => c.clone(),
                    _ => doc.clone(),
                };
                for key in ["localRuntimeDataParentDir", "dataDir", "data_dir"] {
                    if let Some(serde_json::Value::String(s)) = cfg.get(key) {
                        let mut p = PathBuf::from(s);
                        if p.file_name().map(|n| n == ".minimax").unwrap_or(false) {
                            push(p);
                        } else {
                            push(p.join(".minimax"));
                        }
                        break;
                    }
                }
            }
        }

        // CLI 固定到的数据目录（环境变量）
        for p in env_data_dirs() {
            push(p);
        }

        for d in auth_dirs {
            let s = d.trim();
            if !s.is_empty() {
                push(PathBuf::from(s));
            }
        }
    }
    out
}

/// 从 MCode 登录态里取未过期的 access token（只读，绝不续期）。
pub fn mcode_token(dirs: &[PathBuf]) -> Option<String> {
    let now = now_ms();
    let mut best: Option<(i64, String)> = None;
    for root in dirs {
        let auth = root.join("auth").join("prod");
        let mut files: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&auth) {
            for a in rd.flatten() {
                if !a.path().is_dir() {
                    continue;
                }
                if let Ok(rd2) = std::fs::read_dir(a.path()) {
                    for b in rd2.flatten() {
                        if !b.path().is_dir() {
                            continue;
                        }
                        let f = b.path().join("auth.json");
                        if f.exists() {
                            files.push(f);
                        }
                    }
                }
            }
        }
        for f in files {
            let text = match std::fs::read_to_string(&f) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let doc: serde_json::Value = match serde_json::from_str(&text) {
                Ok(d) => d,
                Err(_) => continue,
            };
            let records = match doc.get("records") {
                Some(serde_json::Value::Object(m)) => m.clone(),
                _ => continue,
            };
            for (_, rec) in records {
                let token = match rec.get("accessToken").and_then(|v| v.as_str()) {
                    Some(t) if !t.is_empty() => t.to_string(),
                    _ => continue,
                };
                let exp = match crate::http::num_field(&rec, &["expiresAtMs"]) {
                    Some(e) => e as i64,
                    None => continue,
                };
                if exp <= now {
                    continue;
                }
                if best.as_ref().map(|(e, _)| exp > *e).unwrap_or(true) {
                    best = Some((exp, token));
                }
            }
        }
    }
    best.map(|(_, t)| t)
}

/// 相对时长 → 绝对 ISO 时间。
pub fn duration_iso(rel: f64, now: i64) -> Option<String> {
    if rel <= 0.0 {
        return None;
    }
    let ms = if rel >= 1e6 { rel } else { rel * 1000.0 };
    epoch_iso(now + ms as i64)
}

/// 本地时间字符串 HH:MM:SS。
pub fn local_hms(ms: i64) -> String {
    let secs = ms / 1000 + local_offset_seconds(ms / 1000);
    let rem = secs.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// 日志文件路径：与可执行文件同目录 widget-rust.log。
///
/// 刻意不与 Python 版的 widget.log 混用：两者格式不同，合在一个文件里
/// 没法按行解析，也会让「这个文件是哪个版本写的」变得不清楚。
pub fn log_path() -> PathBuf {
    let exe = std::env::current_exe().ok();
    let dir = exe
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    dir.join("widget-rust.log")
}

const LOG_MAX_BYTES: u64 = 512 * 1024;

/// 追加一行日志（失败即忽略，绝不影响挂件本身）。
///
/// 超过 512KB 就把旧文件挪成 .1，只留一份历史 —— 与 Python 版同口径。
pub fn log_line(msg: &str) {
    use std::io::Write;
    let path = log_path();
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > LOG_MAX_BYTES {
            let _ = std::fs::rename(&path, path.with_extension("log.1"));
        }
    }
    let line = format!(
        "{} {}\n",
        local_hms(now_ms()),
        msg.replace('\n', " ")
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// 截断到指定字符数。
pub fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_data_dirs_include_registry_value() {
        // 用户级环境变量（注册表里的）MAVIS_DATA_DIR 必须出现在候选目录里，
        // 否则桌面端换项目后 CLI 的账本就读不到了
        if let Some(v) = read_user_env("MAVIS_DATA_DIR") {
            let v = v.trim().to_string();
            let dirs = env_data_dirs();
            assert!(
                dirs.iter().any(|p| p.to_string_lossy().contains(v.as_str())),
                "注册表里的 MAVIS_DATA_DIR 应出现在候选目录里: {}",
                v
            );
        }
    }
}