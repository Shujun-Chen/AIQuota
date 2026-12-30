//! 官方订阅品牌标志：内置官方 SVG path，运行时解析为归一化多边形并用扫描线填充。
//!
//! 来源（均为官方标志矢量，单色扁平绘制）：
//!   - Kimi：官方 K 标（kimi 官方 SVG / 模型图标库 model-icons/kimi.svg，viewBox 24×24）
//!   - OpenDesign：官网 `https://go.open-design.ai/favicon.svg` 原装图标（viewBox 0.726562 82 82）
//!   - MiniMax / DeepSeek / OpenCode：Simple Icons 收录的官方品牌 path（viewBox 24×24）
//!
//! 统一风格：所有图标使用同一个暗灰单色填充（见 `ICON_INK`），不做彩色 emoji 化。

use std::sync::OnceLock;

use crate::canvas::Canvas;

/// 所有图标统一的单色填充（暗银灰，与浅底/深底圆环内盘都协调，且弱于中层白字）。
pub const ICON_INK: [u8; 4] = [136, 142, 156, 255];

struct IconDef {
    view: (f32, f32, f32, f32), // (x, y, w, h)
    even_odd: bool,
    paths: &'static [&'static str],
}

const KIMI_PATHS: &[&str] = &[
    "M21.846 0a1.923 1.923 0 1 1 0 3.846H20.15a.226.226 0 0 1-.227-.226V1.923C19.923.861 20.784 0 21.846 0z",
    "m11.065 11.199 7.257-7.2c.137-.136.06-.41-.116-.41H14.3a.164.164 0 0 0-.117.051l-7.82 7.756c-.122.12-.302.013-.302-.179V3.82c0-.127-.083-.23-.185-.23h-2.69c-.103 0-.186.103-.186.23v15.95c0 .128.083.23.186.23h2.69c.103 0 .186-.102.186-.23v-3.25c0-.069.025-.135.069-.178l2.424-2.406a.158.158 0 0 1 .205-.023l6.484 4.772a7.677 7.677 0 0 0 3.453 1.283c.108.012.2-.095.2-.23v-3.06c0-.117-.07-.212-.164-.227a5.028 5.028 0 0 1-2.027-.807l-5.613-4.064c-.117-.078-.132-.279-.028-.381z",
];

const OPENDESIGN_PATHS: &[&str] = &[
    "M257.845 0C400.249 0 515.691 115.441 515.691 257.845C515.69 400.249 400.249 515.691 257.845 515.691H34.3052C15.318 515.691 0.00120856 500.376 0.00109242 481.389C0.000740643 423.882 2.66925e-09 309.278 0 257.845C0 115.441 115.441 9.22732e-06 257.845 0ZM257.846 51.5697C143.923 51.5697 51.5697 143.923 51.5697 257.846C51.5699 371.769 143.923 464.122 257.846 464.122C371.769 464.122 464.122 371.769 464.122 257.846C464.122 143.923 371.769 51.5698 257.846 51.5697Z",
    "M244.437 381.08L167.133 177.65C164.631 171.067 171.061 164.612 177.601 167.143L381.126 245.882C389.502 249.123 387.194 261.626 378.22 261.626H260.094V378.173C260.094 387.209 247.644 389.521 244.437 381.08Z",
];

const MINIMAX_PATHS: &[&str] = &[
    "M11.43 3.92a.86.86 0 1 0-1.718 0v14.236a1.999 1.999 0 0 1-3.997 0V9.022a.86.86 0 1 0-1.718 0v3.87a1.999 1.999 0 0 1-3.997 0V11.49a.57.57 0 0 1 1.139 0v1.404a.86.86 0 0 0 1.719 0V9.022a1.999 1.999 0 0 1 3.997 0v9.134a.86.86 0 0 0 1.719 0V3.92a1.998 1.998 0 1 1 3.996 0v11.788a.57.57 0 1 1-1.139 0zm10.572 3.105a2 2 0 0 0-1.999 1.997v7.63a.86.86 0 0 1-1.718 0V3.923a1.999 1.999 0 0 0-3.997 0v16.16a.86.86 0 0 1-1.719 0V18.08a.57.57 0 1 0-1.138 0v2a1.998 1.998 0 0 0 3.996 0V3.92a.86.86 0 0 1 1.719 0v12.73a1.999 1.999 0 0 0 3.996 0V9.023a.86.86 0 1 1 1.72 0v6.686a.57.57 0 0 0 1.138 0V9.022a2 2 0 0 0-1.998-1.997",
];

const DEEPSEEK_PATHS: &[&str] = &[
    "M23.748 4.651c-.254-.124-.364.113-.512.233-.051.04-.094.09-.137.137-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.155-.708-.311-.955-.65-.172-.24-.219-.509-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.094.172.187.129.323-.082.28-.18.553-.266.833-.055.179-.137.218-.328.14a5.5 5.5 0 0 1-1.737-1.179c-.857-.828-1.631-1.743-2.597-2.46a12 12 0 0 0-.689-.47c-.985-.957.13-1.743.387-1.836.27-.098.094-.433-.778-.428-.872.003-1.67.295-2.687.685a3 3 0 0 1-.465.136 9.6 9.6 0 0 0-2.883-.101c-1.885.21-3.39 1.1-4.497 2.622C.082 8.776-.231 10.854.152 13.02c.403 2.284 1.568 4.175 3.36 5.653 1.857 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.132-.284 4.994-1.86.47.234.962.328 1.78.398.629.058 1.235-.031 1.705-.129.735-.155.684-.836.418-.961-2.155-1.004-1.682-.595-2.112-.926 1.095-1.295 2.768-3.598 3.284-6.733.05-.346.115-.834.108-1.114-.004-.171.035-.238.23-.257a4.2 4.2 0 0 0 1.545-.475c1.397-.763 1.96-2.016 2.093-3.517.02-.23-.004-.467-.247-.588M11.58 18.168c-2.088-1.642-3.101-2.183-3.52-2.16-.39.024-.32.472-.234.763.09.288.207.487.371.74.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.168-1.361-.801-2.5-1.86-3.301-3.306-.775-1.393-1.225-2.888-1.299-4.482-.02-.385.094-.522.477-.592a4.7 4.7 0 0 1 1.53-.038c2.131.311 3.946 1.264 5.467 2.774.868.86 1.525 1.887 2.202 2.89.72 1.066 1.494 2.082 2.48 2.915.348.291.626.513.892.677-.802.09-2.14.109-3.055-.615zm1.001-6.44a.306.306 0 0 1 .415-.287.3.3 0 0 1 .113.074.3.3 0 0 1 .086.214c0 .17-.136.307-.308.307a.303.303 0 0 1-.306-.307m3.11 1.596c-.2.081-.4.151-.591.16a1.25 1.25 0 0 1-.798-.254c-.274-.23-.47-.358-.551-.758a1.7 1.7 0 0 1 .015-.588c.07-.327-.007-.537-.238-.727-.188-.156-.426-.199-.689-.199a.6.6 0 0 1-.254-.078.253.253 0 0 1-.114-.358 1 1 0 0 1 .192-.21c.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.392.451.462.576.685.915.176.264.336.536.446.848.066.194-.02.353-.25.45",
];

const OPENCODE_PATHS: &[&str] = &[
    // 官方 https://opencode.ai/favicon.svg（viewBox 0 0 512 512）原样 path：
    // 外框 + 内芯镂空（evenodd），下方小方块为官方深灰内芯，单色绘制时同色填充。
    "M384 416H128V96H384V416ZM320 160H192V352H320V160Z",
    "M320 224V352H192V224H320Z",
];


// WorkBuddy：官方应用图标（viewBox 48×48）里的机器人头，transform 已烘焙进坐标。
// 外轮廓 + 反向绕行的面罩（nonzero 规则下自然镂空）+ 两颗眼睛。
const WORKBUDDY_PATHS: &[&str] = &[
    "M2.386 25.799C2.119 24.506 2.135 23.932 2.463 23.508C2.663 23.251 3.318 22.986 4.108 22.84C6.097 22.491 10.434 22.807 15.259 23.659L15.76 23.745L16.862 22.771C18.69 21.152 19.905 20.244 22.144 18.847C24.478 17.387 27.112 16.186 30.078 15.234L31.03 14.929L31.553 13.556C33.426 8.611 35.345 4.966 36.712 3.753C37.183 3.331 37.211 3.315 37.557 3.294C38.116 3.253 38.628 3.521 39.5 4.315C41.536 6.166 44.372 9.971 46.136 13.22L46.817 14.481L47.779 14.96C48.708 15.429 50.232 16.392 50.868 16.908C51.156 17.146 51.197 17.151 51.496 17.034C52.847 16.508 54.781 17.206 56.488 18.843C58.024 20.315 59.496 22.831 60.059 24.93C60.141 25.268 60.251 25.995 60.29 26.536C60.419 28.436 59.81 29.953 58.637 30.64C58.397 30.778 58.381 30.815 58.388 31.413C58.442 34.258 57.675 37.098 56.134 39.867C54.395 42.977 51.299 46.193 47.108 49.224C44.857 50.862 39.533 53.964 37.126 55.053C31.359 57.65 26.736 58.645 22.72 58.153C20.325 57.863 17.613 56.928 16.009 55.843C15.587 55.551 15.52 55.533 15.197 55.625C13.48 56.119 11.231 55.105 9.32 52.984C8.558 52.136 7.328 50.055 6.93 48.941C6.007 46.334 6.19 43.981 7.419 42.576C7.737 42.214 7.747 42.199 7.677 41.591C7.563 40.595 7.511 39.121 7.563 38.169L7.605 37.281L6.27 34.921C4.204 31.244 2.892 28.158 2.386 25.799Z",
    "M14.085 42.753C14.416 43.735 15.027 44.794 16.249 46.911C17.472 49.028 18.083 50.086 18.768 50.864C21.541 54.014 25.934 55.191 29.911 53.85C30.893 53.519 31.952 52.908 34.069 51.685L46.247 44.654C48.364 43.432 49.423 42.821 50.201 42.136C53.35 39.362 54.527 34.969 53.187 30.992C52.855 30.01 52.244 28.952 51.022 26.835C49.8 24.717 49.189 23.659 48.504 22.881C45.73 19.731 41.337 18.554 37.36 19.895C36.378 20.226 35.319 20.838 33.202 22.06L21.024 29.091C18.907 30.313 17.848 30.924 17.071 31.609C13.921 34.383 12.744 38.776 14.085 42.753Z",
    "M24.283 36.4L24.283 36.4Q25.146 35.901 26.108 36.159Q27.071 36.417 27.569 37.28L30.159 41.767Q30.657 42.63 30.399 43.592Q30.142 44.554 29.279 45.053L29.279 45.053Q28.416 45.551 27.453 45.293Q26.491 45.035 25.993 44.172L23.402 39.685Q22.904 38.823 23.162 37.86Q23.42 36.898 24.283 36.4Z",
    "M37.263 28.905L37.263 28.905Q38.126 28.407 39.088 28.665Q40.051 28.923 40.549 29.786L43.139 34.273Q43.638 35.136 43.38 36.098Q43.122 37.06 42.259 37.558L42.259 37.558Q41.396 38.057 40.434 37.799Q39.471 37.541 38.973 36.678L36.383 32.191Q35.885 31.328 36.142 30.366Q36.4 29.404 37.263 28.905Z",
];

fn def_for(kind: &str) -> IconDef {
    match kind {
        "kimi-coding" => IconDef { view: (0.0, 0.0, 24.0, 24.0), even_odd: true, paths: KIMI_PATHS },
        "opendesign-plan" => IconDef { view: (0.0, 0.0, 515.691, 515.691), even_odd: true, paths: OPENDESIGN_PATHS },
        "minimax-credits" => IconDef { view: (0.0, 0.0, 24.0, 24.0), even_odd: false, paths: MINIMAX_PATHS },
        "deepseek-balance" => IconDef { view: (0.0, 0.0, 24.0, 24.0), even_odd: false, paths: DEEPSEEK_PATHS },
        "opencode" => IconDef { view: (0.0, 0.0, 512.0, 512.0), even_odd: true, paths: OPENCODE_PATHS },
        "workbuddy-credits" => IconDef { view: (0.0, 0.0, 48.0, 48.0), even_odd: false, paths: WORKBUDDY_PATHS },
        _ => IconDef { view: (0.0, 0.0, 512.0, 512.0), even_odd: true, paths: OPENCODE_PATHS },
    }
}

/// 解析后的图标几何：子多边形（归一化到 0..1 的 viewBox 空间）+ 实际墨迹包围盒。
struct IconGeo {
    polys: Vec<Vec<(f32, f32)>>,
    bbox: (f32, f32, f32, f32), // 在 0..1 空间中的实际墨迹 bbox
}

static ICON_GEOS: OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<IconGeo>>>> = OnceLock::new();

fn cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<IconGeo>>> {
    ICON_GEOS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Lexer<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' || c == b',' {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn cmd(&mut self) -> Option<u8> {
        self.ws();
        if self.i < self.b.len() && self.b[self.i].is_ascii_alphabetic() {
            let c = self.b[self.i];
            self.i += 1;
            return Some(c);
        }
        None
    }
    fn has_num(&mut self) -> bool {
        self.ws();
        if self.i >= self.b.len() {
            return false;
        }
        let c = self.b[self.i];
        c == b'-' || c == b'+' || c == b'.' || c.is_ascii_digit()
    }
    fn num(&mut self) -> Option<f64> {
        self.ws();
        let start = self.i;
        if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            self.i += 1;
            if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
                self.i += 1;
            }
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if self.i == start {
            return None;
        }
        std::str::from_utf8(&self.b[start..self.i]).ok()?.parse().ok()
    }
    fn flag(&mut self) -> bool {
        self.ws();
        if self.i < self.b.len() && (self.b[self.i] == b'0' || self.b[self.i] == b'1') {
            let f = self.b[self.i] == b'1';
            self.i += 1;
            f
        } else {
            false
        }
    }
}

fn cubic_pt(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    (
        u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
        u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
    )
}

fn quad_pt(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    (u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1)
}

fn arc_pts(p0: (f64, f64), rx0: f64, ry0: f64, phi_deg: f64, large: bool, sweep: bool, p1: (f64, f64)) -> Vec<(f64, f64)> {
    if (p0.0 - p1.0).abs() < 1e-9 && (p0.1 - p1.1).abs() < 1e-9 {
        return vec![];
    }
    let mut rx = rx0.abs();
    let mut ry = ry0.abs();
    if rx < 1e-9 || ry < 1e-9 {
        return vec![p1];
    }
    let phi = phi_deg.to_radians();
    let (sp, cp) = phi.sin_cos();
    let dx2 = (p0.0 - p1.0) / 2.0;
    let dy2 = (p0.1 - p1.1) / 2.0;
    let xp = cp * dx2 + sp * dy2;
    let yp = -sp * dx2 + cp * dy2;
    let lam = (xp * xp) / (rx * rx) + (yp * yp) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp;
    let den = rx * rx * yp * yp + ry * ry * xp * xp;
    let sign = if large != sweep { 1.0 } else { -1.0 };
    let coef = sign * (num.max(0.0) / den.max(1e-12)).sqrt();
    let cxp = coef * (rx * yp / ry);
    let cyp = coef * (-ry * xp / rx);
    let cx = cp * cxp - sp * cyp + (p0.0 + p1.0) / 2.0;
    let cy = sp * cxp + cp * cyp + (p0.1 + p1.1) / 2.0;
    // vector angles from center in unit circle coords
    let u1x = (xp - cxp) / rx;
    let u1y = (yp - cyp) / ry;
    let u2x = (-xp - cxp) / rx;
    let u2y = (-yp - cyp) / ry;
    let a1 = u1y.atan2(u1x);
    let mut da = (u1x * u2y - u1y * u2x).atan2(u1x * u2x + u1y * u2y);
    if !sweep && da > 0.0 {
        da -= std::f64::consts::TAU;
    } else if sweep && da < 0.0 {
        da += std::f64::consts::TAU;
    }
    let n = ((da.abs().to_degrees() / 5.0).ceil() as usize).max(2);
    let mut out = Vec::with_capacity(n);
    for k in 1..=n {
        let a = a1 + da * (k as f64 / n as f64);
        let x = cx + rx * (cp * a.cos() - sp * a.sin());
        let y = cy + rx * (sp * a.cos() + cp * a.sin());
        out.push((x, y));
    }
    out
}

fn parse_path(d: &str) -> Vec<Vec<(f64, f64)>> {
    let mut lx = Lexer { b: d.as_bytes(), i: 0 };
    let mut polys: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let mut pos = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    let mut prev_cmd = b'M';
    let mut prev_ctrl: Option<(f64, f64)> = None;
    let mut cur_cmd = b'M';

    loop {
        if let Some(c) = lx.cmd() {
            cur_cmd = c;
        } else if !lx.has_num() {
            break;
        }
        let rel = cur_cmd.is_ascii_lowercase();
        let upper = cur_cmd.to_ascii_uppercase();
        match upper {
            b'M' => {
                if !cur.is_empty() {
                    polys.push(std::mem::take(&mut cur));
                }
                let nx = match lx.num() { Some(v) => v, None => break };
                let ny = match lx.num() { Some(v) => v, None => break };
                let p = if rel { (pos.0 + nx, pos.1 + ny) } else { (nx, ny) };
                pos = p;
                start = p;
                cur.push(p);
                prev_ctrl = None;
                cur_cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let nx = match lx.num() { Some(v) => v, None => break };
                let ny = match lx.num() { Some(v) => v, None => break };
                pos = if rel { (pos.0 + nx, pos.1 + ny) } else { (nx, ny) };
                cur.push(pos);
                prev_ctrl = None;
            }
            b'H' => {
                let nx = match lx.num() { Some(v) => v, None => break };
                pos = if rel { (pos.0 + nx, pos.1) } else { (nx, pos.1) };
                cur.push(pos);
                prev_ctrl = None;
            }
            b'V' => {
                let ny = match lx.num() { Some(v) => v, None => break };
                pos = if rel { (pos.0, pos.1 + ny) } else { (pos.0, ny) };
                cur.push(pos);
                prev_ctrl = None;
            }
            b'C' => {
                let mut ok = true;
                let (mut x1, mut y1, mut x2, mut y2, mut x, mut y) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                for v in [&mut x1, &mut y1, &mut x2, &mut y2, &mut x, &mut y] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let (p0, p1, p2, p3) = if rel {
                    (pos, (pos.0 + x1, pos.1 + y1), (pos.0 + x2, pos.1 + y2), (pos.0 + x, pos.1 + y))
                } else {
                    (pos, (x1, y1), (x2, y2), (x, y))
                };
                for k in 1..=12 {
                    cur.push(cubic_pt(p0, p1, p2, p3, k as f64 / 12.0));
                }
                pos = p3;
                prev_ctrl = Some(p2);
            }
            b'S' => {
                let (mut x2, mut y2, mut x, mut y) = (0.0, 0.0, 0.0, 0.0);
                let mut ok = true;
                for v in [&mut x2, &mut y2, &mut x, &mut y] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let p1 = match prev_ctrl {
                    Some(pc) if prev_cmd.to_ascii_uppercase() == b'C' || prev_cmd.to_ascii_uppercase() == b'S' => (2.0 * pos.0 - pc.0, 2.0 * pos.1 - pc.1),
                    _ => pos,
                };
                let (p2, p3) = if rel { ((pos.0 + x2, pos.1 + y2), (pos.0 + x, pos.1 + y)) } else { ((x2, y2), (x, y)) };
                for k in 1..=12 {
                    cur.push(cubic_pt(pos, p1, p2, p3, k as f64 / 12.0));
                }
                pos = p3;
                prev_ctrl = Some(p2);
            }
            b'Q' => {
                let (mut x1, mut y1, mut x, mut y) = (0.0, 0.0, 0.0, 0.0);
                let mut ok = true;
                for v in [&mut x1, &mut y1, &mut x, &mut y] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let (p1, p2) = if rel { ((pos.0 + x1, pos.1 + y1), (pos.0 + x, pos.1 + y)) } else { ((x1, y1), (x, y)) };
                for k in 1..=10 {
                    cur.push(quad_pt(pos, p1, p2, k as f64 / 10.0));
                }
                pos = p2;
                prev_ctrl = Some(p1);
            }
            b'T' => {
                let (mut x, mut y) = (0.0, 0.0);
                let mut ok = true;
                for v in [&mut x, &mut y] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let pc = match prev_ctrl {
                    Some(pc) if prev_cmd.to_ascii_uppercase() == b'Q' || prev_cmd.to_ascii_uppercase() == b'T' => (2.0 * pos.0 - pc.0, 2.0 * pos.1 - pc.1),
                    _ => pos,
                };
                let p2 = if rel { (pos.0 + x, pos.1 + y) } else { (x, y) };
                for k in 1..=10 {
                    cur.push(quad_pt(pos, pc, p2, k as f64 / 10.0));
                }
                pos = p2;
                prev_ctrl = Some(pc);
            }
            b'A' => {
                let mut ok = true;
                let (mut rx, mut ry, mut rot) = (0.0, 0.0, 0.0);
                for v in [&mut rx, &mut ry, &mut rot] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let large = lx.flag();
                let sweep = lx.flag();
                let (mut x, mut y) = (0.0, 0.0);
                for v in [&mut x, &mut y] {
                    match lx.num() { Some(n) => *v = n, None => { ok = false; break } }
                }
                if !ok { break; }
                let p1 = if rel { (pos.0 + x, pos.1 + y) } else { (x, y) };
                for pt in arc_pts(pos, rx, ry, rot, large, sweep, p1) {
                    cur.push(pt);
                }
                pos = p1;
                prev_ctrl = None;
            }
            b'Z' => {
                if !cur.is_empty() {
                    cur.push(start);
                    polys.push(std::mem::take(&mut cur));
                }
                pos = start;
                prev_ctrl = None;
            }
            _ => break,
        }
        prev_cmd = upper;
    }
    if !cur.is_empty() {
        polys.push(cur);
    }
    polys
}

fn get_geo(kind: &str) -> std::sync::Arc<IconGeo> {
    if let Some(g) = cache().lock().unwrap().get(kind) {
        return g.clone();
    }
    let def = def_for(kind);
    let (vx, vy, vw, vh) = def.view;
    let mut polys: Vec<Vec<(f32, f32)>> = Vec::new();
    for d in def.paths {
        for poly in parse_path(d) {
            if poly.len() < 3 {
                continue;
            }
            let norm: Vec<(f32, f32)> = poly
                .into_iter()
                .map(|(x, y)| (((x - vx as f64) / vw as f64) as f32, ((y - vy as f64) / vh as f64) as f32))
                .collect();
            polys.push(norm);
        }
    }
    let mut x0 = f32::MAX;
    let mut y0 = f32::MAX;
    let mut x1 = f32::MIN;
    let mut y1 = f32::MIN;
    for p in &polys {
        for &(x, y) in p {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 {
        x0 = 0.0;
        y0 = 0.0;
        x1 = 1.0;
        y1 = 1.0;
    }
    let geo = std::sync::Arc::new(IconGeo { polys, bbox: (x0, y0, x1, y1) });
    cache().lock().unwrap().insert(kind.to_string(), geo.clone());
    geo
}

/// 查询在给定 max_w × max_h 限制下，图标实际墨迹的逻辑宽高（与 draw_brand_icon 严格一致）。
pub fn brand_icon_ink_size(kind: &str, max_w: f32, max_h: f32) -> (f32, f32) {
    let geo = get_geo(kind);
    let (bx0, by0, bx1, by1) = geo.bbox;
    let bw = (bx1 - bx0).max(1e-4);
    let bh = (by1 - by0).max(1e-4);
    let s = (max_w / bw).min(max_h / bh);
    (s * bw, s * bh)
}

/// 画官方单色标志（本体默认超采样倍率）。
pub fn draw_brand_icon(canvas: &mut Canvas, kind: &str, cx: f32, cy_ink: f32, max_w: f32, max_h: f32, color: [u8; 4]) {
    draw_brand_icon_ss(canvas, kind, cx, cy_ink, max_w, max_h, color, super::render::SS);
}

/// 画官方单色标志：将实际墨迹包围盒居中到 (cx, cy_ink)（逻辑像素），限制在 max_w × max_h 内保持比例。
/// ss 为调用方画布的超采样倍率（本体 4，弹窗 2）。
pub fn draw_brand_icon_ss(canvas: &mut Canvas, kind: &str, cx: f32, cy_ink: f32, max_w: f32, max_h: f32, color: [u8; 4], ss: u32) {
    let geo = get_geo(kind);
    let (bx0, by0, bx1, by1) = geo.bbox;
    let bw = (bx1 - bx0).max(1e-4);
    let bh = (by1 - by0).max(1e-4);
    // 缩放：1 单位归一化尺寸对应的画布像素（超采样）
    let s = (max_w / bw).min(max_h / bh);
    let fs = ss as f32;
    let px_per_unit = s * fs;
    let bcx = (bx0 + bx1) * 0.5;
    let bcy = (by0 + by1) * 0.5;
    let ccx = cx * fs;
    let ccy = cy_ink * fs;

    // 扫描线光栅化：支持 nonzero / evenodd 与多子路径孔洞
    let half = 0.5;
    let x_min_px = (ccx - s * bw * fs * 0.5).floor() as i32 - 1;
    let x_max_px = (ccx + s * bw * fs * 0.5).ceil() as i32 + 1;
    let y_min_px = (ccy - s * bh * fs * 0.5).floor() as i32 - 1;
    let y_max_px = (ccy + s * bh * fs * 0.5).ceil() as i32 + 1;

    let def_even_odd = def_for(kind).even_odd;
    let _ = even_odd_unused(def_even_odd);

    for py in y_min_px..y_max_px {
        let y = py as f32 + half;
        // 收集 (x 交点, 方向 ±1)
        let mut xs: Vec<(f32, i32)> = Vec::new();
        for poly in &geo.polys {
            let n = poly.len();
            for i in 0..n {
                let (ux0, uy0) = poly[i];
                let (ux1, uy1) = poly[(i + 1) % n];
                let ax = ccx + (ux0 - bcx) * px_per_unit;
                let ay = ccy + (uy0 - bcy) * px_per_unit;
                let bx = ccx + (ux1 - bcx) * px_per_unit;
                let by = ccy + (uy1 - bcy) * px_per_unit;
                if (ay <= y && by > y) || (by <= y && ay > y) {
                    let t = (y - ay) / (by - ay);
                    let ix = ax + t * (bx - ax);
                    let dir = if by > ay { 1 } else { -1 };
                    xs.push((ix, dir));
                }
            }
        }
        if xs.is_empty() {
            continue;
        }
        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut wn: i32 = 0;
        let mut start_x: f32 = 0.0;
        let mut started = false;
        for &(ix, dir) in &xs {
            let before = if def_even_odd { wn & 1 != 0 } else { wn != 0 };
            wn += dir;
            let after = if def_even_odd { wn & 1 != 0 } else { wn != 0 };
            if !before && after {
                start_x = ix;
                started = true;
            } else if before && !after && started {
                let xa = start_x.ceil() as i32;
                let xb = ix.ceil() as i32 - 1;
                for px in xa.max(x_min_px)..=xb.min(x_max_px) {
                    canvas.blend(px, py, color);
                }
                started = false;
            }
        }
    }
}

fn even_odd_unused(b: bool) -> bool {
    b
}
