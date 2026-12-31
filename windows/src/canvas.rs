//! RGBA 画布与自写光栅化。
//!
//! 与 Python 版 render.py 的语义保持一致：
//!   - 所有绘制在 SS=4 超采样画布上做「硬边」填充，最后一次性降采样；
//!     降采样按预乘平均，等价 Pillow 的 resize 抗锯齿效果。
//!   - 颜色不透明时是**覆盖**语义（Pillow ImageDraw 不做 alpha 混合）；
//!     半透明色（本体轨道）与透明底合成时按常规 alpha 混合。
//!   - 本体画布全透明，没有底板，逐像素 alpha 交给分层窗口合成。

/// RGBA 画布（直通 alpha，非预乘）。
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Canvas { w, h, data: vec![0; (w * h * 4) as usize] }
    }

    pub fn size(&self) -> (u32, u32) { (self.w, self.h) }

    /// 直接覆写像素（覆盖语义）。
    pub fn put(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.data[i..i + 4].copy_from_slice(&c);
    }

    pub fn get(&self, x: i32, y: i32) -> [u8; 4] {
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }

    /// alpha 混合一个像素。
    pub fn blend(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        if c[3] == 255 {
            // 覆盖语义（Pillow ImageDraw）：不透明色直接覆写
            self.data[i..i + 4].copy_from_slice(&c);
            return;
        }
        let sa = c[3] as f32 / 255.0;
        let da = self.data[i + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        for k in 0..3 {
            let s = c[k] as f32 / 255.0;
            let d = self.data[i + k] as f32 / 255.0;
            let v = (s * sa + d * da * (1.0 - sa)) / out_a.max(1e-6);
            self.data[i + k] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        self.data[i + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

/// 用「内部判定函数」填充一个区域。
///
/// inside(x, y) 返回该点是否在形状内；坐标是画布像素（浮点）。
pub fn fill_mask<F: Fn(f32, f32) -> bool>(canvas: &mut Canvas, bbox: (f32, f32, f32, f32), inside: F, color: [u8; 4]) {
    let (bx0, by0, bx1, by1) = bbox;
    let x0 = bx0.floor() as i32;
    let y0 = by0.floor() as i32;
    let x1 = bx1.ceil() as i32;
    let y1 = by1.ceil() as i32;
    for py in y0..y1 {
        for px in x0..x1 {
            if inside(px as f32 + 0.5, py as f32 + 0.5) {
                canvas.blend(px, py, color);
            }
        }
    }
}

/// 实心圆。
#[allow(dead_code)]
pub fn fill_circle(canvas: &mut Canvas, cx: f32, cy: f32, r: f32, color: [u8; 4]) {
    fill_mask(
        canvas,
        (cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0),
        |x, y| {
            let dx = x - cx;
            let dy = y - cy;
            dx * dx + dy * dy <= r * r
        },
        color,
    );
}

/// 画一条线段（按点到线段的距离判定，端点为圆头）。
///
/// 坐标是画布像素（浮点）；超采样画布上画粗边，下采样后即为抗锯齿效果。
pub fn draw_line(canvas: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [u8; 4]) {
    let r = (width * 0.5).max(0.5);
    let pad = r + 1.0;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    fill_mask(
        canvas,
        (x0.min(x1) - pad, y0.min(y1) - pad, x0.max(x1) + pad, y0.max(y1) + pad),
        |px, py| {
            let t = if len2 <= 1e-6 {
                0.0
            } else {
                (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0)
            };
            let qx = x0 + t * dx;
            let qy = y0 + t * dy;
            let ex = px - qx;
            let ey = py - qy;
            ex * ex + ey * ey <= r * r
        },
        color,
    );
}

/// 矩形填充。
pub fn fill_rect(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
    fill_mask(
        canvas,
        (x, y, x + w, y + h),
        |px, py| px >= x && px <= x + w && py >= y && py <= y + h,
        color,
    );
}

/// 安全 clamp：f32::clamp 在 min > max 时会 panic。
/// 圆角半径正好等于 w/2 或 h/2 时，x+r 与 x+w-r 在浮点下可能差 1 ulp，
/// 直接 clamp 会触发 "min > max" panic，这里退化为取中点。
#[inline]
fn clamp_safe(v: f32, lo: f32, hi: f32) -> f32 {
    if lo > hi {
        (lo + hi) * 0.5
    } else {
        v.clamp(lo, hi)
    }
}

/// 圆角矩形填充。
pub fn fill_rounded_rect(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 4]) {
    let r = r.min(w / 2.0).min(h / 2.0);
    fill_mask(
        canvas,
        (x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0),
        |px, py| {
            if px < x || px > x + w || py < y || py > y + h {
                return false;
            }
            let qx = clamp_safe(px, x + r, x + w - r);
            let qy = clamp_safe(py, y + r, y + h - r);
            let dx = px - qx;
            let dy = py - qy;
            dx * dx + dy * dy <= r * r
        },
        color,
    );
}

/// 圆角矩形描边（1 逻辑像素宽）。
pub fn stroke_rounded_rect(canvas: &mut Canvas, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: [u8; 4]) {
    let r = r.min(w / 2.0).min(h / 2.0);
    let inner_x = x + width;
    let inner_y = y + width;
    let inner_w = (w - width * 2.0).max(0.0);
    let inner_h = (h - width * 2.0).max(0.0);
    let inner_r = (r - width).max(0.0);
    fill_mask(
        canvas,
        (x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0),
        |px, py| {
            if px < x || px > x + w || py < y || py > y + h {
                return false;
            }
            let qx = clamp_safe(px, x + r, x + w - r);
            let qy = clamp_safe(py, y + r, y + h - r);
            let dx = px - qx;
            let dy = py - qy;
            if dx * dx + dy * dy > r * r {
                return false;
            }
            // 挖掉内圈
            if inner_w > 0.0 && inner_h > 0.0 {
                if px >= inner_x && px <= inner_x + inner_w && py >= inner_y && py <= inner_y + inner_h {
                    let ix = clamp_safe(px, inner_x + inner_r, inner_x + inner_w - inner_r);
                    let iy = clamp_safe(py, inner_y + inner_r, inner_y + inner_h - inner_r);
                    let ddx = px - ix;
                    let ddy = py - iy;
                    if ddx * ddx + ddy * ddy <= inner_r * inner_r {
                        return false;
                    }
                }
            }
            true
        },
        color,
    );
}

/// 圆环扇段（带圆头）。
///
/// 角度约定与 Pillow 一致：0° = 正右，顺时针为正（y 向下）。
/// r 是**中心线半径**，width 是线宽；外缘 = r + width/2。
pub fn stroke_arc(canvas: &mut Canvas, cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32, width: f32, color: [u8; 4]) {
    let half = width / 2.0;
    let outer = r + half;
    let inner = (r - half).max(0.0);
    let full = sweep_deg.abs() >= 359.5;
    let s = start_deg;
    let e = start_deg + sweep_deg;
    // 圆头圆心
    let (c0x, c0y) = (cx + r * s.to_radians().cos(), cy + r * s.to_radians().sin());
    let (c1x, c1y) = (cx + r * e.to_radians().cos(), cy + r * e.to_radians().sin());
    fill_mask(
        canvas,
        (cx - outer - 1.0, cy - outer - 1.0, cx + outer + 1.0, cy + outer + 1.0),
        |px, py| {
            let dx = px - cx;
            let dy = py - cy;
            let d = (dx * dx + dy * dy).sqrt();
            if full {
                if d >= inner && d <= outer {
                    return true;
                }
            } else {
                // ang 与 s 必须用同一坐标系（atan2 结果为 (-180,180]），
                // 否则 s=-90 时 12 点方向会被算成 rel=360，弧线整段丢失。
                let ang = dy.atan2(dx).to_degrees();
                let mut rel = ang - s;
                while rel < 0.0 {
                    rel += 360.0;
                }
                if rel <= sweep_deg && d >= inner && d <= outer {
                    return true;
                }
                // 圆头
                let hx = px - c0x;
                let hy = py - c0y;
                if hx * hx + hy * hy <= half * half {
                    return true;
                }
                let hx = px - c1x;
                let hy = py - c1y;
                if hx * hx + hy * hy <= half * half {
                    return true;
                }
            }
            false
        },
        color,
    );
}

/// 超采样画布缩小到逻辑尺寸（预乘平均，避免边缘发黑）。
pub fn downsample(canvas: &Canvas, w: u32, h: u32, ss: u32) -> Canvas {
    let mut out = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            let mut n = 0.0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = x * ss + sx;
                    let py = y * ss + sy;
                    if px >= canvas.w || py >= canvas.h {
                        continue;
                    }
                    let c = canvas.get(px as i32, py as i32);
                    let af = c[3] as f32 / 255.0;
                    r += c[0] as f32 * af;
                    g += c[1] as f32 * af;
                    b += c[2] as f32 * af;
                    a += af;
                    n += 1.0;
                }
            }
            if n == 0.0 || a <= 0.0 {
                out.put(x as i32, y as i32, [0, 0, 0, 0]);
            } else {
                let oa = (a / n * 255.0).round().clamp(0.0, 255.0) as u8;
                let or_ = (r / a).round().clamp(0.0, 255.0) as u8;
                let og = (g / a).round().clamp(0.0, 255.0) as u8;
                let ob = (b / a).round().clamp(0.0, 255.0) as u8;
                out.put(x as i32, y as i32, [or_, og, ob, oa]);
            }
        }
    }
    out
}

/// 按任意比例缩放画布（面积加权平均，预乘 alpha，避免边缘发黑）。
///
/// 用于「整卡等比缩小」：超采样画完后一次性缩到目标尺寸，
/// 等价于把整张卡片按比例缩小，字号、间距、图标一起变小。
pub fn resize(canvas: &Canvas, w: u32, h: u32) -> Canvas {
    let mut out = Canvas::new(w, h);
    if canvas.w == 0 || canvas.h == 0 || w == 0 || h == 0 {
        return out;
    }
    let sx = canvas.w as f32 / w as f32;
    let sy = canvas.h as f32 / h as f32;
    for y in 0..h {
        let y0 = y as f32 * sy;
        let y1 = (y + 1) as f32 * sy;
        let iy0 = y0.floor() as i32;
        let iy1 = (y1.ceil() as i32).min(canvas.h as i32);
        for x in 0..w {
            let x0 = x as f32 * sx;
            let x1 = (x + 1) as f32 * sx;
            let ix0 = x0.floor() as i32;
            let ix1 = (x1.ceil() as i32).min(canvas.w as i32);
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            let mut n = 0.0f32;
            for py in iy0..iy1 {
                let ch = (y1.min(py as f32 + 1.0) - y0.max(py as f32)).max(0.0);
                if ch <= 0.0 {
                    continue;
                }
                for px in ix0..ix1 {
                    let cw = (x1.min(px as f32 + 1.0) - x0.max(px as f32)).max(0.0);
                    if cw <= 0.0 {
                        continue;
                    }
                    let wgt = cw * ch;
                    let c = canvas.get(px, py);
                    let af = c[3] as f32 / 255.0;
                    r += c[0] as f32 * af * wgt;
                    g += c[1] as f32 * af * wgt;
                    b += c[2] as f32 * af * wgt;
                    a += af * wgt;
                    n += wgt;
                }
            }
            if n == 0.0 || a <= 0.0 {
                out.put(x as i32, y as i32, [0, 0, 0, 0]);
            } else {
                let oa = (a / n * 255.0).round().clamp(0.0, 255.0) as u8;
                let or_ = (r / a).round().clamp(0.0, 255.0) as u8;
                let og = (g / a).round().clamp(0.0, 255.0) as u8;
                let ob = (b / a).round().clamp(0.0, 255.0) as u8;
                out.put(x as i32, y as i32, [or_, og, ob, oa]);
            }
        }
    }
    out
}

/// 导出为 32 位 BMP（无外部依赖，便于外部转 PNG 校对）。
pub fn save_bmp(canvas: &Canvas, path: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&b"BM".to_vec());
    let data_len = canvas.data.len() as u32;
    let header = 54u32;
    out.extend_from_slice(&(header + data_len).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&header.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&canvas.w.to_le_bytes());
    out.extend_from_slice(&canvas.h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..canvas.h).rev() {
        for x in 0..canvas.w {
            let i = ((y * canvas.w + x) * 4) as usize;
            out.push(canvas.data[i + 2]);
            out.push(canvas.data[i + 1]);
            out.push(canvas.data[i]);
            out.push(canvas.data[i + 3]);
        }
    }
    f.write_all(&out)?;
    Ok(())
}