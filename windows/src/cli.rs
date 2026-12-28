//! 配置维护模式：查看/调整监控次序、隐藏或显示订阅。
//!
//! 这些子命令只读写 config.json，**不建窗口、不取数、不碰线上进程**，
//! 因此挂件的点击穿透、悬停命中判定完全不受影响。
//!
//! 用法（在挂件所在目录执行，config.json 路径可用 DSH_CONFIG_PATH 覆盖）：
//!   dsh-usage-widget.exe --list-order              列出当前显示次序
//!   dsh-usage-widget.exe --set-order kimi,opendesign-go
//!   dsh-usage-widget.exe --hide opencode-go        停止监控某个订阅
//!   dsh-usage-widget.exe --show opencode-go        恢复监控

use crate::collect;
use crate::config;
use crate::model::Subscription;
use serde_json::Value;

/// 输出到控制台与日志。
/// 挂件是 GUI 子系统程序，从资源管理器双击运行时没有控制台，写失败就忽略；
/// 无论如何都会写进 widget-rust.log，便于事后核对。
fn emit(msg: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout(), "{}", msg);
    crate::mm_util::log_line(&format!("CLI {}", msg));
}

/// 处理配置维护子命令；返回 Some(退出码) 表示这是配置维护调用。
pub fn run(args: &[String]) -> Option<i32> {
    let val = |flag: &str| -> Option<String> {
        args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
    };
    if args.iter().any(|a| a == "--list-order") {
        return Some(match list() {
            Ok(text) => {
                emit(&text);
                0
            }
            Err(e) => {
                emit(&format!("失败：{}", e));
                1
            }
        });
    }
    if let Some(spec) = val("--set-order") {
        let ids: Vec<String> = spec
            .split([',', '，', ' ', '\t'])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        return Some(match set_order(&ids) {
            Ok(text) => {
                emit(&text);
                0
            }
            Err(e) => {
                emit(&format!("失败：{}", e));
                1
            }
        });
    }
    if let Some(target) = val("--hide") {
        return Some(match set_hidden(&target, true) {
            Ok(text) => {
                emit(&text);
                0
            }
            Err(e) => {
                emit(&format!("失败：{}", e));
                1
            }
        });
    }
    if let Some(target) = val("--show") {
        return Some(match set_hidden(&target, false) {
            Ok(text) => {
                emit(&text);
                0
            }
            Err(e) => {
                emit(&format!("失败：{}", e));
                1
            }
        });
    }
    None
}

/// 配置文件里所有订阅的 id 列表（用于报错提示）。
fn ids_of(subs: &[Value]) -> Vec<String> {
    subs.iter()
        .filter_map(|s| s.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect()
}

/// 在订阅数组里按 id 或 kind 找到一项。
fn find_sub<'a>(subs: &'a mut [Value], target: &str) -> Option<&'a mut Value> {
    subs.iter_mut().find(|s| {
        s.get("id").and_then(|v| v.as_str()) == Some(target)
            || s.get("kind").and_then(|v| v.as_str()) == Some(target)
    })
}

/// 列出当前显示次序（圆环条与弹窗一致）。
fn list() -> Result<String, String> {
    let (cfg, err) = config::load_config_safe();
    if let Some(e) = err {
        return Err(e);
    }
    let subs = cfg.get("subscriptions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    // 实际取一次数，这样列出来的就是**真实**次序：
    // 「有没有生效的额度窗口」「是不是纯余额」都只有取到数才知道。
    let (live, _live_err) = collect::collect_with_config();
    if !live.is_empty() {
        let rings = crate::render::badge_subs(&live);
        lines.push("圆环条（本体，左→右）：".to_string());
        if rings.is_empty() {
            lines.push("  （没有可画环的订阅）".to_string());
        }
        for (i, s) in rings.iter().enumerate() {
            lines.push(format!("  {}. {}  (id={}, kind={})", i + 1, s.title, s.id, s.kind));
        }
        lines.push("悬停卡片（上→下）：".to_string());
        for (i, s) in live.iter().enumerate() {
            lines.push(format!("  {}. {}  (id={}, kind={})", i + 1, s.title, s.id, s.kind));
        }
    } else {
        // 取不到数时退回按配置推算
        let items: Vec<Subscription> = subs
            .iter()
            .filter(|s| !s.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false))
            .map(|s| Subscription {
                id: s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                title: s.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                kind: s.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                ..Default::default()
            })
            .collect();
        let order = collect::user_order(&cfg);
        let effective = collect::order_subscriptions_with(items, &order);
        lines.push("当前次序（按配置推算；本次取数失败）：".to_string());
        for (i, s) in effective.iter().enumerate() {
            lines.push(format!("  {}. {}  (id={}, kind={})", i + 1, s.title, s.id, s.kind));
        }
    }
    let order = collect::user_order(&cfg);
    lines.push(format!(
        "已指定的 order：{}",
        if order.is_empty() { "（未设置，按标题首字母）".to_string() } else { order.join(" → ") }
    ));
    let hidden: Vec<String> = subs
        .iter()
        .filter(|s| s.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false))
        .map(|s| s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string())
        .collect();
    if !hidden.is_empty() {
        lines.push(format!("已隐藏（不取数、不显示、不占环位）：{}", hidden.join(", ")));
    }
    lines.push("可用命令：--set-order <id1,id2,...>  /  --set-order default  /  --hide <id>  /  --show <id>  /  --list-order".to_string());
    Ok(lines.join("\n"))
}

/// 写入用户指定的次序。未知 id 直接报错，不写坏配置。
fn set_order(ids: &[String]) -> Result<String, String> {
    let (cfg, err) = config::load_config_safe();
    if let Some(e) = err {
        return Err(e);
    }
    let subs = cfg.get("subscriptions").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    // 传 default（或留空）表示恢复默认次序：直接删掉 order 键。
    if ids.is_empty() || (ids.len() == 1 && ids[0].eq_ignore_ascii_case("default")) {
        let mut cfg = cfg;
        if let Value::Object(map) = &mut cfg {
            map.remove("order");
        }
        config::save_config(&cfg).map_err(|e| format!("写回失败：{}", e))?;
        return Ok("已恢复默认次序（按标题首字母，纯余额订阅压到最右）".to_string());
    }
    let mut resolved: Vec<String> = Vec::new();
    for want in ids {
        let hit = subs.iter().find(|s| {
            s.get("id").and_then(|v| v.as_str()) == Some(want.as_str())
                || s.get("kind").and_then(|v| v.as_str()) == Some(want.as_str())
        });
        match hit {
            Some(h) => {
                let id = h.get("id").and_then(|v| v.as_str()).unwrap_or(want).to_string();
                if !resolved.contains(&id) {
                    resolved.push(id);
                }
            }
            None => {
                return Err(format!("没有这个订阅：{}（可用：{}）", want, ids_of(&subs).join(", ")));
            }
        }
    }
    let mut cfg = cfg;
    if let Value::Object(map) = &mut cfg {
        map.insert(
            "order".to_string(),
            Value::Array(resolved.iter().map(|s| Value::String(s.clone())).collect()),
        );
    }
    config::save_config(&cfg).map_err(|e| format!("写回失败：{}", e))?;
    Ok(format!("已设置次序：{}（未列出的订阅按原规则排在后面）", resolved.join(" → ")))
}

/// 隐藏 / 恢复某个订阅（hidden:true 的订阅不取数、不显示、不占环位）。
fn set_hidden(target: &str, hide: bool) -> Result<String, String> {
    let (cfg, err) = config::load_config_safe();
    if let Some(e) = err {
        return Err(e);
    }
    let mut cfg = cfg;
    let title = {
        let subs = cfg.get_mut("subscriptions").and_then(|v| v.as_array_mut());
        let subs = match subs {
            Some(s) => s,
            None => return Err("配置里没有 subscriptions".to_string()),
        };
        let item = match find_sub(subs, target) {
            Some(i) => i,
            None => return Err(format!("没有这个订阅：{}", target)),
        };
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or(target).to_string();
        if let Value::Object(map) = item {
            if hide {
                map.insert("hidden".to_string(), Value::Bool(true));
            } else {
                map.remove("hidden");
            }
        }
        title
    };
    config::save_config(&cfg).map_err(|e| format!("写回失败：{}", e))?;
    Ok(format!(
        "{} 已{}",
        title,
        if hide { "隐藏：不再取数、不显示、不占环位" } else { "恢复显示" }
    ))
}