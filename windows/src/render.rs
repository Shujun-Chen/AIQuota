//! 渲染层：桌面徽章圆环（三层齐全、无底盘、适中尺寸）。

use crate::canvas::{downsample, stroke_arc, Canvas};
use crate::font::{FontCache, LoadedFont};
use crate::model::Subscription;

pub const SS: u32 = 4;
pub const PCT_WARN: f64 = 70.0;
pub const PCT_HOT: f64 = 85.0;
pub const ORDER: [&str; 3] = ["fiveHour", "weekly", "monthly"];
pub const BALANCE_ONLY_KINDS: [&str; 1] = ["deepseek-balance"];

pub fn has_balance(sub: &Subscription) -> bool {
    if !sub.windows.is_empty() {
        return false;
    }
    sub.balance.as_ref().map(|b| !b.entries.is_empty()).unwrap_or(false)
}

pub fn is_balance_only(sub: &Subscription) -> bool {
    if BALANCE_ONLY_KINDS.contains(&sub.kind.as_str()) {
        return true;
    }
    has_balance(sub)
}

pub fn badge_subs<'a>(data: &'a [Subscription]) -> Vec<&'a Subscription> {
    data.iter()
        .filter(|s| !is_balance_only(s) && (s.windows.contains_key("fiveHour") || !s.ok))
        .collect()
}

/// 徽章圆心的统一公式（绘制与悬停命中严格共用）。
fn badge_center_x(sp: &BadgeSpec, index: usize) -> f32 {
    sp.pad_x + sp.r_out + (index as f32) * (sp.r_out * 2.0 + sp.gap_badges)
}

fn badge_bar_h(sp: &BadgeSpec) -> f32 {
    sp.bar_h.max(sp.r_out * 2.0 + 2.0)
}

/// 悬停弹窗的触发热区：**只有最左边那枚徽章圆环**才触发。
/// 徽章条变长后，如果整条都算热区，鼠标滑过旁边徽章很容易误触弹窗。
pub fn ring_hit_test(data: &[Subscription], lx: f32, ly: f32) -> bool {
    let subs = badge_subs(data);
    let _first = match subs.first() {
        Some(s) => s,
        None => return false,
    };
    let sp = BADGE_SPECS[ACTIVE_SPEC];
    let cy = badge_bar_h(&sp) / 2.0;
    let reach = sp.r_out + 2.5;
    let cx = badge_center_x(&sp, 0);
    let dx = lx - cx;
    let dy = ly - cy;
    dx * dx + dy * dy <= reach * reach
}

pub fn render(data: &[Subscription], _error: Option<&str>, _backdrop_luma: Option<f64>, fonts: &FontCache) -> Canvas {
    render_badges_scale_sp(data, &BADGE_SPECS[ACTIVE_SPEC], 1.0, fonts)
}

pub fn render_candidate_strips(data: &[Subscription], fonts: &FontCache) -> Vec<Canvas> {
    BADGE_SPECS.iter().map(|sp| render_badges_scale_sp(data, sp, 1.0, fonts)).collect()
}

#[derive(Clone, Copy)]
pub struct BadgeSpec {
    pub r_out: f32,
    pub w: f32,
    pub bar_h: f32,
    pub pad_x: f32,
    pub gap_badges: f32,
    pub top_px: f32,
    pub mid_px: f32,
    pub icon_box: f32,
    pub layer_gap: f32,
}

pub const BADGE_SPECS: [BadgeSpec; 3] = [
    BadgeSpec { r_out: 19.0, w: 2.5, bar_h: 38.0, pad_x: 4.0, gap_badges: 9.0, top_px: 8.2, mid_px: 11.5, icon_box: 8.0, layer_gap: 2.6 },
    BadgeSpec { r_out: 21.0, w: 2.6, bar_h: 42.0, pad_x: 4.0, gap_badges: 10.0, top_px: 8.5, mid_px: 12.5, icon_box: 8.8, layer_gap: 3.0 },
    BadgeSpec { r_out: 23.0, w: 2.8, bar_h: 46.0, pad_x: 4.0, gap_badges: 11.0, top_px: 9.0, mid_px: 13.0, icon_box: 9.5, layer_gap: 3.2 },
];
pub const ACTIVE_SPEC: usize = 0;

const GAUGE_START_DEG: f32 = 135.0;
const GAUGE_SWEEP_DEG: f32 = 265.0;
const GAUGE_END_DEG: f32 = GAUGE_START_DEG + GAUGE_SWEEP_DEG - 360.0; // 40°

const TRACK_INK: [u8; 4] = [96, 102, 116, 112];
const TOP_INK: [u8; 4] = [86, 90, 102, 234];
const MID_INK: [u8; 4] = [24, 26, 32, 252];
const ICON_INK_T: [u8; 4] = [70, 75, 88, 238];

fn badge_status_color(p: f64) -> [u8; 3] {
    if p >= PCT_HOT {
        [232, 76, 60]
    } else if p >= PCT_WARN {
        [220, 148, 26]
    } else {
        [30, 172, 120]
    }
}

struct InkInfo {
    w: f32,
    h: f32,
    left: f32,
    top_off: f32,
}

fn text_ink_info(font: &LoadedFont, text: &str) -> InkInfo {
    let fs = SS as f32;
    let ascent = font.ascent();
    let mut pen: f32 = 0.0;
    let mut min_l = f32::MAX;
    let mut max_r = f32::MIN;
    let mut max_top = f32::MIN;
    let mut min_bot = f32::MAX;
    for ch in text.chars() {
        if let Some(g) = font.glyph(ch) {
            if g.width > 0 && g.height > 0 {
                let l = pen + g.left as f32;
                let r = l + g.width as f32;
                let t = g.top as f32;
                let b = g.top as f32 - g.height as f32;
                min_l = min_l.min(l);
                max_r = max_r.max(r);
                max_top = max_top.max(t);
                min_bot = min_bot.min(b);
            }
            pen += g.advance;
        }
    }
    if min_l > max_r {
        return InkInfo { w: 0.0, h: 0.0, left: 0.0, top_off: 0.0 };
    }
    InkInfo {
        w: (max_r - min_l) / fs,
        h: (max_top - min_bot) / fs,
        left: min_l / fs,
        top_off: (ascent - max_top) / fs,
    }
}

fn draw_ink_centered(canvas: &mut Canvas, font: &LoadedFont, cx: f32, cy_ink: f32, text: &str, color: [u8; 4]) {
    let m = text_ink_info(font, text);
    let dx = cx - m.left - m.w * 0.5;
    let dy = cy_ink - m.top_off - m.h * 0.5;
    crate::text::draw_text(canvas, font, dx * SS as f32, dy * SS as f32, text, color);
}

fn fit_font<'a>(fonts: &'a FontCache, spec_px: f32, text: &str, max_w: f32, bold: bool) -> LoadedFont<'a> {
    let mut px = spec_px;
    loop {
        let f = if bold { fonts.get_bold(px, SS) } else { fonts.get_semibold(px, SS) };
        let m = text_ink_info(&f, text);
        if m.w <= max_w || px <= 6.5 {
            return f;
        }
        px -= 0.5;
    }
}

/// 徽章口径：在所有限额窗口里取「已用百分比最高」的那个，也就是最紧张的窗口。
///
/// 圆弧、中层数字、顶层重置倒计时三者统一指向这个窗口，
/// 避免「弧画 5h、数字写月度」这种自相矛盾的观感。
/// 同百分比时按 fiveHour > weekly > monthly 取先重置的窗口（更紧迫）。
const TIGHT_WINDOW_ORDER: [&str; 3] = ["fiveHour", "weekly", "monthly"];

/// 返回 (已用百分比, 重置时间 ISO, 窗口 key)。
fn badge_tight_window(sub: &Subscription) -> (Option<f64>, Option<String>, &'static str) {
    let mut best: Option<(f64, Option<String>, &'static str)> = None;
    for key in TIGHT_WINDOW_ORDER.iter() {
        if let Some(win) = sub.windows.get(*key) {
            if let Some(p) = win.percent {
                let p = p.clamp(0.0, 100.0);
                if best.as_ref().map(|(bp, _, _)| p > *bp).unwrap_or(true) {
                    best = Some((p, win.reset_at.clone(), *key));
                }
            }
        }
    }
    match best {
        Some((p, r, k)) => (Some(p), r, k),
        None => (None, None, ""),
    }
}

/// 顶层倒计时前缀：月/周窗口带标签，免得「2h」看不出是哪个窗口的额度。
fn tight_window_label(key: &str) -> &'static str {
    match key {
        "monthly" => "月",
        "weekly" => "周",
        _ => "",
    }
}

fn short_reset(iso: &str) -> String {
    let h = crate::tooltip::reset_hint(iso);
    if h.is_empty() {
        return String::new();
    }
    if let Some(idx) = h.find('天') {
        return format!("{}天", &h[..idx]);
    }
    if let Some(idx) = h.find('时') {
        return format!("{}h", &h[..idx]);
    }
    if let Some(idx) = h.find('分') {
        return format!("{}m", &h[..idx]);
    }
    h
}

struct Pos {
    icon_cy: f32,
    mid_cy: f32,
    top_cy: f32,
    icon_ink_h: f32,
    m_top_h: f32,
    m_mid_h: f32,
    m_top_w: f32,
    m_mid_w: f32,
}

fn compute_positions(kind: &str, f_top: &LoadedFont, f_mid: &LoadedFont, top_text: &str, mid_text: &str, sp: &BadgeSpec, cy: f32, scale: f32) -> Pos {
    let r_mid = (sp.r_out - sp.w / 2.0) * scale;
    let a1 = GAUGE_START_DEG.to_radians();
    let a2 = GAUGE_END_DEG.to_radians();
    let icon_cy = cy + r_mid * (a1.sin() + a2.sin()) * 0.5;
    let (_, ih) = crate::icons::brand_icon_ink_size(kind, sp.icon_box * scale, sp.icon_box * scale);
    let m_top = text_ink_info(f_top, top_text);
    let m_mid = text_ink_info(f_mid, mid_text);
    let gap = sp.layer_gap * scale;
    let icon_top = icon_cy - ih * 0.5;
    let mid_bot = icon_top - gap;
    let mid_cy = mid_bot - m_mid.h * 0.5;
    let top_bot = (mid_bot - m_mid.h) - gap;
    let top_cy = top_bot - m_top.h * 0.5;
    Pos { icon_cy, mid_cy, top_cy, icon_ink_h: ih, m_top_h: m_top.h, m_mid_h: m_mid.h, m_top_w: m_top.w, m_mid_w: m_mid.w }
}

fn draw_badge_spec(canvas: &mut Canvas, sub: &Subscription, cx: f32, cy: f32, sp: &BadgeSpec, fonts: &FontCache, scale: f32) {
    let fs = SS as f32;
    let r_mid = (sp.r_out - sp.w / 2.0) * scale;
    let w = sp.w * scale;
    let r_in = r_mid - w / 2.0;

    // 纯透明内底：不画任何底盘背景
    if !sub.ok {
        for i in 0..4 {
            let start = GAUGE_START_DEG + (i as f32) * (GAUGE_SWEEP_DEG / 4.0);
            stroke_arc(canvas, cx * fs, cy * fs, r_mid * fs, start, GAUGE_SWEEP_DEG / 6.0, w * fs, [232, 76, 60, 210]);
        }
        crate::icons::draw_brand_icon(canvas, &sub.kind, cx, cy + r_mid * 0.67, sp.icon_box * scale, sp.icon_box * scale, ICON_INK_T);
        return;
    }

    stroke_arc(canvas, cx * fs, cy * fs, r_mid * fs, GAUGE_START_DEG, GAUGE_SWEEP_DEG, w * fs, TRACK_INK);
    // 圆弧与中层数字同源：都取「最紧张的窗口」的已用百分比，弧与数字永远一致。
    let (tight_pct, tight_reset, tight_key) = badge_tight_window(sub);
    if let Some(u) = tight_pct {
        if u >= 1.2 {
            let sweep = (u / 100.0 * GAUGE_SWEEP_DEG as f64) as f32;
            let c = badge_status_color(u);
            stroke_arc(canvas, cx * fs, cy * fs, r_mid * fs, GAUGE_START_DEG, sweep, w * fs, [c[0], c[1], c[2], 238]);
        }
    }

    // 顶层：该窗口的重置倒计时；月/周带标签，避免「2h」看不出是哪个窗口。
    let mut top_text = String::new();
    if let Some(iso) = tight_reset.as_deref() {
        let hint = short_reset(iso);
        if !hint.is_empty() {
            top_text = format!("{}{}", tight_window_label(tight_key), hint);
        }
    }
    if top_text.is_empty() {
        top_text = "--".to_string();
    }
    let mid_text = match tight_pct {
        Some(u) if u > 0.0 && u < 1.0 => "<1%".to_string(),
        Some(u) => format!("{}%", u.round() as i64),
        None => "--".to_string(),
    };

    let inner_d = 2.0 * r_in - 2.4;
    let f_top = fit_font(fonts, sp.top_px * scale, &top_text, inner_d * 0.88, false);
    let f_mid = fit_font(fonts, sp.mid_px * scale, &mid_text, inner_d, true);
    let p = compute_positions(&sub.kind, &f_top, &f_mid, &top_text, &mid_text, sp, cy, scale);

    draw_ink_centered(canvas, &f_top, cx, p.top_cy, &top_text, TOP_INK);
    draw_ink_centered(canvas, &f_mid, cx, p.mid_cy, &mid_text, MID_INK);
    crate::icons::draw_brand_icon(canvas, &sub.kind, cx, p.icon_cy, sp.icon_box * scale, sp.icon_box * scale, ICON_INK_T);
}

fn render_badges_scale_sp(data: &[Subscription], sp: &BadgeSpec, scale: f32, fonts: &FontCache) -> Canvas {
    let subs = badge_subs(data);
    let h = (badge_bar_h(sp) * scale).round().max(1.0) as u32;
    let w = if subs.is_empty() {
        32u32
    } else {
        (badge_center_x(sp, subs.len() - 1) + sp.r_out + sp.pad_x).mul_add(scale, 0.0).round() as u32
    };
    let mut canvas = Canvas::new(w * SS, h * SS);
    if subs.is_empty() {
        return downsample(&canvas, w, h, SS);
    }
    let cy = h as f32 / 2.0;
    for (i, sub) in subs.iter().enumerate() {
        let cx = badge_center_x(sp, i) * scale;
        draw_badge_spec(&mut canvas, sub, cx, cy, sp, fonts, scale);
    }
    downsample(&canvas, w, h, SS)
}

pub fn render_badge_preview_board(_data: &[Subscription], _fonts: &FontCache) -> Canvas {
    Canvas::new(2, 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Balance, BalanceEntry, Win};

    #[test]
    fn tight_window_picks_max_used_pct() {
        let mk = |id: &str, kind: &str, pairs: Vec<(&str, f64, Option<&str>)>| {
            let mut w = std::collections::BTreeMap::new();
            for (k, p, r) in pairs {
                w.insert(k.to_string(), Win { percent: Some(p), used: None, limit: None, reset_at: r.map(|s| s.to_string()), status: None });
            }
            Subscription { id: id.into(), title: id.into(), kind: kind.into(), ok: true, windows: w, balance: None, source: "api".into(), model: None, notes: Vec::new(), error: None }
        };
        // OpenCode：5h 3% / weekly 6% / monthly 97% → 取月（percent 是已用，不是剩余）
        let oc = mk("opencode", "opencode", vec![
            ("fiveHour", 3.0, Some("2026-12-28T10:04:34Z")),
            ("weekly", 6.0, Some("2027-01-04T00:00:00Z")),
            ("monthly", 97.0, Some("2027-01-03T01:55:59Z")),
        ]);
        let (p, reset, key) = badge_tight_window(&oc);
        assert_eq!(p, Some(97.0), "应取已用最高的月窗口");
        assert_eq!(key, "monthly");
        assert!(reset.is_some());
        // Kimi：5h 0% / monthly 100% → 取月
        let kimi = mk("kimi", "kimi-coding", vec![
            ("fiveHour", 0.0, Some("2026-12-28T10:34:34Z")),
            ("monthly", 100.0, Some("2026-12-28T08:35:23Z")),
        ]);
        assert_eq!(badge_tight_window(&kimi).0, Some(100.0));
        assert_eq!(badge_tight_window(&kimi).2, "monthly");
        // OpenDesign：5h 27.9% / weekly 69.9% → 取周
        let od = mk("opendesign-plan", "opendesign-plan", vec![
            ("fiveHour", 27.874, Some("2026-12-28T06:45:45Z")),
            ("weekly", 69.936, Some("2026-12-29T07:45:45Z")),
        ]);
        let (p2, _, key2) = badge_tight_window(&od);
        assert!((p2.unwrap() - 69.936).abs() < 1e-9);
        assert_eq!(key2, "weekly");
        // 同百分比时取先重置的短窗口（5h > weekly > monthly）
        let tie = mk("tie", "kimi-coding", vec![("fiveHour", 50.0, None), ("monthly", 50.0, None)]);
        assert_eq!(badge_tight_window(&tie).2, "fiveHour");
        // 顶层标签：月/周带前缀，5h 不带
        assert_eq!(tight_window_label("monthly"), "月");
        assert_eq!(tight_window_label("weekly"), "周");
        assert_eq!(tight_window_label("fiveHour"), "");
    }

    #[test]
    fn only_leftmost_ring_triggers_tip() {
        let mut windows = std::collections::BTreeMap::new();
        windows.insert("fiveHour".into(), Win { percent: Some(30.0), used: None, limit: None, reset_at: None, status: None });
        let mk = |id: &str, title: &str, kind: &str| Subscription {
            id: id.into(), title: title.into(), kind: kind.into(), ok: true,
            windows: windows.clone(), balance: None, source: "api".into(), model: None, notes: Vec::new(), error: None,
        };
        let data = vec![mk("kimi", "Kimi", "kimi-coding"), mk("od", "OpenDesign", "opendesign-plan")];
        let sp = BADGE_SPECS[ACTIVE_SPEC];
        let cy = badge_bar_h(&sp) / 2.0;
        assert_eq!(badge_subs(&data).len(), 2);
        // 最左边（index 0）圆环中心触发
        assert!(ring_hit_test(&data, badge_center_x(&sp, 0), cy));
        // 第二枚圆环中心、边缘都不触发
        assert!(!ring_hit_test(&data, badge_center_x(&sp, 1), cy));
        assert!(!ring_hit_test(&data, badge_center_x(&sp, 1) - sp.r_out - 2.0, cy));
        assert!(!ring_hit_test(&data, badge_center_x(&sp, 1) + sp.r_out + 2.0, cy));
    }

    #[test]
    fn final_geometry_nonoverlap_and_hit_consistent() {
        let deepseek = Subscription {
            id: "ds".into(), title: "DeepSeek".into(), kind: "deepseek-balance".into(), ok: true,
            windows: Default::default(),
            balance: Some(Balance { entries: vec![BalanceEntry { currency: "CNY".into(), total: Some(10.0), granted: None, topped_up: None }], expiry: None }),
            source: "balance".into(), model: None, notes: Vec::new(), ..Default::default()
        };
        let mut windows = std::collections::BTreeMap::new();
        windows.insert("fiveHour".into(), Win { percent: Some(40.0), used: None, limit: None, reset_at: None, status: None });
        windows.insert("monthly".into(), Win { percent: Some(60.0), used: None, limit: None, reset_at: None, status: None });
        let k = Subscription {
            id: "k".into(), title: "Kimi".into(), kind: "kimi-coding".into(), ok: true,
            windows, balance: None, source: "api".into(), model: None, notes: Vec::new(), error: None,
        };
        let data = vec![k, deepseek];
        let fonts = FontCache::new();
        let cv = render(&data, None, None, &fonts);
        let sp0 = BADGE_SPECS[ACTIVE_SPEC];
        assert_eq!(cv.h as f32, badge_bar_h(&sp0));
        assert!(ring_hit_test(&data, badge_center_x(&sp0, 0), cv.h as f32 / 2.0));

        for sp in BADGE_SPECS.iter() {
            let r_mid = sp.r_out - sp.w / 2.0;
            let r_in = r_mid - sp.w / 2.0;
            let inner_d = 2.0 * r_in - 2.4;
            for kind in ["kimi-coding", "opendesign-plan"] {
                for ts in ["4天", "5天", "12h"] {
                    for ms in ["39%", "82%"] {
                        let f_top = fit_font(&fonts, sp.top_px, ts, inner_d * 0.88, false);
                        let f_mid = fit_font(&fonts, sp.mid_px, ms, inner_d, true);
                        let p = compute_positions(kind, &f_top, &f_mid, ts, ms, sp, 0.0, 1.0);
                        let top_bot = p.top_cy + p.m_top_h * 0.5;
                        let mid_top = p.mid_cy - p.m_mid_h * 0.5;
                        let mid_bot = p.mid_cy + p.m_mid_h * 0.5;
                        let icon_top = p.icon_cy - p.icon_ink_h * 0.5;
                        assert!((mid_top - top_bot - sp.layer_gap).abs() < 1e-4);
                        assert!((icon_top - mid_bot - sp.layer_gap).abs() < 1e-4);
                        for (cy, mw, mh) in [(p.top_cy, p.m_top_w, p.m_top_h), (p.mid_cy, p.m_mid_w, p.m_mid_h)] {
                            for dx in [-mw * 0.5, mw * 0.5] {
                                for dy in [-mh * 0.5, mh * 0.5] {
                                    let d = (dx * dx + (cy + dy).powi(2)).sqrt();
                                    assert!(d <= r_in - 1.2, "d={} r_in={}", d, r_in);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
