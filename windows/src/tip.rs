//! 悬停明细卡片渲染（深色玻璃仪表盘版，参考 AI 用量面板风格）。
//!
//! 版式：
//!   - 整卡为不透明深蓝紫渐变 + 暖橙/紫/青径向光晕，四角大圆角 + 柔和外投影；
//!   - 左上超大今日 Token 数字 + 单位，下方一行调用端摘要，右上更新时间；
//!   - 中部双列订阅网格：官方图标 + 名称 + 计划标签，右上是最高已用/积分/余额，
//!     窗口用「标签+百分比」并排细彩条 + 重置倒计时，余额行独立，备注小字换行；
//!   - 纯余额订阅（DeepSeek）用通栏余额条；
//!   - 底部「今日 Token 明细」按调用端分两栏：组头小计 + 占比条 + 子项圆点/金额/占比。
//!
//! 约束：卡片内部最终像素 alpha 一律为 255（分层窗口半透明洞的历史坑）；
//! 仅卡片外圈的柔和投影使用 alpha < 255，画在透明像素上，预乘合成干净。

use crate::canvas::{draw_line, fill_circle, fill_rect, fill_rounded_rect, resize, stroke_rounded_rect, Canvas};
use crate::font::{FontCache, LoadedFont};
use crate::icons::draw_brand_icon_ss as draw_brand_icon;
use crate::model::{TipBlock, TipModel, TipRow};
use crate::render::{PCT_HOT, PCT_WARN};
use crate::text::draw_text;

/// 弹窗面积较大，用 2× 超采样兼顾抗锯齿与渲染耗时（约 4× 提速）。
const SS_TIP: u32 = 2;
const FS: f32 = SS_TIP as f32;

// ── 画布与卡片几何（逻辑像素）──
const CARD_W: f32 = 480.0;
const M_LEFT: f32 = 12.0;
const M_RIGHT: f32 = 12.0;
const M_TOP: f32 = 10.0;
const M_BOTTOM: f32 = 22.0;
/// 整张卡片等比缩小的系数：卡片内容（字号、间距、图标）整体变小，
/// 不是只改卡片尺寸。1.0 = 不缩。
const TIP_SCALE: f32 = 0.9;

/// 供 main.rs 窗口定位扣除透明投影边距（已按 TIP_SCALE 折算）。
pub const MARGIN_LEFT: i32 = 11;
pub const MARGIN_BOTTOM: i32 = 20;

// 卡片圆角：桌面端不做大圆角，只留一点收边
const CARD_R: f32 = 6.0;

const PAD_X: f32 = 14.0;
const PAD_TOP: f32 = 16.0;
const PAD_BOTTOM: f32 = 18.0;

const HEADER_LABEL_H: f32 = 15.0;
const HEADER_BIG_H: f32 = 42.0;
const HEADER_DIV_GAP_TOP: f32 = 16.0;
const HEADER_DIV_GAP_BOT: f32 = 14.0;

const GRID_GAP_X: f32 = 8.0;
const GRID_GAP_Y: f32 = 14.0;
// 列内缩进：额度卡已无底色，这层内边距不再用于「避开卡片边框」，
// 只留一点点，列与列之间的空白就靠 GRID_GAP_X 撑开
const TILE_PAD_X: f32 = 5.0;
const TILE_PAD_Y: f32 = 12.0;
const TILE_PAD_BOTTOM: f32 = 12.0;
const TILE_HEADER_H: f32 = 19.0;
const TILE_HEADER_GAP: f32 = 8.0;
const TILE_BAND_H: f32 = 30.0;
/// 7 日用量折线图的高度（逻辑像素）。
const SPARK_H: f32 = 16.0;
const TILE_EXTRA_H: f32 = 14.0;
const TILE_LINE_H: f32 = 14.5;

// 余额/积分区：单行紧凑条目（无底板、无胶囊），备注另起小字
const BAL_GAP_TOP: f32 = 12.0;
const BAL_LINE_H: f32 = 22.0;

// 标题区右侧的账户资产行（余额/积分并进标题区）
const ASSET_ICON: f32 = 12.0;
const ASSET_GAP_NAME: f32 = 4.0;
const ASSET_GAP_VAL: f32 = 8.0;
const ASSET_SEP: f32 = 14.0;

// 卡片最底部：更新时间（小字，右下角）
const FOOT_GAP: f32 = 6.0;
const FOOT_LINE_H: f32 = 12.0;

const TOK_ITEM_H: f32 = 16.0;

/// 悬停卡片的目标高度（整图高度，含外圈投影边距，逻辑像素）。
///
/// 内容变多（额度卡变多、Token 明细行变多）时，留白会自动收紧，
/// 卡片高度稳定在目标附近；真收不下才会超出。
const TIP_TARGET_H: f32 = 300.0;

/// 卡片版面的留白参数：整体按松紧系数缩放。
#[derive(Clone, Copy)]
struct Geo {
    pad_top: f32,
    pad_bottom: f32,
    div_gap_top: f32,
    div_gap_bot: f32,
    grid_gap_y: f32,
    bal_gap_top: f32,
    tile_pad_y: f32,
    tile_pad_bottom: f32,
    tile_header_gap: f32,
    tok_gap: f32,
    tok_head_gap: f32,
    tok_head_h: f32,
    /// 内容行高：跟松紧一起收，但收到 78% 为止，避免文字挤在一起
    extra_h: f32,
    line_h: f32,
    spark_h: f32,
    bal_line_h: f32,
}

impl Geo {
    /// tight = 1.0 是标准留白，0.0 是收到最紧（压留白 + 收一点行距，字号不动）。
    fn new(tight: f32) -> Self {
        let t = tight.clamp(0.0, 1.0);
        // 留白收到 10%，但每处都有下限（图标要 8px、标题要 15px，否则会相碰）
        let s = 0.10 + 0.90 * t;
        // 内容行高只收到 78%（再紧字就挤了）
        let c = 0.78 + 0.22 * t;
        Geo {
            pad_top: (PAD_TOP * s).max(4.0),
            pad_bottom: (PAD_BOTTOM * s).max(4.0),
            div_gap_top: (HEADER_DIV_GAP_TOP * s).max(3.0),
            div_gap_bot: (HEADER_DIV_GAP_BOT * s).max(3.0),
            grid_gap_y: (GRID_GAP_Y * s).max(4.0),
            bal_gap_top: (BAL_GAP_TOP * s).max(3.0),
            // 卡片内边距不能低于 8px：品牌图标高 14px，靠上就会顶出卡片
            tile_pad_y: (TILE_PAD_Y * s).max(8.0),
            tile_pad_bottom: (TILE_PAD_BOTTOM * s).max(5.0),
            tile_header_gap: (TILE_HEADER_GAP * s).max(2.0),
            tok_gap: (14.0 * s).max(3.0),
            tok_head_gap: (12.0 * s).max(2.0),
            // 「今日 Token 明细」这行标题有 12.5px 字高，块高不能低于 15px
            tok_head_h: (24.0 * s).max(14.0),
            extra_h: TILE_EXTRA_H * c,
            line_h: TILE_LINE_H * c,
            spark_h: SPARK_H * c,
            bal_line_h: (BAL_LINE_H * c).max(15.0),
        }
    }
}

// ── 配色：卡片内部所有实色 alpha = 255；叠加层用 alpha<255 混合在不透明底上 ──
const INK: [u8; 4] = [247, 249, 255, 255];
const INK2: [u8; 4] = [188, 196, 224, 255];
const MUTED: [u8; 4] = [156, 165, 196, 255];
const FAINT: [u8; 4] = [132, 141, 172, 255];
const AMBER: [u8; 4] = [255, 198, 124, 255];
const HOT: [u8; 4] = [255, 110, 104, 255];
const WARN: [u8; 4] = [255, 188, 86, 255];
/// 备注里的失败/错误文案：比普通说明醒目，但不至于刺眼。
const ERR_INK: [u8; 4] = [255, 134, 126, 255];

/// 订阅官方图标 kind → 主题强调色。
fn accent_for_kind(kind: &str) -> [u8; 3] {
    match kind {
        "kimi-coding" => [255, 174, 87],
        "minimax-credits" => [192, 132, 252],
        "opencode" => [94, 200, 255],
        "opendesign-plan" => [95, 227, 176],
        "deepseek-balance" => [124, 155, 255],
        "workbuddy-credits" => [0, 200, 133],
        _ => [176, 186, 214],
    }
}

/// 今日 Token 子项标签（供应商名）→ 圆点强调色。
fn accent_for_label(label: &str) -> [u8; 3] {
    match label {
        "Kimi" => [255, 174, 87],
        "MiniMax" => [192, 132, 252],
        "OpenCode" => [94, 200, 255],
        "OpenDesign" => [95, 227, 176],
        "DeepSeek" => [124, 155, 255],
        _ => [170, 180, 210],
    }
}

fn group_accent(index: usize) -> [u8; 3] {
    match index {
        0 => [255, 174, 87],
        1 => [146, 162, 255],
        2 => [95, 227, 176],
        3 => [94, 200, 255],
        _ => [176, 186, 214],
    }
}

/// 百分比文字颜色：>=85% 珊瑚红、>=70% 琥珀、其余近白。
fn status_ink(pct: Option<f64>) -> [u8; 4] {
    match pct {
        Some(p) if p >= PCT_HOT => HOT,
        Some(p) if p >= PCT_WARN => WARN,
        _ => INK,
    }
}

// ── 字体集合 ──
struct Fonts<'a> {
    ai: LoadedFont<'a>,
    big: LoadedFont<'a>,
    unit: LoadedFont<'a>,
    foot: LoadedFont<'a>,
    title: LoadedFont<'a>,
    metric: LoadedFont<'a>,
    subtitle_s: LoadedFont<'a>,
    win_l: LoadedFont<'a>,
    win_v: LoadedFont<'a>,
    reset: LoadedFont<'a>,
    reset_s: LoadedFont<'a>,
    reset_xs: LoadedFont<'a>,
    extra_l: LoadedFont<'a>,
    extra_v: LoadedFont<'a>,
    note: LoadedFont<'a>,
    note_s: LoadedFont<'a>,
    note_xs: LoadedFont<'a>,
    note_xxs: LoadedFont<'a>,
    tok_head: LoadedFont<'a>,
    tok_t: LoadedFont<'a>,
    tok_v: LoadedFont<'a>,
    item_l: LoadedFont<'a>,
    item_v: LoadedFont<'a>,
    item_p: LoadedFont<'a>,
    bal_l: LoadedFont<'a>,
    bal_v: LoadedFont<'a>,
    asset_l: LoadedFont<'a>,
    asset_v: LoadedFont<'a>,
}

impl<'a> Fonts<'a> {
    fn new(fc: &'a FontCache) -> Self {
        Fonts {
            ai: fc.get_semibold(13.0, SS_TIP),
            big: fc.get_bold(40.0, SS_TIP),
            unit: fc.get_semibold(15.0, SS_TIP),
            foot: fc.get(9.5, SS_TIP),
            title: fc.get_bold(13.5, SS_TIP),
            metric: fc.get_bold(14.5, SS_TIP),
            subtitle_s: fc.get_semibold(11.5, SS_TIP),
            win_l: fc.get(11.5, SS_TIP),
            win_v: fc.get_semibold(11.5, SS_TIP),
            reset: fc.get(10.5, SS_TIP),
            reset_s: fc.get(9.5, SS_TIP),
            reset_xs: fc.get(9.0, SS_TIP),
            extra_l: fc.get(11.5, SS_TIP),
            extra_v: fc.get_semibold(11.5, SS_TIP),
            note: fc.get(10.5, SS_TIP),
            note_s: fc.get(9.5, SS_TIP),
            note_xs: fc.get(9.0, SS_TIP),
            note_xxs: fc.get(8.5, SS_TIP),
            tok_head: fc.get_semibold(12.5, SS_TIP),
            tok_t: fc.get_semibold(12.5, SS_TIP),
            tok_v: fc.get_semibold(12.5, SS_TIP),
            item_l: fc.get(11.5, SS_TIP),
            item_v: fc.get_semibold(11.5, SS_TIP),
            item_p: fc.get(10.5, SS_TIP),
            bal_l: fc.get(11.5, SS_TIP),
            bal_v: fc.get_semibold(13.5, SS_TIP),
            asset_l: fc.get(11.0, SS_TIP),
            asset_v: fc.get_semibold(12.0, SS_TIP),
        }
    }
}

// ── 基础绘制辅助 ──
fn measure(font: &LoadedFont, text: &str) -> f32 {
    font.measure(text) / FS
}

/// 基线绘制：baseline 为逻辑坐标基线 y。
fn draw_baseline(canvas: &mut Canvas, font: &LoadedFont, x: f32, baseline: f32, text: &str, color: [u8; 4]) {
    if text.is_empty() {
        return;
    }
    let y = baseline - font.ascent() / FS;
    draw_text(canvas, font, x * FS, y * FS, text, color);
}

fn draw_right_baseline(canvas: &mut Canvas, font: &LoadedFont, right: f32, baseline: f32, text: &str, color: [u8; 4]) {
    if text.is_empty() {
        return;
    }
    let w = measure(font, text);
    draw_baseline(canvas, font, right - w, baseline, text, color);
}

fn ellipsize(font: &LoadedFont, text: &str, max_w: f32) -> String {
    if measure(font, text) <= max_w {
        return text.to_string();
    }
    let mut s = String::new();
    for ch in text.chars() {
        let mut trial = s.clone();
        trial.push(ch);
        trial.push('…');
        if measure(font, &trial) > max_w {
            break;
        }
        s.push(ch);
    }
    format!("{}…", s)
}

/// 截断并强制加省略号（最后一字符让位给「…」）。
fn truncate_ellipsis(font: &LoadedFont, text: &str, max_w: f32) -> String {
    let mut s = String::new();
    for ch in text.chars() {
        let mut trial = s.clone();
        trial.push(ch);
        trial.push('…');
        if measure(font, &trial) > max_w {
            break;
        }
        s.push(ch);
    }
    format!("{}…", s)
}

/// 把一段文字拆成「最小不可拆单元」：
/// ASCII 单词（连同内部的 . _ - % : / ' = # @）算一个，汉字与中文标点逐字算一个，
/// 空格跟着前面的单元。这样换行不会把 status 之类的单词从中间劈开。
fn wrap_units(seg: &str) -> Vec<String> {
    let mut units: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_word = false;
    for ch in seg.chars() {
        if ch.is_whitespace() {
            // 空格结束当前单词单元（跟在其后，换行时可以整块搬走）
            if !cur.is_empty() {
                cur.push(ch);
                units.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let is_word = ch.is_ascii_alphanumeric()
            || matches!(ch, '.' | '_' | '-' | '%' | ':' | '/' | '\'' | '=' | '#' | '@');
        if is_word {
            if !cur.is_empty() && !cur_word {
                units.push(std::mem::take(&mut cur));
            }
            cur_word = true;
            cur.push(ch);
        } else {
            // 汉字与中文标点：各自成单元
            if !cur.is_empty() {
                units.push(std::mem::take(&mut cur));
            }
            cur_word = false;
            units.push(ch.to_string());
        }
    }
    if !cur.is_empty() {
        units.push(cur);
    }
    units
}

/// 硬拆一段超宽文本（单个单元本身就超宽时用，例如超长 URL）。
fn push_hard_wrapped(out: &mut Vec<String>, font: &LoadedFont, s: &str, max_w: f32) -> String {
    let mut cur = String::new();
    for ch in s.chars() {
        let mut cand = cur.clone();
        cand.push(ch);
        if measure(font, &cand) > max_w && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    cur
}

fn wrap_text(font: &LoadedFont, text: &str, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if text.is_empty() || max_lines == 0 {
        return out;
    }
    if measure(font, text) <= max_w {
        out.push(text.to_string());
        return out;
    }
    let segs: Vec<&str> = text.split(" · ").collect();
    let parts: Vec<&str> = if segs.len() > 1 { segs } else { vec![text] };
    for seg in parts {
        if measure(font, seg) <= max_w {
            out.push(seg.to_string());
            continue;
        }
        let mut cur = String::new();
        for unit in wrap_units(seg) {
            let mut cand = cur.clone();
            cand.push_str(&unit);
            if measure(font, &cand) <= max_w || cur.trim().is_empty() {
                cur = cand;
                continue;
            }
            // 开括号不能留在行尾：把它带到下一行
            let mut line = cur.trim_end().to_string();
            let mut carry = String::new();
            if let Some(last) = line.chars().last() {
                if "（《【[".contains(last) {
                    carry = last.to_string();
                    line.pop();
                }
            }
            out.push(line);
            cur = format!("{}{}", carry, unit.trim_start());
            if measure(font, &cur) > max_w {
                // 这个单元本身就超宽：按字符硬拆，避免溢出边框
                let mut tmp: Vec<String> = Vec::new();
                let rest = push_hard_wrapped(&mut tmp, font, &cur, max_w);
                if let Some(last) = tmp.pop() {
                    out.extend(tmp);
                    cur = last;
                }
                let _ = rest;
            }
        }
        if !cur.trim().is_empty() {
            out.push(cur.trim_end().to_string());
        }
    }
    if out.len() > max_lines {
        out.truncate(max_lines);
        if let Some(last) = out.last_mut() {
            *last = truncate_ellipsis(font, last, max_w);
        }
    }
    out
}

fn split_headline(s: &str) -> (String, String) {
    for suffix in ["亿", "万"] {
        if let Some(pos) = s.find(suffix) {
            return (s[..pos].to_string(), format!("{} tokens", suffix));
        }
    }
    (s.to_string(), "tokens".to_string())
}

fn reset_display(note: &str, tight: bool) -> String {
    if note.is_empty() {
        return String::new();
    }
    if note == "已重置" || note.contains("限流") || note.contains("失败") {
        return note.to_string();
    }
    if tight {
        // 窄列（三档并排）里「后重置」放不下，只留倒计时本身
        note.to_string()
    } else {
        format!("{} 后重置", note)
    }
}

fn parse_pct(s: &str) -> f32 {
    s.trim().trim_end_matches('%').parse::<f32>().unwrap_or(0.0) / 100.0
}

fn inside_round(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x || px > x + w || py < y || py > y + h {
        return false;
    }
    let qx = px.clamp(x + r, x + w - r);
    let qy = py.clamp(y + r, y + h - r);
    let dx = px - qx;
    let dy = py - qy;
    dx * dx + dy * dy <= r * r
}

fn add_glow(r: &mut f32, g: &mut f32, b: &mut f32, u: f32, v: f32, w: f32, h: f32, gu: f32, gv: f32, radius: f32, col: [f32; 3], strength: f32) {
    let dx = (u - gu) * w;
    let dy = (v - gv) * h;
    let d = (dx * dx + dy * dy).sqrt() / (radius * w);
    if d < 2.4 {
        let k = strength * (-d * d).exp();
        *r += col[0] * k;
        *g += col[1] * k;
        *b += col[2] * k;
    }
}

fn gradient_color(u: f32, v: f32, w: f32, h: f32, ix: i32, iy: i32) -> [u8; 3] {
    let t = (u * 0.58 + v * 0.42).clamp(0.0, 1.0);
    let a = [15.0f32, 22.0, 52.0];
    let b = [36.0, 18.0, 58.0];
    let mut r = a[0] + (b[0] - a[0]) * t;
    let mut g = a[1] + (b[1] - a[1]) * t;
    let mut bl = a[2] + (b[2] - a[2]) * t;
    add_glow(&mut r, &mut g, &mut bl, u, v, w, h, 0.62, 0.32, 0.30, [255.0, 142.0, 80.0], 0.40);
    add_glow(&mut r, &mut g, &mut bl, u, v, w, h, 0.94, 0.18, 0.28, [226.0, 76.0, 160.0], 0.16);
    add_glow(&mut r, &mut g, &mut bl, u, v, w, h, 0.08, 0.86, 0.34, [112.0, 88.0, 255.0], 0.26);
    add_glow(&mut r, &mut g, &mut bl, u, v, w, h, 0.03, 0.34, 0.28, [36.0, 150.0, 190.0], 0.12);
    // 轻微有序噪声，防止大面积渐变出现色带
    let n = (((ix.wrapping_mul(73856093)) ^ (iy.wrapping_mul(19349663))) & 3) as f32;
    let d = (n - 1.5) * 1.1;
    let out = [
        (r + d).round().clamp(0.0, 255.0) as u8,
        (g + d).round().clamp(0.0, 255.0) as u8,
        (bl + d).round().clamp(0.0, 255.0) as u8,
    ];
    out
}

/// 画卡片不透明渐变底（圆角裁剪）。
fn paint_card_bg(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let cw_log = canvas.w as f32 / FS;
    let ch_log = canvas.h as f32 / FS;
    let gx0 = x.floor().max(0.0) as i32;
    let gy0 = y.floor().max(0.0) as i32;
    let gx1 = (x + w).ceil().min(cw_log) as i32;
    let gy1 = (y + h).ceil().min(ch_log) as i32;
    let gw = (gx1 - gx0).max(1) as usize;
    let gh = (gy1 - gy0).max(1) as usize;
    let mut grad = vec![[0u8; 3]; gw * gh];
    for j in 0..gh {
        let ly = (gy0 + j as i32) as f32 + 0.5;
        let v = (ly - y) / h;
        for i in 0..gw {
            let lx = (gx0 + i as i32) as f32 + 0.5;
            let u = (lx - x) / w;
            grad[j * gw + i] = gradient_color(u, v, w, h, gx0 + i as i32, gy0 + j as i32);
        }
    }
    let px0 = (x * FS).floor().max(0.0) as i32;
    let py0 = (y * FS).floor().max(0.0) as i32;
    let px1 = ((x + w) * FS).ceil().min(canvas.w as f32) as i32;
    let py1 = ((y + h) * FS).ceil().min(canvas.h as f32) as i32;
    for py in py0..py1 {
        let ly = (py as f32 + 0.5) / FS;
        let j = ((ly.floor() as i32) - gy0).clamp(0, gh as i32 - 1) as usize;
        for px in px0..px1 {
            let lx = (px as f32 + 0.5) / FS;
            if inside_round(lx, ly, x, y, w, h, r) {
                let i = ((lx.floor() as i32) - gx0).clamp(0, gw as i32 - 1) as usize;
                let c = grad[j * gw + i];
                canvas.put(px, py, [c[0], c[1], c[2], 255]);
            }
        }
    }
}

/// 柔和外投影：解析圆角矩形有向距离 + 高斯衰减 + 外圈线性收尾，单遍无带状阶梯。
fn draw_soft_shadow(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let cx = x + w * 0.5;
    // 阴影中心必须与卡片同心：若向下偏移，底边正下方阴影反而比更远处浅，
    // 从卡片到桌面会出现"先浅后深"的细透明带观感。
    let cy = y + h * 0.5;
    let hw = w * 0.5;
    let hh = h * 0.5;
    let spread = 16.0f32;
    let sigma = 5.0f32;
    let alpha0 = 0.36f32;
    let cw_log = canvas.w as f32 / FS;
    let ch_log = canvas.h as f32 / FS;
    let lx0 = (x - spread).max(0.0);
    let ly0 = (y - spread).max(0.0);
    let lx1 = (x + w + spread).min(cw_log);
    let ly1 = (y + h + spread + 6.0).min(ch_log);
    let px0 = (lx0 * FS).floor() as i32;
    let py0 = (ly0 * FS).floor() as i32;
    let px1 = (lx1 * FS).ceil() as i32;
    let py1 = (ly1 * FS).ceil() as i32;
    for py in py0..py1 {
        for px in px0..px1 {
            let lx = (px as f32 + 0.5) / FS;
            let ly = (py as f32 + 0.5) / FS;
            let qx = (lx - cx).abs() - (hw - r);
            let qy = (ly - cy).abs() - (hh - r);
            let sd = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
            // 卡片边界附近（含内部）都计算阴影，内部会被卡片不透明底覆盖，
            // 只留下边界与周围一圈自然阴影，避免出现断开的透明缝。
            if sd >= spread || sd <= -spread {
                continue;
            }
            let t = sd / sigma;
            let edge = if sd > 0.0 { 1.0 - sd / spread } else { 1.0 };
            let a = alpha0 * (-t * t).exp() * edge;
            let ai = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            if ai > 0 {
                canvas.blend(px, py, [8, 10, 22, ai]);
            }
        }
    }
}

// ── 额度卡网格的自适应 ──

/// 额度卡的列数：1 张→1 列；2 张→2 列；3 张→3 列（卡片随之加宽）；
/// 4 张及以上→2 列（2×2 起步）。
fn grid_cols(n: usize) -> usize {
    match n {
        0 | 1 => 1,
        2 => 2,
        3 => 3,
        _ => 2,
    }
}

/// 卡片宽度随列数自适应：每列至少 168px 才放得下「标签 + 数值 + 倒计时」。
fn card_width(cols: usize) -> f32 {
    const MIN_TILE: f32 = 176.0;
    let need = cols as f32 * MIN_TILE + (cols as f32 - 1.0) * GRID_GAP_X + PAD_X * 2.0;
    need.max(CARD_W)
}

// ── 订阅卡片 ──
/// 卡片小字的三档字号（从大到小）。
fn note_font<'a>(fonts: &'a Fonts<'a>, idx: usize) -> &'a LoadedFont<'a> {
    match idx {
        0 => &fonts.note_s,
        1 => &fonts.note_xs,
        _ => &fonts.note_xxs,
    }
}

/// 卡片内小字：优先整行排下，字号逐级下调（9.5 → 9.0 → 8.5），
/// 实在放不下才折行（最多两行）。返回 (文本, 字号档位)。
fn tile_lines(blk: &TipBlock, fonts: &Fonts, content_w: f32) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for ln in &blk.lines {
        let mut fit: Option<usize> = None;
        for (i, f) in [&fonts.note_s, &fonts.note_xs, &fonts.note_xxs].iter().enumerate() {
            if measure(f, ln) <= content_w {
                fit = Some(i);
                break;
            }
        }
        match fit {
            Some(i) => out.push((ln.clone(), i)),
            None => {
                for one in wrap_text(&fonts.note_xxs, ln, content_w, 2) {
                    out.push((one, 2));
                }
            }
        }
    }
    out
}

fn tile_height(blk: &TipBlock, fonts: &Fonts, content_w: f32, geo: &Geo) -> f32 {
    let fills = blk.rows.iter().filter(|r| r.fill.is_some()).count();
    let extras = blk.rows.len().saturating_sub(fills);
    let lines = tile_lines(blk, fonts, content_w);
    let mut h = geo.tile_pad_y + TILE_HEADER_H + geo.tile_header_gap;
    if fills > 0 {
        h += TILE_BAND_H;
    }
    if extras > 0 {
        if fills > 0 {
            h += 2.0;
        }
        h += extras as f32 * geo.extra_h;
    }
    if !lines.is_empty() {
        if fills > 0 || extras > 0 {
            h += 2.0;
        }
        h += lines.len() as f32 * geo.line_h;
    }
    if blk.series.iter().any(|v| v.is_finite()) {
        h += 6.0 + geo.spark_h;
    }
    h += geo.tile_pad_bottom;
    h
}

/// 画 7 日用量折线图：只有一条折线 + 末端一个小点（表示「今天」）。
///
/// 序列按天排列（最早在前），缺的那天是 NaN：断点不连线，
/// 横坐标按天序号均分，纵坐标按有数值的区间自适应。
fn draw_sparkline(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, series: &[f64], ink: [u8; 4]) {
    if series.len() < 2 || w <= 1.0 {
        return;
    }
    let mut min = f64::MAX;
    let mut max = f64::MIN;
    for v in series.iter().filter(|v| v.is_finite()) {
        min = min.min(*v);
        max = max.max(*v);
    }
    if min > max {
        return;
    }
    if (max - min).abs() < 0.5 {
        // 数值几乎持平：上下各留一点，折线画在中间，不贴边
        min -= 1.0;
        max += 1.0;
    }
    let pad = 2.0;
    let top = y + pad;
    let hh = (h - pad * 2.0).max(2.0);
    let step = w / (series.len() - 1) as f32;
    let mut prev: Option<(f32, f32)> = None;
    let mut last: Option<(f32, f32)> = None;
    for (i, v) in series.iter().enumerate() {
        if !v.is_finite() {
            prev = None;
            continue;
        }
        let t = ((*v - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let px = x + i as f32 * step;
        let py = top + hh - t * hh;
        if let Some((qx, qy)) = prev {
            draw_line(canvas, qx * FS, qy * FS, px * FS, py * FS, 1.3 * FS, ink);
        }
        prev = Some((px, py));
        last = Some((px, py));
    }
    if let Some((px, py)) = last {
        fill_circle(canvas, px * FS, py * FS, 1.5 * FS, ink);
    }
}

/// 标题右侧的大数字是否要显示。
///
/// 额度卡的大数字是「最高已用百分比」，而卡片下半部分的窗口条
/// （5h / 周 / 月：标签 + 数值 + 进度条）已经把这个数字写了一遍，
/// 再挂一个百分比就是重复信息，标题右侧留白即可。
/// 只有积分 / 余额这类额外信息（subtitle）才保留在标题右侧。
fn show_headline(blk: &TipBlock) -> bool {
    !blk.rows.iter().any(|r| r.fill.is_some()) && !blk.headline.is_empty()
}

fn draw_tile(canvas: &mut Canvas, x: f32, y: f32, w: f32, blk: &TipBlock, fonts: &Fonts, geo: &Geo, spark_bottom: f32) {
    // 内层额度卡不画底也不描边：纯靠排版（列间距 + 标题/彩条）分区
    let x0 = x + TILE_PAD_X;
    let xr = x + w - TILE_PAD_X;
    let cw = xr - x0;
    let acc = accent_for_kind(&blk.icon);
    let acc_ink = [acc[0], acc[1], acc[2], 255];

    let mut cy = y + geo.tile_pad_y;
    // 头部：图标 + 名称 + 标签 + 右侧关键数字/次级文本
    let hb = cy + 11.0 + 4.8;
    let text_cy = hb - 4.8;
    let mut tx = x0;
    if !blk.icon.is_empty() {
        draw_brand_icon(canvas, &blk.icon, x0 + 7.0, text_cy - 0.2, 14.0, 14.0, acc_ink, SS_TIP);
        tx = x0 + 20.5;
    }
    // 右侧关键数字先占位，标题区还剩多少宽度才知道
    let right_w = if !blk.subtitle.is_empty() {
        measure(&fonts.subtitle_s, &blk.subtitle)
    } else if show_headline(blk) {
        measure(&fonts.metric, &blk.headline)
    } else {
        0.0
    };
    // 窄卡片（3 列布局）里名称可能放不下：先降一级字号，还放不下才截断，
    // 保证标题永远不与右侧数字重叠
    let limit = (xr - right_w - 8.0 - tx).max(24.0);
    let mut title = blk.title.clone();
    let mut title_font = &fonts.title;
    let tw = measure(&fonts.title, &title);
    if tw > limit {
        // 窄卡（三列布局）里标题先降一级字号，还放不下才截断
        let small = measure(&fonts.subtitle_s, &title);
        if small <= limit {
            title_font = &fonts.subtitle_s;
        } else {
            title = ellipsize(&fonts.title, &title, limit);
        }
    }
    draw_baseline(canvas, title_font, tx, hb, &title, INK);
    if !blk.subtitle.is_empty() {
        draw_right_baseline(canvas, &fonts.subtitle_s, xr, hb, &blk.subtitle, AMBER);
    } else if show_headline(blk) {
        let ink = status_ink(blk.headline_used);
        draw_right_baseline(canvas, &fonts.metric, xr, hb, &blk.headline, ink);
    }
    cy += TILE_HEADER_H + geo.tile_header_gap;

    // 窗口带：并排小列（标签+值 / 彩条 / 倒计时）
    let fills: Vec<&TipRow> = blk.rows.iter().filter(|r| r.fill.is_some()).collect();
    let has_fills = !fills.is_empty();
    if has_fills {
        let cols = fills.len();
        let tight = cols >= 3;
        let gap = if tight { 4.0 } else { 10.0 };
        let col_w = (cw - gap * (cols as f32 - 1.0)) / cols as f32;
        // 同一张卡里所有倒计时统一字号：10.5 → 9.5 → 9.0 逐级兜底，
        // 只有极端超长（如 23h59m 后重置）才会进入截断分支
        let resets: Vec<String> = fills.iter().map(|r| reset_display(&r.note, tight)).collect();
        let use_small = resets.iter().any(|s| measure(&fonts.reset, s) > col_w);
        let use_xs = resets.iter().any(|s| measure(&fonts.reset_s, s) > col_w);
        let f_reset = if use_xs {
            &fonts.reset_xs
        } else if use_small {
            &fonts.reset_s
        } else {
            &fonts.reset
        };
        for (i, row) in fills.iter().enumerate() {
            let cx0 = x0 + i as f32 * (col_w + gap);
            let cxr = cx0 + col_w;
            let lbl_base = cy + 9.5;
            draw_baseline(canvas, &fonts.win_l, cx0, lbl_base, &row.label, INK2);
            draw_right_baseline(canvas, &fonts.win_v, cxr, lbl_base, &row.value, status_ink(row.used));
            let bar_y = cy + 13.5;
            let bar_h = 4.5;
            fill_rounded_rect(canvas, cx0 * FS, bar_y * FS, col_w * FS, bar_h * FS, (bar_h * 0.5) * FS, [255, 255, 255, 30]);
            let frac = (row.fill.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0) as f32;
            if frac > 0.0 {
                let fw = bar_h.max(col_w * frac);
                fill_rounded_rect(canvas, cx0 * FS, bar_y * FS, fw * FS, bar_h * FS, (bar_h * 0.5) * FS, acc_ink);
            }
            let reset = &resets[i];
            if !reset.is_empty() {
                let rb = bar_y + bar_h + 10.0;
                let ink = if reset.contains("限流") { HOT } else { MUTED };
                if measure(f_reset, reset) <= col_w {
                    draw_baseline(canvas, f_reset, cx0, rb, reset, ink);
                } else {
                    let s = ellipsize(f_reset, reset, col_w);
                    draw_baseline(canvas, f_reset, cx0, rb, &s, ink);
                }
            }
        }
        cy += TILE_BAND_H;
    }

    // 非进度条行（如余额）：数值与标题右侧的积分同字号同色
    let mut first_extra = true;
    for row in blk.rows.iter().filter(|r| r.fill.is_none()) {
        if first_extra && has_fills {
            cy += 2.0;
        }
        first_extra = false;
        let base = cy + 10.0;
        draw_baseline(canvas, &fonts.extra_l, x0, base, &row.label, MUTED);
        draw_right_baseline(canvas, &fonts.extra_v, xr, base, &row.value, AMBER);
        cy += geo.extra_h;
    }

    // 小字备注（自适应字号，整行排不下才折行）
    let lines = tile_lines(blk, fonts, cw);
    if !lines.is_empty() {
        if has_fills || blk.rows.len() != fills.len() {
            cy += 2.0;
        }
        for (ln, fi) in lines {
            let ink = if ln.contains("失败") || ln.contains("错误") { ERR_INK } else { MUTED };
            draw_baseline(canvas, note_font(fonts, fi), x0, cy + 8.0, &ln, ink);
            cy += geo.line_h;
        }
    }

    // 7 日用量折线图（简约：一条折线 + 末端一个小点表示「今天」）
    // 按行底对齐：内容少的列（如 Kimi）不会把折线顶上来
    if blk.series.iter().any(|v| v.is_finite()) {
        draw_sparkline(canvas, x0, spark_bottom - geo.spark_h, cw, geo.spark_h, &blk.series, acc_ink);
    }
}

// ── 余额/积分紧凑条目 ──
//
// 纯余额订阅（DeepSeek、MiniMax 积分）没必要占一整行大胶囊：
// 一行小字「图标 + 名称 + 标签 …… 数值」摆完，备注另起小字（错误用红色）。

/// 一行最多摆 3 个条目。
const BAL_PER_ROW: usize = 3;

/// 条目的备注行：(文本, 颜色)。带上订阅名，条目多时也分得清是谁的。
fn balance_notes(blk: &TipBlock, fonts: &Fonts, w: f32) -> Vec<(String, [u8; 4])> {
    let mut out = Vec::new();
    for src in &blk.lines {
        for ln in wrap_text(&fonts.note, src, w, 2) {
            let ink = if ln.contains("失败") || ln.contains("错误") { ERR_INK } else { MUTED };
            out.push((format!("{}：{}", blk.title, ln), ink));
        }
    }
    out
}

/// 余额/积分区总高度。
fn balance_strip_height(balances: &[&TipBlock], fonts: &Fonts, inner_w: f32, geo: &Geo) -> f32 {
    let per_row = balances.len().min(BAL_PER_ROW).max(1);
    let rows = (balances.len() + per_row - 1) / per_row;
    let mut h = rows as f32 * geo.bal_line_h;
    for blk in balances {
        h += balance_notes(blk, fonts, inner_w - 24.0).len() as f32 * geo.line_h;
    }
    h
}

/// 画余额/积分紧凑条目，返回占用高度。
fn draw_balance_strip(canvas: &mut Canvas, x0: f32, y: f32, inner_w: f32, balances: &[&TipBlock], fonts: &Fonts, geo: &Geo) -> f32 {
    let per_row = balances.len().min(BAL_PER_ROW).max(1);
    let rows = (balances.len() + per_row - 1) / per_row;
    let col_w = inner_w / per_row as f32;
    for (i, blk) in balances.iter().enumerate() {
        let row = i / per_row;
        let c = i % per_row;
        let cx0 = x0 + c as f32 * col_w;
        let base = y + (geo.bal_line_h - 8.0) + row as f32 * geo.bal_line_h;
        let acc = accent_for_kind(&blk.icon);
        let acc_ink = [acc[0], acc[1], acc[2], 255];
        let mut tx = cx0;
        if !blk.icon.is_empty() {
            draw_brand_icon(canvas, &blk.icon, cx0 + 6.0, base - 4.2, 12.0, 12.0, acc_ink, SS_TIP);
            tx = cx0 + 17.5;
        }
        draw_baseline(canvas, &fonts.bal_l, tx, base, &blk.title, INK2);
        let tw = measure(&fonts.bal_l, &blk.title);
        let vx = tx + tw;
        // 数值紧跟在名称后面（而不是右对齐到半列末尾），
        // 这样每个条目自成一组，短条目不会显得空
        let mut val = blk.subtitle.clone();
        for row in blk.rows.iter().filter(|r| r.fill.is_none()) {
            if !val.is_empty() {
                val.push_str(" · ");
            }
            val.push_str(&row.label);
            val.push(' ');
            val.push_str(&row.value);
        }
        if !val.is_empty() {
            draw_baseline(canvas, &fonts.bal_v, vx + 10.0, base, &val, INK);
        }
    }
    // 备注：到期提示、窗口取数失败等，小字另起
    let mut cy = y + rows as f32 * geo.bal_line_h;
    for blk in balances {
        for (txt, ink) in balance_notes(blk, fonts, inner_w - 24.0) {
            draw_baseline(canvas, &fonts.note, x0 + 2.0, cy + 10.5, &txt, ink);
            cy += geo.line_h;
        }
    }
    cy - y
}

// ── 标题区账户资产行（余额/积分） ──
//
// 余额与积分从卡片底部的横条挪到标题右侧：图标 + 账户名 + 数值，
// 多条目之间用「·」分隔，整体右对齐。
// 标题区放不下时自动回退到底部紧凑条（draw_balance_strip）。

/// 资产行的一条：品牌图标、账户名、数值。
struct AssetEntry<'a> {
    icon: &'a str,
    title: &'a str,
    value: String,
}

/// 从余额/积分块里取出资产条目（数值 = 副标题 + 额外的非进度行）。
fn build_asset_entries<'a>(balances: &[&'a TipBlock]) -> Vec<AssetEntry<'a>> {
    let mut out = Vec::new();
    for blk in balances {
        let mut value = blk.subtitle.clone();
        for row in blk.rows.iter().filter(|r| r.fill.is_none()) {
            if !value.is_empty() {
                value.push_str(" · ");
            }
            value.push_str(&row.label);
            value.push(' ');
            value.push_str(&row.value);
        }
        if blk.title.is_empty() && value.is_empty() {
            continue;
        }
        out.push(AssetEntry {
            icon: blk.icon.as_str(),
            title: blk.title.as_str(),
            value,
        });
    }
    out
}

/// 资产行总宽度（逻辑像素）。
fn asset_line_width(entries: &[AssetEntry], fonts: &Fonts) -> f32 {
    let mut w = 0.0f32;
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            w += ASSET_SEP;
        }
        if !e.icon.is_empty() {
            w += ASSET_ICON + ASSET_GAP_NAME;
        }
        w += measure(&fonts.asset_l, e.title);
        if !e.value.is_empty() {
            w += ASSET_GAP_VAL + measure(&fonts.asset_v, &e.value);
        }
    }
    w
}

/// 画标题区右侧的资产行（右对齐到 right）。
fn draw_asset_line(canvas: &mut Canvas, right: f32, baseline: f32, entries: &[AssetEntry], fonts: &Fonts) {
    let mut x = right - asset_line_width(entries, fonts);
    for (i, e) in entries.iter().enumerate() {
        if i > 0 {
            let dot_w = measure(&fonts.asset_l, "·");
            draw_baseline(canvas, &fonts.asset_l, x + (ASSET_SEP - dot_w) * 0.5, baseline, "·", FAINT);
            x += ASSET_SEP;
        }
        let acc = accent_for_kind(e.icon);
        let acc_ink = [acc[0], acc[1], acc[2], 255];
        if !e.icon.is_empty() {
            draw_brand_icon(canvas, e.icon, x + ASSET_ICON * 0.5, baseline - 4.2, ASSET_ICON, ASSET_ICON, acc_ink, SS_TIP);
            x += ASSET_ICON + ASSET_GAP_NAME;
        }
        draw_baseline(canvas, &fonts.asset_l, x, baseline, e.title, INK2);
        x += measure(&fonts.asset_l, e.title);
        if !e.value.is_empty() {
            x += ASSET_GAP_VAL;
            draw_baseline(canvas, &fonts.asset_v, x, baseline, &e.value, INK);
            x += measure(&fonts.asset_v, &e.value);
        }
    }
}

/// 余额/积分的备注高度（标题区模式下，备注另起小字）。
fn balance_notes_height(balances: &[&TipBlock], fonts: &Fonts, inner_w: f32, geo: &Geo) -> f32 {
    let mut h = 0.0f32;
    for blk in balances {
        h += balance_notes(blk, fonts, inner_w - 24.0).len() as f32 * geo.line_h;
    }
    h
}

/// 画余额/积分的备注，返回占用高度。
fn draw_balance_notes(canvas: &mut Canvas, x0: f32, y: f32, inner_w: f32, balances: &[&TipBlock], fonts: &Fonts, geo: &Geo) -> f32 {
    let mut cy = y;
    for blk in balances {
        for (txt, ink) in balance_notes(blk, fonts, inner_w - 24.0) {
            draw_baseline(canvas, &fonts.note, x0 + 2.0, cy + 10.5, &txt, ink);
            cy += geo.line_h;
        }
    }
    cy - y
}

// ── 今日 Token 明细 ──
struct TGroup<'a> {
    head: &'a TipRow,
    items: Vec<&'a TipRow>,
}

fn build_groups(blk: &TipBlock) -> Vec<TGroup<'_>> {
    let mut out: Vec<TGroup> = Vec::new();
    for r in &blk.rows {
        if r.is_group {
            out.push(TGroup { head: r, items: Vec::new() });
        } else if let Some(last) = out.last_mut() {
            last.items.push(r);
        }
    }
    out
}

fn group_height(g: &TGroup) -> f32 {
    GROUP_HEAD_H + g.items.len() as f32 * TOK_ITEM_H
}

/// 组头（名称 + 占比条 + 子项起始）的块高。
const GROUP_HEAD_H: f32 = 28.0;

/// 计算 Token 区块总高度（含顶部 14px 间距与分割线）。
fn token_section_height(groups: &[TGroup], inner_w: f32, geo: &Geo) -> f32 {
    if groups.is_empty() {
        return 0.0;
    }
    let lead = geo.tok_gap + 1.0 + geo.tok_head_gap + geo.tok_head_h;
    if groups.len() <= 2 {
        let _ = inner_w;
        let h = groups.iter().map(group_height).fold(0.0f32, f32::max);
        lead + h
    } else {
        let mut total = 0.0f32;
        for (i, g) in groups.iter().enumerate() {
            total += group_height(g);
            if i + 1 < groups.len() {
                total += 10.0;
            }
        }
        lead + total
    }
}

fn max_pct_width(groups: &[TGroup], fonts: &Fonts) -> f32 {
    let mut pw = 22.0f32;
    for g in groups {
        pw = pw.max(measure(&fonts.item_p, &g.head.note));
        for it in &g.items {
            pw = pw.max(measure(&fonts.item_p, &it.note));
        }
    }
    pw
}

fn draw_group(canvas: &mut Canvas, cx0: f32, cxr: f32, y: f32, g: &TGroup, accent: [u8; 3], pct_col: f32, fonts: &Fonts) -> f32 {
    let val_right = cxr - pct_col - 6.0;
    let gacc = [accent[0], accent[1], accent[2], 255];
    let hb = y + 10.5;
    fill_rounded_rect(canvas, cx0 * FS, (hb - 7.2) * FS, 6.0 * FS, 6.0 * FS, 1.8 * FS, gacc);
    draw_baseline(canvas, &fonts.tok_t, cx0 + 13.0, hb, &g.head.label, INK);
    draw_right_baseline(canvas, &fonts.tok_v, val_right, hb, &g.head.value, INK);
    draw_right_baseline(canvas, &fonts.item_p, cxr, hb, &g.head.note, MUTED);

    let bar_y = y + 18.0;
    let bar_h = 4.0;
    fill_rounded_rect(canvas, cx0 * FS, bar_y * FS, (cxr - cx0) * FS, bar_h * FS, (bar_h * 0.5) * FS, [255, 255, 255, 26]);
    let frac = parse_pct(&g.head.note).clamp(0.0, 1.0);
    if frac > 0.0 {
        let fw = bar_h.max((cxr - cx0) * frac);
        fill_rounded_rect(canvas, cx0 * FS, bar_y * FS, fw * FS, bar_h * FS, (bar_h * 0.5) * FS, gacc);
    }

    let mut iy = y + GROUP_HEAD_H;
    for it in &g.items {
        let base = iy + 13.6;
        let icc = accent_for_label(&it.label);
        let dot_ink = [icc[0], icc[1], icc[2], 255];
        fill_rounded_rect(canvas, (cx0 + 1.2) * FS, (base - 6.6) * FS, 5.2 * FS, 5.2 * FS, 1.5 * FS, dot_ink);
        draw_baseline(canvas, &fonts.item_l, cx0 + 13.0, base, &it.label, INK2);
        draw_right_baseline(canvas, &fonts.item_v, val_right, base, &it.value, INK);
        draw_right_baseline(canvas, &fonts.item_p, cxr, base, &it.note, MUTED);
        iy += TOK_ITEM_H;
    }
    GROUP_HEAD_H + g.items.len() as f32 * TOK_ITEM_H
}

fn draw_token_section(canvas: &mut Canvas, x0: f32, xr: f32, y: f32, inner_w: f32, groups: &[TGroup], fonts: &Fonts, geo: &Geo) {
    let mut cy = y + geo.tok_gap;
    fill_rect(canvas, x0 * FS, cy * FS, inner_w * FS, 1.0 * FS, [255, 255, 255, 26]);
    cy += 1.0 + geo.tok_head_gap;
    draw_baseline(canvas, &fonts.tok_head, x0, cy + 12.0, "今日 Token 明细", INK2);
    draw_right_baseline(canvas, &fonts.note, xr, cy + 12.0, "按调用端占比", FAINT);
    cy += geo.tok_head_h;
    let pct_col = max_pct_width(groups, fonts);
    if groups.len() == 1 {
        draw_group(canvas, x0, xr, cy, &groups[0], group_accent(0), pct_col, fonts);
    } else if groups.len() == 2 {
        let gap = 16.0f32;
        let col_w = (inner_w - gap) * 0.5;
        for (i, g) in groups.iter().enumerate() {
            let cx0 = x0 + i as f32 * (col_w + gap);
            draw_group(canvas, cx0, cx0 + col_w, cy, g, group_accent(i), pct_col, fonts);
        }
    } else {
        for (i, g) in groups.iter().enumerate() {
            let h = draw_group(canvas, x0, xr, cy, g, group_accent(i), pct_col, fonts);
            cy += h + if i + 1 < groups.len() { 10.0 } else { 0.0 };
        }
    }
}

/// 画悬停明细卡片，返回含外圈投影透明边距的降采样画布。
pub fn render_tip(model: &TipModel, fonts: &FontCache) -> Canvas {
    let fonts = Fonts::new(fonts);
    // 分区：额度卡（网格）/ 余额积分（紧凑条目）/ 今日 Token
    let token_block = model.blocks.iter().find(|b| b.kind == "token");
    let balances: Vec<&TipBlock> = model.blocks.iter().filter(|b| b.kind == "balance").collect();
    let grid_blocks: Vec<&TipBlock> = model.blocks.iter().filter(|b| b.kind != "token" && b.kind != "balance").collect();

    // 卡片宽度随额度卡的列数自适应：列越多卡片越宽
    // （3 张排一行时必须更宽，否则每列的窗口条放不下）
    let cols = grid_cols(grid_blocks.len());
    let card_w = card_width(cols);
    let inner_w = card_w - PAD_X * 2.0;
    let x0 = M_LEFT + PAD_X;
    let xr = M_LEFT + card_w - PAD_X;
    let tile_w = (inner_w - GRID_GAP_X * (cols as f32 - 1.0)) / cols as f32;
    let tile_cw = tile_w - TILE_PAD_X * 2.0;

    // 头部文字
    let (big_num, big_unit) = match token_block {
        Some(tb) if !tb.headline.is_empty() => split_headline(&tb.headline),
        _ => ("—".to_string(), String::new()),
    };
    // 今日用量大数字占掉的左边宽度：账户资产行要在它右边右对齐
    let big_num_w = measure(&fonts.big, &big_num);
    let big_unit_w = if big_unit.is_empty() { 0.0 } else { 7.0 + measure(&fonts.unit, &big_unit) };

    // 账户资产（余额/积分）并进标题区、与「万 tokens」同一行：
    // 这一行放不下时回退到底部紧凑条
    let asset_entries = build_asset_entries(&balances);
    let assets_fit = !asset_entries.is_empty()
        && big_num_w + big_unit_w + 24.0 + asset_line_width(&asset_entries, &fonts) <= inner_w;
    // 头部不再重复「今日 Token · 各调用端小计」：
    // 卡片底部的「今日 Token 明细」已经把同样的数字列了一遍。

    // 网格分行：列数随额度卡数量自适应；最后一行只剩一张时让它独占整行
    let n_grid = grid_blocks.len();
    let mut row_items: Vec<Vec<(usize, bool)>> = Vec::new();
    let mut left = 0usize;
    while left < n_grid {
        let count = cols.min(n_grid - left);
        let span = count == 1 && cols > 1;
        row_items.push((left..left + count).map(|i| (i, span)).collect());
        left += count;
    }
    let grid_rows = row_items.len();
    let groups = match token_block {
        Some(tb) => build_groups(tb),
        None => Vec::new(),
    };
    // 高度自适应：先按标准留白量一遍，超出目标高度就把留白整体收紧
    // （只压留白，字号与行距不动），让卡片高度稳定在目标附近。
    let calc = |geo: &Geo| -> (f32, f32, f32) {
        // 每行高度取该行卡片高度的最大值；独占整行的按整行宽度算高度
        let mut grid_h = 0.0f32;
        for (r, items) in row_items.iter().enumerate() {
            let mut h = 0.0f32;
            for (i, span) in items {
                let cw = if *span { inner_w - TILE_PAD_X * 2.0 } else { tile_cw };
                h = h.max(tile_height(grid_blocks[*i], &fonts, cw, geo));
            }
            grid_h += h.max(70.0);
            if r + 1 < grid_rows {
                grid_h += geo.grid_gap_y;
            }
        }
        let bal_h = if balances.is_empty() || assets_fit {
            0.0
        } else {
            geo.bal_gap_top + balance_strip_height(&balances, &fonts, inner_w, geo)
        };
        let tok_h = token_section_height(&groups, inner_w, geo);
        (grid_h, bal_h, tok_h)
    };
    // 余额备注（标题区模式下另起小字；底部紧凑条模式下已含在条内）
    let notes_h = |geo: &Geo| -> f32 {
        if balances.is_empty() || !assets_fit {
            0.0
        } else {
            balance_notes_height(&balances, &fonts, inner_w, geo)
        }
    };
    // 右下角更新时间行
    let foot_h = if model.footer.is_empty() { 0.0 } else { FOOT_GAP + FOOT_LINE_H };
    let body_h = |geo: &Geo, g: f32, b: f32, t: f32| -> f32 {
        geo.pad_top + HEADER_LABEL_H + HEADER_BIG_H + geo.div_gap_top + 1.0 + geo.div_gap_bot
            + g
            + b
            + t
            + notes_h(geo)
            + foot_h
            + geo.pad_bottom
    };
    let geo_full = Geo::new(1.0);
    let (g1, b1, t1) = calc(&geo_full);
    let h1 = body_h(&geo_full, g1, b1, t1);
    let geo_min = Geo::new(0.0);
    let (g0, b0, t0) = calc(&geo_min);
    let h0 = body_h(&geo_min, g0, b0, t0);
    // 目标：整张提示卡（含投影边距）不超过 TIP_TARGET_H
    let target = TIP_TARGET_H - M_TOP - M_BOTTOM;
    let geo = if h1 > target && h1 > h0 {
        Geo::new(((target - h0) / (h1 - h0)).clamp(0.0, 1.0))
    } else {
        geo_full
    };
    let (grid_h, bal_h, tok_h) = calc(&geo);
    // 每一行的卡片高度（按最终留白算）
    let mut row_heights: Vec<f32> = Vec::with_capacity(grid_rows);
    for items in &row_items {
        let mut h = 0.0f32;
        for (i, span) in items {
            let cw = if *span { inner_w - TILE_PAD_X * 2.0 } else { tile_cw };
            h = h.max(tile_height(grid_blocks[*i], &fonts, cw, &geo));
        }
        row_heights.push(h.max(70.0));
    }

    // 总高度
    let mut y = M_TOP + geo.pad_top;
    y += HEADER_LABEL_H + HEADER_BIG_H + geo.div_gap_top + 1.0 + geo.div_gap_bot;
    if n_grid > 0 {
        y += grid_h;
    }
    y += bal_h;
    y += tok_h;
    y += notes_h(&geo);
    y += foot_h;
    y += geo.pad_bottom;
    let card_bottom = y;
    let card_h = card_bottom - M_TOP;
    let th = (card_bottom + M_BOTTOM).round() as u32;
    let tw = (card_w + M_LEFT + M_RIGHT).round() as u32;

    let mut canvas = Canvas::new(tw * SS_TIP, th * SS_TIP);
    draw_soft_shadow(&mut canvas, M_LEFT, M_TOP, card_w, card_h, CARD_R);
    paint_card_bg(&mut canvas, M_LEFT, M_TOP, card_w, card_h, CARD_R);

    // 头部
    let mut cy = M_TOP + geo.pad_top;
    let label_base = cy + 13.5;
    draw_baseline(&mut canvas, &fonts.ai, x0, label_base, "今日用量", [206, 214, 238, 255]);
    cy += HEADER_LABEL_H;
    let big_base = cy + 36.0;
    draw_baseline(&mut canvas, &fonts.big, x0 - 1.0, big_base, &big_num, INK);
    if !big_unit.is_empty() {
        draw_baseline(&mut canvas, &fonts.unit, x0 + big_num_w + 7.0, big_base, &big_unit, [196, 204, 232, 255]);
    }
    // 账户资产（余额 / 积分）：与「万 tokens」同一行，右对齐
    if assets_fit {
        draw_asset_line(&mut canvas, xr, big_base, &asset_entries, &fonts);
    }
    cy += HEADER_BIG_H;
    cy += geo.div_gap_top;
    fill_rect(&mut canvas, x0 * FS, cy * FS, inner_w * FS, 1.0 * FS, [255, 255, 255, 26]);
    cy += 1.0 + geo.div_gap_bot;

    // 订阅网格（独占整行的卡片按整行宽度画）
    if n_grid > 0 {
        for (r, items) in row_items.iter().enumerate() {
            let rh = row_heights[r];
            // 同一行里，所有折线图共用一条底边：取本行「有折线」的卡里
            // 内容最高的那张，其余列的折线补空距后与之对齐
            let mut spark_rel: Option<f32> = None;
            for (i, span) in items {
                let blk = grid_blocks[*i];
                if !blk.series.iter().any(|v| v.is_finite()) {
                    continue;
                }
                let cw = if *span { inner_w - TILE_PAD_X * 2.0 } else { tile_cw };
                let content_bottom = tile_height(blk, &fonts, cw, &geo) - geo.tile_pad_bottom;
                spark_rel = Some(match spark_rel {
                    Some(v) => v.max(content_bottom),
                    None => content_bottom,
                });
            }
            let spark_bottom = cy + spark_rel.unwrap_or(0.0);
            for (c, (i, span)) in items.iter().enumerate() {
                let (tx, tw) = if *span {
                    (x0, inner_w)
                } else {
                    (x0 + c as f32 * (tile_w + GRID_GAP_X), tile_w)
                };
                draw_tile(&mut canvas, tx, cy, tw, grid_blocks[*i], &fonts, &geo, spark_bottom);
            }
            cy += rh + if r + 1 < grid_rows { geo.grid_gap_y } else { 0.0 };
        }
    }

    // 余额/积分：标题区放不下时才回退到底部紧凑条
    if !balances.is_empty() && !assets_fit {
        cy += geo.bal_gap_top;
        cy += draw_balance_strip(&mut canvas, x0, cy, inner_w, &balances, &fonts, &geo);
    }

    // 今日 Token 明细
    if !groups.is_empty() {
        draw_token_section(&mut canvas, x0, xr, cy, inner_w, &groups, &fonts, &geo);
        cy += tok_h;
    }

    // 余额/积分的备注（错误提示、到期提示等）：标题区模式下另起小字
    if assets_fit && !balances.is_empty() {
        cy += draw_balance_notes(&mut canvas, x0, cy, inner_w, &balances, &fonts, &geo);
    }

    // 右下角：更新时间（小字）
    if !model.footer.is_empty() {
        cy += FOOT_GAP;
        draw_right_baseline(&mut canvas, &fonts.foot, xr, cy + FOOT_LINE_H - 3.0, &model.footer, FAINT);
    }

    // 外圈描边（1 逻辑像素白色微光）
    stroke_rounded_rect(&mut canvas, M_LEFT * FS, M_TOP * FS, card_w * FS, card_h * FS, CARD_R * FS, 1.0 * FS, [255, 255, 255, 40]);

    // 整卡等比缩小：超采样画完后一次性缩到目标尺寸，
    // 字号、间距、图标随卡片一起变小
    resize(
        &canvas,
        (tw as f32 * TIP_SCALE).round() as u32,
        (th as f32 * TIP_SCALE).round() as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{TipBlock, TipModel, TipRow};

    fn sample_model() -> TipModel {
        let mut blocks = Vec::new();
        blocks.push(TipBlock {
            title: "Kimi".into(),
            icon: "kimi-coding".into(),
            kind: "normal".into(),
            headline: "100%".into(),
            headline_used: Some(100.0),
            rows: vec![
                TipRow { label: "5h".into(), value: "100%".into(), note: "59m".into(), used: Some(100.0), fill: Some(100.0), is_group: false },
                TipRow { label: "月".into(), value: "60.6%".into(), note: "4d3h".into(), used: Some(60.6), fill: Some(60.6), is_group: false },
            ],
            ..Default::default()
        });
        blocks.push(TipBlock {
            title: "MiniMax".into(),
            icon: "minimax-credits".into(),
            kind: "normal".into(),
            subtitle: "积分 15,982".into(),
            rows: vec![
                TipRow { label: "5h".into(), value: "0%".into(), note: "4h59m".into(), used: Some(0.0), fill: Some(0.0), is_group: false },
                TipRow { label: "周".into(), value: "0%".into(), note: "6d23h".into(), used: Some(0.0), fill: Some(0.0), is_group: false },
            ],
            lines: vec!["30 天内到期 13,982 积分 · 最近 12-25".into()],
            ..Default::default()
        });
        blocks.push(TipBlock {
            title: "OpenDesign".into(),
            icon: "opendesign-plan".into(),
            kind: "normal".into(),
            headline: "31%".into(),
            headline_used: Some(31.0),
            rows: vec![
                TipRow { label: "5h".into(), value: "31%".into(), note: "2h10m".into(), used: Some(31.0), fill: Some(31.0), is_group: false },
                TipRow { label: "周".into(), value: "20.6%".into(), note: "5d2h".into(), used: Some(20.6), fill: Some(20.6), is_group: false },
                TipRow { label: "余额".into(), value: "$1.00".into(), note: String::new(), used: None, fill: None, is_group: false },
            ],
            ..Default::default()
        });
        blocks.push(TipBlock {
            title: "DeepSeek".into(),
            icon: "deepseek-balance".into(),
            kind: "balance".into(),
            subtitle: "¥8.42".into(),
            ..Default::default()
        });
        blocks.push(TipBlock {
            title: "今日 Token".into(),
            kind: "token".into(),
            headline: "2.26亿".into(),
            rows: vec![
                TipRow { label: "MCode".into(), value: "1.16亿".into(), note: "51%".into(), is_group: true, ..Default::default() },
                TipRow { label: "Kimi".into(), value: "6511万".into(), note: "29%".into(), is_group: false, ..Default::default() },
                TipRow { label: "OpenDesign".into(), value: "5040万".into(), note: "22%".into(), is_group: false, ..Default::default() },
                TipRow { label: "Kimi Code".into(), value: "1.10亿".into(), note: "49%".into(), is_group: true, ..Default::default() },
                TipRow { label: "Kimi".into(), value: "6787万".into(), note: "30%".into(), is_group: false, ..Default::default() },
                TipRow { label: "OpenDesign".into(), value: "2659万".into(), note: "12%".into(), is_group: false, ..Default::default() },
                TipRow { label: "OpenCode".into(), value: "1563万".into(), note: "7%".into(), is_group: false, ..Default::default() },
            ],
            ..Default::default()
        });
        TipModel { blocks, footer: "更新于 13:24".into() }
    }

    #[test]
    fn headline_suppressed_when_window_rows_present() {
        // 有额度窗口时，标题右侧不再重复显示百分比（窗口条已经写了同一个数字）
        let mut blk = TipBlock {
            title: "Kimi".into(),
            headline: "76.1%".into(),
            headline_used: Some(76.1),
            ..Default::default()
        };
        assert!(show_headline(&blk), "没有窗口条时大数字不算重复信息");
        blk.rows.push(TipRow {
            label: "5h".into(),
            value: "76.1%".into(),
            used: Some(76.1),
            fill: Some(76.1),
            ..Default::default()
        });
        assert!(!show_headline(&blk), "有窗口条时大数字属于重复信息，应隐藏");
        // 纯余额类（无窗口条）同样保留标题右侧的数值
        let pure = TipBlock {
            title: "余额".into(),
            headline: "12".into(),
            ..Default::default()
        };
        assert!(show_headline(&pure));
        // 没有大数字就没有可显示的东西
        let none = TipBlock { title: "空".into(), ..Default::default() };
        assert!(!show_headline(&none));
    }

    #[test]
    fn wrap_text_truncates_with_ellipsis() {
        let fc = FontCache::new();
        let f = fc.get(10.5, SS_TIP);
        let long = "调用失败的原因是一段非常非常长的错误描述信息".repeat(8);
        let lines = wrap_text(&f, &long, 80.0, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'), "last line should end with ellipsis: {}", lines[1]);
        for l in &lines {
            assert!(measure(&f, l) <= 80.5, "line too wide: {} = {}", l, measure(&f, l));
        }
    }

    #[test]
    fn shadow_no_transparent_gap_under_card() {
        let fc = FontCache::new();
        let model = sample_model();
        let cv = render_tip(&model, &fc);
        let cx = cv.w as i32 / 2;
        let mut y = cv.h as i32 - 1;
        while y > 0 && cv.get(cx, y)[3] == 0 {
            y -= 1;
        }
        // 从底部往上：先经过投影（alpha 0..255 之间），必须连续过渡到不透明卡片，
        // 中途不允许再出现 alpha == 0 的透明缝隙。
        let mut saw_shadow = false;
        while y > 0 && cv.get(cx, y)[3] < 255 {
            let a = cv.get(cx, y)[3];
            assert!(a > 0, "transparent gap at y={} under card", y);
            saw_shadow = true;
            y -= 1;
        }
        assert!(saw_shadow, "expected a soft shadow below the card");
        assert_eq!(cv.get(cx, y)[3], 255, "shadow must lead into opaque card");
        // 从第一行阴影开始往下，阴影必须单调变浅（不能先浅后深形成细亮缝）
        let mut prev = cv.get(cx, y + 1)[3];
        let mut yy = y + 2;
        while yy < cv.h as i32 && cv.get(cx, yy)[3] > 0 {
            let cur = cv.get(cx, yy)[3];
            assert!(cur <= prev + 1, "shadow brightened below card edge at y={}: {} -> {}", yy, prev, cur);
            prev = cur;
            yy += 1;
        }
    }

    #[test]
    fn dark_card_size_alpha_and_opaque_interior() {
        let fc = FontCache::new();
        let model = sample_model();
        let cv = render_tip(&model, &fc);
        let grid_n = model.blocks.iter().filter(|b| b.kind == "normal").count();
        let expect_w = ((card_width(grid_cols(grid_n)) + M_LEFT + M_RIGHT) * TIP_SCALE).round() as u32;
        assert_eq!(cv.w, expect_w);
        // 高度自适应：样例内容应落在目标高度附近（不是越压越高，也不是压过头）
        let th = TIP_TARGET_H * TIP_SCALE;
        assert!(
            (cv.h as f32) >= th - 40.0 && (cv.h as f32) <= th + 40.0,
            "card height should stay near the {}px target, got {}",
            th,
            cv.h
        );
        // 四角透明、卡片内部全部不透明
        assert_eq!(cv.get(0, 0)[3], 0);
        assert_eq!(cv.get(cv.w as i32 - 1, cv.h as i32 - 1)[3], 0);
        for yy in 26..(cv.h as i32 - 34) {
            for xx in 26..(cv.w as i32 - 26) {
                assert_eq!(cv.get(xx, yy)[3], 255, "pixel ({xx},{yy}) alpha != 255");
            }
        }
    }


    #[test]
    fn asset_line_prefers_header_and_falls_back_when_wide() {
        let fc = FontCache::new();
        let fonts = Fonts::new(&fc);
        let mut model = sample_model();
        let bal: Vec<&TipBlock> = model.blocks.iter().filter(|b| b.kind == "balance").collect();
        // 正常宽度：账户资产并进标题区
        let entries = build_asset_entries(&bal);
        let grid_n = model.blocks.iter().filter(|b| b.kind == "normal").count();
        let inner_w = card_width(grid_cols(grid_n)) - PAD_X * 2.0;
        let label_w = measure(&fonts.ai, "今日用量");
        assert!(
            label_w + 20.0 + asset_line_width(&entries, &fonts) <= inner_w,
            "示例账户资产应当能放进标题区"
        );
        // 撑到放不下：必须回退到底部紧凑条，且仍然正常渲染
        for b in model.blocks.iter_mut() {
            if b.kind == "balance" {
                b.title = "超长账户名称非常非常长非常非常长非常非常长超长账户名称非常非常长非常非常长非常非常长".into();
            }
        }
        let bal2: Vec<&TipBlock> = model.blocks.iter().filter(|b| b.kind == "balance").collect();
        let entries2 = build_asset_entries(&bal2);
        assert!(
            label_w + 20.0 + asset_line_width(&entries2, &fonts) > inner_w,
            "超长账户名应当超出标题区宽度"
        );
        let cv = render_tip(&model, &fc);
        let th = TIP_TARGET_H * TIP_SCALE;
        assert!(
            (cv.h as f32) >= th - 60.0 && (cv.h as f32) <= th + 60.0,
            "回退到底部条时卡片高度仍应稳定在目标附近，got {}",
            cv.h
        );
    }
}
