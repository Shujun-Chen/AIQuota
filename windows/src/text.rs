//! 文本绘制：把 GDI 栅格化的字形混合进画布。
//!
//! 锚点约定与 Pillow 一致：Pillow `d.text((x, y), s)` 的 y 是字形 ascender 顶
//! （anchor 默认 "la"），所以这里 baseline_y = y + ascent。
//! GDI 的 gmptGlyphOrigin.y 是位图**顶边**相对基线的向上距离，因此位图顶边
//! 屏幕坐标为 baseline_y - top。

use crate::canvas::Canvas;
use crate::font::LoadedFont;

/// 在 (x, y) 处画文本，y 为字形顶部（Pillow "la" 锚点）。
pub fn draw_text(canvas: &mut Canvas, font: &LoadedFont, x: f32, y: f32, text: &str, color: [u8; 4]) {
    if text.is_empty() {
        return;
    }
    let baseline = y + font.ascent();
    let mut pen_x = x;
    for ch in text.chars() {
        let g = match font.glyph(ch) {
            Some(g) => g,
            None => continue,
        };
        if g.width > 0 && g.height > 0 {
            let ox = pen_x + g.left as f32;
            let oy = baseline - g.top as f32;
            for row in 0..g.height {
                for col in 0..g.width {
                    let cov = g.coverage[(row * g.width + col) as usize] as f32 / 255.0;
                    if cov <= 0.0 {
                        continue;
                    }
                    let px = (ox + col as f32).round() as i32;
                    let py = (oy + row as f32).round() as i32;
                    blend_pixel(canvas, px, py, color, cov);
                }
            }
        }
        pen_x += g.advance;
    }
}

/// 覆盖式混合一个像素：颜色不透明时直接覆写（对应 Pillow ImageDraw 覆盖语义）。
fn blend_pixel(canvas: &mut Canvas, x: i32, y: i32, c: [u8; 4], cov: f32) {
    if x < 0 || y < 0 || x >= canvas.w as i32 || y >= canvas.h as i32 {
        return;
    }
    let a = (cov.clamp(0.0, 1.0) * (c[3] as f32 / 255.0)).clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    if c[3] == 255 && a >= 0.999 {
        canvas.put(x, y, [c[0], c[1], c[2], 255]);
        return;
    }
    let i = ((y as u32 * canvas.w + x as u32) * 4) as usize;
    let da = canvas.data[i + 3] as f32 / 255.0;
    let out_a = a + da * (1.0 - a);
    for k in 0..3 {
        let s = c[k] as f32 / 255.0;
        let d = canvas.data[i + k] as f32 / 255.0;
        let v = (s * a + d * da * (1.0 - a)) / out_a.max(1e-6);
        canvas.data[i + k] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    canvas.data[i + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}
