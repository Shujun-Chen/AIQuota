//! 主程序：挂件窗口、悬停提示、取数调度。
#![windows_subsystem = "windows"]
//!
//! 与 Python 版 usage_widget.py 的 App 类对应：
//!   - 主线程负责窗口与绘制；后台线程只做取数
//!   - 110ms 轮询鼠标位置做命中判定
//!   - 贴工作区左下角，宽 = 渲染图宽，高 34

mod aesgcm;
mod backdrop;
mod canvas;
mod cli;
mod collect;
mod config;
mod dpapi;
mod fetch;
mod font;
mod http;
mod icons;
mod layered;
mod mm_credit;
mod mm_util;
mod mm_window;
mod model;
mod render;
mod screen;
mod sha256;
mod text;
mod tip;
mod tokens;
mod tooltip;
mod wbauth;

use crate::layered::LayeredWindow;
use crate::model::{Subscription, TokenStats};
use crate::tokens::TokenSeries;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL_MS: u64 = 110;
const WIDGET_TITLE: &str = "DSH 用量圆环";
const TIP_TITLE: &str = "DSH 用量提示";

/// 后台线程产出的结果。
struct Pending {
    data: Vec<Subscription>,
    err: Option<String>,
    stamp: i64,
    ms: u64,
    /// 本轮取数的**发起**时刻。用于丢弃迟到的旧结果（看门狗重启后可能有旧线程才返回）。
    started: i64,
}

/// 今日 Token 统计的独立更新（与 HTTP 取数解耦）。
struct TokenUpdate {
    tokens: Option<TokenStats>,
    /// 近 7 日每日用量（provider 标签 → 每日序列），供卡片画折线图。
    series: TokenSeries,
}

/// 今日 Token 统计线程的刷新间隔（毫秒）。
const TOKEN_REFRESH_MS: u64 = 60_000;
/// 折线图的天数（近 7 天）。
const SERIES_DAYS: i64 = 7;
/// 折线数据的刷新间隔（毫秒）：要扫日志 + 跑 SQL，10 分钟一次足够。
const SERIES_REFRESH_MS: u64 = 600_000;
/// 单轮取数超过该时长视为卡死（毫秒）。HTTP 已有 20 秒总超时，这里是兜底。
const FETCH_STUCK_MS: u64 = 150_000;

/// 单实例互斥体（Local\ 作用域，当前会话内唯一）。
fn acquire_single_instance() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::Foundation::{HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    unsafe {
        let name = crate::layered::wide("Local\\DshUsageWidgetInstance");
        // bInitialOwner = true：新创建时本线程立即持有互斥体；
        // 若同名互斥体已存在且被别的进程持有，CreateMutexW 不会转移所有权，
        // 下面的 WaitForSingleObject 会返回 WAIT_TIMEOUT。
        let handle = CreateMutexW(None, true, windows::core::PCWSTR(name.as_ptr()));
        let h: HANDLE = match handle {
            Ok(h) => h,
            Err(_) => return None,
        };
        let rc = WaitForSingleObject(h, 0);
        if rc == WAIT_OBJECT_0 || rc == WAIT_ABANDONED {
            return Some(h);
        }
        let _ = windows::Win32::Foundation::CloseHandle(h);
        None
    }
}

fn release_single_instance(h: Option<windows::Win32::Foundation::HANDLE>) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::ReleaseMutex;
    if let Some(h) = h {
        unsafe {
            let _ = ReleaseMutex(h);
            let _ = CloseHandle(h);
        }
    }
}

fn main() {
    // 调试开关：--dump-body <bmp路径> 取数一次后导出本体图并退出。
    let args: Vec<String> = std::env::args().collect();
    // 配置维护子命令（--list-order / --set-order / --hide / --show）：
    // 只读写 config.json，不建窗口、不取数，不影响线上进程与点击穿透。
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    let dump_body = args
        .windows(2)
        .find(|w| w[0] == "--dump-body")
        .map(|w| w[1].clone());
    // 诊断开关：--mem-check 分阶段输出工作集/私有内存（KB）后退出。
    if args.iter().any(|a| a == "--mem-check") {
        let (ws, priv_kb) = mem_usage_kb();
        mm_util::log_line(&format!("MEMCHECK baseline ws={}KB priv={}KB", ws, priv_kb));
        let fonts = font::FontCache::new();
        let (d, e) = collect::collect_with_config();
        let (ws, priv_kb) = mem_usage_kb();
        mm_util::log_line(&format!("MEMCHECK collect ws={}KB priv={}KB subs={}", ws, priv_kb, d.len()));
        let dirs = {
            let (cfg, _) = config::load_config_safe();
            cfg.get("minimax")
                .and_then(|m| m.get("authDirs"))
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect::<Vec<String>>())
                .unwrap_or_default()
        };
        let toks = tokens::collect_daily_tokens(&dirs);
        let series = tokens::collect_token_series(SERIES_DAYS, &dirs);
        let model = tooltip::build_tooltip(&d, e.as_deref(), None, toks.as_ref(), &series);
        let cv = tip::render_tip(&model, &fonts);
        let (ws, priv_kb) = mem_usage_kb();
        mm_util::log_line(&format!("MEMCHECK render-tip ws={}KB priv={}KB size={}x{}", ws, priv_kb, cv.w, cv.h));
        drop(cv);
        let body = render::render(&d, e.as_deref(), None, &fonts);
        let (ws, priv_kb) = mem_usage_kb();
        mm_util::log_line(&format!("MEMCHECK render-body ws={}KB priv={}KB size={}x{}", ws, priv_kb, body.w, body.h));
        return;
    }
    // 离屏预览开关：--dump-tip <bmp路径> 取数一次导出完整悬停卡片（含今日 Token），
    // 全程不创建窗口、不移动光标，用于后台验证界面改动。
    let dump_tip = args
        .windows(2)
        .find(|w| w[0] == "--dump-tip")
        .map(|w| w[1].clone());
    if let Some(path) = dump_tip {
        let fonts = font::FontCache::new();
        let (data, err) = collect::collect_with_config();
        let auth_dirs: Vec<String> = {
            let (cfg, _) = config::load_config_safe();
            cfg.get("minimax")
                .and_then(|m| m.get("authDirs"))
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default()
        };
        let toks = tokens::collect_daily_tokens(&auth_dirs);
        let series = tokens::collect_token_series(SERIES_DAYS, &auth_dirs);
        let model = tooltip::build_tooltip(&data, err.as_deref(), Some(mm_util::now_ms()), toks.as_ref(), &series);
        let t_render = Instant::now();
        let tip_canvas = tip::render_tip(&model, &fonts);
        let render_ms = t_render.elapsed().as_millis();
        let _ = canvas::save_bmp(&tip_canvas, &path);
        if let Ok(text) = serde_json::to_string_pretty(&model) {
            let _ = std::fs::write(path.replace(".bmp", ".json"), text);
        }
        mm_util::log_line(&format!("DUMP-TIP {} {}x{} renderMs={}", path, tip_canvas.w, tip_canvas.h, render_ms));
        return;
    }

    // 离屏预览新版徽章圆环三方案（不开窗口、不动光标、不影响线上进程）
    if let Some(pos) = args.iter().position(|a| a == "--dump-ring-preview") {
        if let Some(path) = args.get(pos + 1) {
            let fonts = font::FontCache::new();
            let (data, _err) = collect::collect_with_config();
            let _ = render::render_badge_preview_board(&data, &fonts);
            let strips = render::render_candidate_strips(&data, &fonts);
            for (i, s) in strips.iter().enumerate() {
                let raw_path = path.replace(".bmp", &format!("_c{}.rgba", i));
                let mut buf: Vec<u8> = Vec::with_capacity(8 + s.data.len());
                buf.extend_from_slice(&s.w.to_le_bytes());
                buf.extend_from_slice(&s.h.to_le_bytes());
                buf.extend_from_slice(&s.data);
                let _ = std::fs::write(&raw_path, buf);
            }
            return;
        }
    }
    if let Some(path) = dump_body {
        let fonts = font::FontCache::new();
        let (data, err) = collect::collect_with_config();
        let toks = {
            let (cfg, _) = config::load_config_safe();
            let auth_dirs: Vec<String> = cfg
                .get("minimax")
                .and_then(|m| m.get("authDirs"))
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            tokens::collect_daily_tokens(&auth_dirs)
        };
        // 对照渲染时排除「今日 Token」块与时间戳，保证与 Python 侧输入一致。
        let _ = &toks;
        let model = tooltip::build_tooltip(&data, err.as_deref(), None, None, &TokenSeries::new());
        let tip_canvas = tip::render_tip(&model, &fonts);
        let tip_path = path.replace(".bmp", "_tip.bmp");
        let _ = canvas::save_bmp(&tip_canvas, &tip_path);
        if let Ok(text) = serde_json::to_string_pretty(&model) {
            let _ = std::fs::write(path.replace(".bmp", "_tipmodel.json"), text);
        }
        let canvas = render::render(&data, err.as_deref(), None, &fonts);
        // 同时导出取到的数据，便于用另一实现渲染同一份输入做像素对照。
        let json_path = path.replace(".bmp", ".json");
        if let Ok(text) = serde_json::to_string_pretty(&data) {
            let _ = std::fs::write(&json_path, text);
        }
        match canvas::save_bmp(&canvas, &path) {
            Ok(()) => {
                mm_util::log_line(&format!("DUMP {} {}x{}", path, canvas.w, canvas.h));
            }
            Err(e) => {
                mm_util::log_line(&format!("DUMP-FAIL {:?}", e));
            }
        }
        return;
    }
    let mutex = acquire_single_instance();
    if mutex.is_none() {
        mm_util::log_line("EXIT another instance holds the mutex");
        return;
    }
    let result = std::panic::catch_unwind(run_app);
    release_single_instance(mutex);
    if result.is_err() {
        mm_util::log_line("FATAL panic in main loop");
        std::process::exit(1);
    }
}

/// 主循环。
fn run_app() {
    mm_util::log_line("START");
    let fonts = font::FontCache::new();
    let wa = screen::work_area();
    let mut widget = match LayeredWindow::new(WIDGET_TITLE, wa.0, wa.1, 100, render::BADGE_SPECS[render::ACTIVE_SPEC].bar_h as i32) {
        Some(w) => w,
        None => return,
    };
    let mut tip = match LayeredWindow::new(TIP_TITLE, wa.0, wa.1, 100, 100) {
        Some(w) => w,
        None => return,
    };

    let (tx, rx): (Sender<Pending>, Receiver<Pending>) = std::sync::mpsc::channel();
    let pending: Arc<Mutex<Option<Pending>>> = Arc::new(Mutex::new(None));
    // 今日 Token 统计走独立线程：HTTP 某个接口卡住时，Token 仍能照常刷新。
    let (tok_tx, tok_rx): (Sender<TokenUpdate>, Receiver<TokenUpdate>) = std::sync::mpsc::channel();
    {
        let tok_tx = tok_tx.clone();
        std::thread::spawn(move || {
            let mut series_cache: TokenSeries = TokenSeries::new();
            let mut series_at: Option<Instant> = None;
            loop {
                let auth_dirs: Vec<String> = {
                    let (cfg, _) = config::load_config_safe();
                    cfg.get("minimax")
                        .and_then(|m| m.get("authDirs"))
                        .and_then(|a| a.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default()
                };
                let toks = tokens::collect_daily_tokens(&auth_dirs);
                // 7 日折线要扫日志 + 跑 SQL，每 10 分钟刷一次就够
                if series_at
                    .map(|t| t.elapsed() >= Duration::from_millis(SERIES_REFRESH_MS))
                    .unwrap_or(true)
                {
                    series_cache = tokens::collect_token_series(SERIES_DAYS, &auth_dirs);
                    series_at = Some(Instant::now());
                }
                // 记一行 Token 统计，便于从日志确认「今日 Token」是否持续增长
                if let Some(t) = &toks {
                    mm_util::log_line(&format!(
                        "TOKEN total={} groups={}",
                        t.total,
                        t.groups.len()
                    ));
                } else {
                    mm_util::log_line("TOKEN total=0 groups=0");
                }
                if tok_tx.send(TokenUpdate { tokens: toks, series: series_cache.clone() }).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(TOKEN_REFRESH_MS));
            }
        });
    }

    let mut data: Vec<Subscription> = Vec::new();
    let mut last_error: Option<String> = None;
    let mut last_fetch: Option<i64> = None;
    let mut tokens: Option<TokenStats> = None;
    // 近 7 日每日用量（provider 标签 → 每日序列），供卡片画折线图
    let mut series: TokenSeries = TokenSeries::new();
    let mut refresh_ms = config::DEFAULT_REFRESH_MS;
    let mut hovering = false;
    let mut tip_visible = false;
    let mut fg_hwnd = screen::foreground_window();
    let mut fetching = false;
    // 当前这轮取数的发起时刻（看门狗 + 丢弃陈旧结果）
    let mut fetch_started_ms: Option<i64> = None;
    let mut rect = (wa.0, wa.1, wa.0 + 100, wa.1 + render::BADGE_SPECS[render::ACTIVE_SPEC].bar_h as i32);

    // 首帧：先按默认位置采样一次壁纸亮度，位置确定后会在下次取数时重采。
    let mut luma: Option<f64> = backdrop::sample_luma(backdrop::sample_band(
        (wa.0, wa.3 - render::BADGE_SPECS[render::ACTIVE_SPEC].bar_h as i32, wa.0 + 72, wa.3),
        wa,
    ));
    render_now(&mut widget, &data, &last_error, luma, &fonts, wa, &mut rect);

    let mut last_attempt = Instant::now() - Duration::from_millis(refresh_ms);
    loop {
        std::thread::sleep(Duration::from_millis(POLL_MS));
        pump_messages();

        // 自愈：系统的“显示桌面”/最小化命令可能把挂件最小化、隐藏或清掉置顶。
        // 每轮无焦点检查一次，状态异常时用 SW_SHOWNOACTIVATE 还原并重新置顶。
        widget.ensure_pinned(rect.0, rect.1, (rect.2 - rect.0).max(1), (rect.3 - rect.1).max(1));
        if tip_visible {
            let (tx, ty) = tip.current_pos();
            tip.ensure_pinned(tx, ty, tip.width.max(1), tip.height.max(1));
        }

        // 消费后台结果
        if let Ok(p) = rx.try_recv() {
            // 看门狗重启取数后，可能有更早发起但更晚返回的旧结果，直接丢弃
            let stale = match fetch_started_ms {
                Some(prev_started) => p.started < prev_started,
                None => false,
            };
            if stale {
                mm_util::log_line(&format!("FETCH-STALE started={} ignored", p.started));
            } else {
                fetch_started_ms = Some(p.started);
                data = p.data;
                last_error = p.err;
                last_fetch = Some(p.stamp);
                refresh_ms = p.ms;
                *pending.lock().unwrap() = None;
                fetching = false;
                // 壁纸亮度：每次取数后重采（壁纸可能换了），采不到就沿用上一次结果，
                // 避免一次偶发失败导致配色跳变。与 Python 版口径一致。
                let band = backdrop::sample_band(rect, wa);
                if let Some(v) = backdrop::sample_luma(band) {
                    luma = Some(v);
                }
                render_now(&mut widget, &data, &last_error, luma, &fonts, wa, &mut rect);
                if tip_visible {
                    refresh_tip(&mut tip, &data, &last_error, last_fetch, &tokens, &series, &fonts, wa, rect);
                }
            }
        }

        // 到点取数
        if !fetching && last_attempt.elapsed() >= Duration::from_millis(refresh_ms) {
            fetching = true;
            last_attempt = Instant::now();
            let started = mm_util::now_ms();
            fetch_started_ms = Some(started);
            let tx = tx.clone();
            std::thread::spawn(move || {
                let (d, err) = collect::collect_with_config();
                if let Some(e) = &err {
                    mm_util::log_line(&format!("FETCH-FAIL {}", e));
                } else {
                    mm_util::log_line(&format!("FETCH-OK subs={}", d.len()));
                }
                let ms = {
                    let (cfg, _) = config::load_config_safe();
                    config::refresh_ms(&cfg)
                };
                let _ = tx.send(Pending {
                    data: d,
                    err,
                    stamp: mm_util::now_ms(),
                    ms,
                    started,
                });
            });
        }

        // 取数看门狗：万一还有卡死的路径（例如本地文件系统阻塞），
        // 超过阈值就放弃等待、允许下一轮重新发起，避免卡片永久不再更新。
        if fetching {
            if let Some(s) = fetch_started_ms {
                if mm_util::now_ms() - s > FETCH_STUCK_MS as i64 {
                    mm_util::log_line(&format!("FETCH-STUCK started={} restarting", s));
                    fetching = false;
                }
            }
        }

        // 消费 Token 统计更新（独立线程，不受 HTTP 卡住影响）
        if let Ok(tu) = tok_rx.try_recv() {
            tokens = tu.tokens;
            series = tu.series;
            if tip_visible {
                refresh_tip(&mut tip, &data, &last_error, last_fetch, &tokens, &series, &fonts, wa, rect);
            }
        }

        // 悬停判定
        let inside = cursor_on_ring(&data, rect);
        if inside && !hovering {
            hovering = true;
            tip_visible = true;
            if let Some((tx, ty)) = refresh_tip(&mut tip, &data, &last_error, last_fetch, &tokens, &series, &fonts, wa, rect) {
                if !animate_tip_in(&mut tip, &data, rect, tx, ty) {
                    hovering = false;
                    tip_visible = false;
                    tip.hide();
                }
            }
        } else if !inside && hovering {
            if animate_tip_out(&mut tip, &data, rect) {
                hovering = false;
                tip_visible = false;
                tip.hide();
            }
        }

        // 前台窗口变化时抬一次 Z 序
        if let Some(fg) = screen::foreground_window() {
            if fg_hwnd.map(|h| h != fg).unwrap_or(true) {
                fg_hwnd = Some(fg);
                widget.raise_z();
                if tip_visible {
                    tip.raise_z();
                }
            }
        }
    }
}

/// 当前进程 (工作集, 私有提交)（KB）。
fn mem_usage_kb() -> (u64, u64) {
    unsafe {
        let mut c = windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS::default();
        let ok = windows::Win32::System::ProcessStatus::GetProcessMemoryInfo(
            windows::Win32::System::Threading::GetCurrentProcess(),
            &mut c,
            std::mem::size_of::<windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok();
        if ok {
            ((c.WorkingSetSize / 1024) as u64, (c.PagefileUsage / 1024) as u64)
        } else {
            (0, 0)
        }
    }
}

/// 处理窗口消息。
///
/// 主循环是「睡一觉 + 轮询」模型。如果线程完全不处理消息，Windows 会认为
/// 这个窗口所属线程无响应，鼠标移上去就显示忙碌光标。这里每次轮询排空消息队列。
fn pump_messages() {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// 重画本体并更新位置。
fn render_now(
    widget: &mut LayeredWindow,
    data: &[Subscription],
    error: &Option<String>,
    luma: Option<f64>,
    fonts: &font::FontCache,
    wa: (i32, i32, i32, i32),
    rect: &mut (i32, i32, i32, i32),
) {
    let canvas = render::render(data, error.as_deref(), luma, fonts);
    let w = canvas.w as i32;
    let h = canvas.h as i32;
    let x = wa.0;
    let y = wa.3 - h;
    let new_rect = (x, y, x + w, y + h);
    if *rect != new_rect {
        *rect = new_rect;
        widget.move_to(x, y, w, h);
    }
    widget.blit(&canvas, x, y);
}

/// 重画提示卡片。
fn refresh_tip(
    tip: &mut LayeredWindow,
    data: &[Subscription],
    error: &Option<String>,
    last_fetch: Option<i64>,
    tokens: &Option<TokenStats>,
    series: &TokenSeries,
    fonts: &font::FontCache,
    wa: (i32, i32, i32, i32),
    rect: (i32, i32, i32, i32),
) -> Option<(i32, i32)> {
    let model = tooltip::build_tooltip(data, error.as_deref(), last_fetch, tokens.as_ref(), series);
    let canvas = tip::render_tip(&model, fonts);
    let w = canvas.w as i32;
    let h = canvas.h as i32;
    let x = (rect.0 - tip::MARGIN_LEFT).clamp(wa.0, (wa.2 - w).max(wa.0));
    let mut y = rect.1 - (h - tip::MARGIN_BOTTOM) - 6;
    if y < wa.1 {
        y = wa.1;
    }
    tip.move_to(x, y, w, h);
    tip.blit(&canvas, x, y);
    Some((x, y))
}

fn cursor_on_ring(data: &[Subscription], rect: (i32, i32, i32, i32)) -> bool {
    match screen::cursor_pos() {
        Some((mx, my)) => {
            let lx = (mx - rect.0) as f32;
            let ly = (my - rect.1) as f32;
            render::ring_hit_test(data, lx, ly)
        }
        None => false,
    }
}

/// 悬停弹出动画：260ms 三次方缓出，淡入 + 向上滑入 10px。
/// 只调整分层窗口的 SourceConstantAlpha 与目标位置，复用已有 DIB，内存零增长。
/// 返回 false 表示动画期间鼠标已划走，调用方应直接隐藏。
fn animate_tip_in(tip: &mut LayeredWindow, data: &[Subscription], rect: (i32, i32, i32, i32), tx: i32, ty: i32) -> bool {
    const DURATION_MS: u64 = 260;
    const SLIDE_PX: f32 = 10.0;
    let start = Instant::now();
    loop {
        let elapsed = start.elapsed().as_millis() as u64;
        if elapsed >= DURATION_MS {
            tip.present_at(tx, ty, 255);
            return true;
        }
        if !cursor_on_ring(data, rect) {
            return false;
        }
        let t = (elapsed as f32 / DURATION_MS as f32).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        let dy = (SLIDE_PX * (1.0 - ease)).round() as i32;
        let alpha = (255.0 * ease).round().clamp(1.0, 255.0) as u8;
        tip.present_at(tx, ty + dy, alpha);
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }
}

/// 移出快速淡出（110ms），若中途移回圆环则恢复显示并取消隐藏。
fn animate_tip_out(tip: &mut LayeredWindow, data: &[Subscription], rect: (i32, i32, i32, i32)) -> bool {
    const DURATION_MS: u64 = 110;
    let start = Instant::now();
    loop {
        if cursor_on_ring(data, rect) {
            let pos = tip.current_pos();
            tip.present_at(pos.0, pos.1, 255);
            return false;
        }
        let elapsed = start.elapsed().as_millis() as u64;
        if elapsed >= DURATION_MS {
            return true;
        }
        let t = (elapsed as f32 / DURATION_MS as f32).clamp(0.0, 1.0);
        let alpha = (255.0 * (1.0 - t)).round().clamp(1.0, 255.0) as u8;
        let pos = tip.current_pos();
        tip.present_at(pos.0, pos.1, alpha);
        pump_messages();
        std::thread::sleep(Duration::from_millis(16));
    }
}