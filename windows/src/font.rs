//! 字体加载与文本度量（Win32 GDI 按需栅格化）。
//!
//! 为什么不用 fontdue：fontdue 在 `Font::from_bytes` 时会为整个字库（3 万+ 汉字）
//! 预生成矢量轮廓并常驻（微软雅黑单字重约 363 MB），按字号缓存 + 深拷贝会把
//! 一个几十像素的小挂件推到 1 GB 以上。
//!
//! 这里改用系统 GDI：
//!   - 字体文件与字形缓存由系统全局共享，进程内不读入整份 TTF/TTC；
//!   - `GetGlyphOutlineW(GGO_GRAY8_BITMAP)` 只栅格化真正画出来的字符；
//!   - 栅格化结果缓存为 8 位覆盖率位图（上限 2048 个，约几百 KB），测量与绘制共用。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LPARAM, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject, EnumFontFamiliesExW, GetGlyphIndicesW,
    GetGlyphOutlineW, GetTextExtentPoint32W, GetTextMetricsW, SelectObject, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, ENUMLOGFONTEXW, FF_DONTCARE, FW_BOLD, FW_NORMAL,
    GGI_MARK_NONEXISTING_GLYPHS, GGO_GLYPH_INDEX, GGO_GRAY8_BITMAP, GGO_METRICS, GLYPHMETRICS, HDC, HFONT,
    HGDIOBJ, LOGFONTW, MAT2, OUT_DEFAULT_PRECIS, FIXED, GET_GLYPH_OUTLINE_FORMAT, TEXTMETRICW,
};

/// GDI_ERROR = 0xFFFFFFFF
const GDI_ERR: u32 = 0xFFFF_FFFF;
/// 单张脸最多缓存的字形数（约 2048 * 2KB ≈ 4MB 封顶，正常卡片只需一两百个）
const MAX_CACHED_GLYPHS: usize = 2048;

/// 一个字形的栅格化结果。
pub struct GlyphBitmap {
    pub width: u32,
    pub height: u32,
    /// 位图左边相对笔位原点的偏移（像素）。
    pub left: i32,
    /// 位图顶边相对基线的向上距离（像素）。
    pub top: i32,
    /// 前进宽度（像素）。
    pub advance: f32,
    /// 自上而下、每像素 0..=255 的覆盖率。
    pub coverage: Vec<u8>,
}

struct Face {
    hdc: HDC,
    hfont: HFONT,
    old_font: HGDIOBJ,
    ascent: f32,
    em_px: f32,
    glyphs: HashMap<char, Option<Arc<GlyphBitmap>>>,
}

// 只在主线程通过 Mutex 串行访问；HDC/HFONT 是进程内 GDI 句柄。
unsafe impl Send for Face {}

impl Drop for Face {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old_font);
            let _ = DeleteObject(HGDIOBJ(self.hfont.0));
            let _ = DeleteDC(self.hdc);
        }
    }
}

fn identity_mat2() -> MAT2 {
    MAT2 {
        eM11: FIXED { fract: 0, value: 1 },
        eM12: FIXED { fract: 0, value: 0 },
        eM21: FIXED { fract: 0, value: 0 },
        eM22: FIXED { fract: 0, value: 1 },
    }
}

/// 字体候选链：优先 HarmonyOS Sans SC，回退微软雅黑、黑体。
const FONT_CANDIDATES: &[&str] = &["HarmonyOS Sans SC", "Microsoft YaHei", "SimHei"];
static CHOSEN_FAMILY: OnceLock<&'static str> = OnceLock::new();

unsafe extern "system" fn enum_font_proc(
    lplf: *const LOGFONTW,
    _lptm: *const TEXTMETRICW,
    _font_type: u32,
    lparam: LPARAM,
) -> i32 {
    if lplf.is_null() {
        return 1;
    }
    // windows 0.62 将回调声明为 LOGFONTW*；EnumFontFamiliesExW 实际传入 ENUMLOGFONTEXW*，
    // 其首字段即 elfLogFont: LOGFONTW，可按 ABI 安全还原。
    let names = &mut *(lparam.0 as *mut Vec<String>);
    let face = &(*(lplf as *const ENUMLOGFONTEXW)).elfLogFont.lfFaceName;
    let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
    if let Ok(s) = String::from_utf16(&face[..len]) {
        names.push(s);
    }
    1
}

/// GDI 对不存在的字体名会静默替换（常退化成宋体），所以先枚举确认真实安装的族名。
/// 枚举结果只用于启动时选一次字体族，不常驻内存。
fn chosen_family(hdc: HDC) -> &'static str {
    *CHOSEN_FAMILY.get_or_init(|| {
        let mut names: Vec<String> = Vec::new();
        unsafe {
            let mut lf: LOGFONTW = std::mem::zeroed();
            lf.lfCharSet = DEFAULT_CHARSET;
            EnumFontFamiliesExW(
                hdc,
                &lf,
                Some(enum_font_proc),
                LPARAM(&mut names as *mut Vec<String> as isize),
                0,
            );
        }
        for cand in FONT_CANDIDATES {
            if names.iter().any(|n| n.eq_ignore_ascii_case(cand)) {
                return cand;
            }
        }
        "Microsoft YaHei"
    })
}

impl Face {
    fn new(weight: u16, px: f32) -> Option<Face> {
        let height = -(px.round().max(1.0) as i32);
        let weight = weight as i32;
        unsafe {
            let probe_dc = CreateCompatibleDC(None);
            if probe_dc.0.is_null() {
                return None;
            }
            let base = chosen_family(probe_dc);
            let _ = DeleteDC(probe_dc);
            // HarmonyOS Sans 的 SemiBold 在 GDI 下是独立族名，数字更有支撑感
            let face_name = if weight == 600 && base == "HarmonyOS Sans SC" {
                "HarmonyOS Sans SC Semibold"
            } else {
                base
            };
            let wide: Vec<u16> = face_name.encode_utf16().chain(std::iter::once(0)).collect();
            let hfont = CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                (DEFAULT_PITCH.0 as u32) | ((FF_DONTCARE.0 as u32) << 4),
                PCWSTR(wide.as_ptr()),
            );
            if hfont.0.is_null() {
                return None;
            }
            let hdc = CreateCompatibleDC(None);
            if hdc.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(hfont.0));
                return None;
            }
            let old_font = SelectObject(hdc, HGDIOBJ(hfont.0));
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            let ascent = if GetTextMetricsW(hdc, &mut tm).as_bool() {
                tm.tmAscent as f32
            } else {
                px * 0.8
            };
            Some(Face { hdc, hfont, old_font, ascent, em_px: px, glyphs: HashMap::new() })
        }
    }

    fn glyph(&mut self, ch: char) -> Option<Arc<GlyphBitmap>> {
        if let Some(c) = self.glyphs.get(&ch) {
            return c.clone();
        }
        let raster = self.rasterize(ch);
        if self.glyphs.len() >= MAX_CACHED_GLYPHS {
            self.glyphs.clear();
        }
        self.glyphs.insert(ch, raster.clone());
        raster
    }

    fn rasterize(&self, ch: char) -> Option<Arc<GlyphBitmap>> {
        let mut utf16 = [0u16; 2];
        let n = ch.encode_utf16(&mut utf16).len() as i32;
        let mut gi = 0xFFFFu16;
        let mat = identity_mat2();
        // 空格/制表/全角空格等空白字符无墨迹轮廓，GetGlyphOutlineW 会失败或步进为 0；
        // 直接用 GDI 文本范围度量真实前进宽度，避免中英文之间空格被吞。
        if ch == ' ' || ch == '\t' || ch == '\u{00A0}' || ch == '\u{3000}' {
            unsafe {
                let mut sz = SIZE { cx: 0, cy: 0 };
                let ok = GetTextExtentPoint32W(self.hdc, &utf16[..n as usize], &mut sz);
                let mut adv = if ok.as_bool() && sz.cx > 0 { sz.cx as f32 } else { (self.em_px * 0.30).round() };
                if ch == '\t' {
                    adv *= 2.0;
                }
                return Some(Arc::new(GlyphBitmap {
                    width: 0,
                    height: 0,
                    left: 0,
                    top: 0,
                    advance: adv,
                    coverage: Vec::new(),
                }));
            }
        }
        unsafe {
            GetGlyphIndicesW(
                self.hdc,
                PCWSTR(utf16.as_ptr()),
                n,
                &mut gi,
                GGI_MARK_NONEXISTING_GLYPHS,
            );
            if gi == 0xFFFF {
                return None;
            }
            let fmt = GET_GLYPH_OUTLINE_FORMAT(GGO_GRAY8_BITMAP.0 | GGO_GLYPH_INDEX.0);
            let mut gm: GLYPHMETRICS = std::mem::zeroed();
            let ret = GetGlyphOutlineW(self.hdc, gi as u32, fmt, &mut gm, 0, None, &mat);
            if ret == GDI_ERR {
                return None;
            }
            let mut advance = gm.gmCellIncX as f32;
            let w = gm.gmBlackBoxX;
            let h = gm.gmBlackBoxY;
            if w == 0 || h == 0 || w > 1024 || h > 1024 {
                // 空格等无墨迹字形在 GGO_GRAY8_BITMAP 模式下 gmCellIncX 可能为 0，
                // 改用 GGO_METRICS 取真实前进宽度，否则空格会被吞掉让中英文黏在一起。
                if advance <= 0.0 {
                    let fmt_m = GET_GLYPH_OUTLINE_FORMAT(GGO_METRICS.0 | GGO_GLYPH_INDEX.0);
                    let mut gm2: GLYPHMETRICS = std::mem::zeroed();
                    let r2 = GetGlyphOutlineW(self.hdc, gi as u32, fmt_m, &mut gm2, 0, None, &mat);
                    if r2 != GDI_ERR && gm2.gmCellIncX > 0 {
                        advance = gm2.gmCellIncX as f32;
                    }
                }
                return Some(Arc::new(GlyphBitmap {
                    width: 0,
                    height: 0,
                    left: 0,
                    top: 0,
                    advance,
                    coverage: Vec::new(),
                }));
            }
            let stride = ((w + 3) & !3) as usize;
            let mut raw = vec![0u8; stride * h as usize];
            let ret2 = GetGlyphOutlineW(
                self.hdc,
                gi as u32,
                fmt,
                &mut gm,
                raw.len() as u32,
                Some(raw.as_mut_ptr() as *mut core::ffi::c_void),
                &mat,
            );
            if ret2 == GDI_ERR {
                return None;
            }
            // GGO_GRAY8_BITMAP：每行 4 字节对齐，取值为 0(背景)..=64(前景)。
            // 注意实测行序为自上而下（与 1-bit GGO_BITMAP 的自底向上不同），不可翻转。
            let mut coverage = vec![0u8; (w * h) as usize];
            for row in 0..h as usize {
                let src = &raw[row * stride..row * stride + w as usize];
                let dst = &mut coverage[row * w as usize..(row + 1) * w as usize];
                for (d, &v) in dst.iter_mut().zip(src.iter()) {
                    *d = ((v as u16 * 255) / 64).min(255) as u8;
                }
            }
            Some(Arc::new(GlyphBitmap {
                width: w,
                height: h,
                left: gm.gmptGlyphOrigin.x,
                top: gm.gmptGlyphOrigin.y,
                advance,
                coverage,
            }))
        }
    }
}

#[derive(Default)]
struct Inner {
    faces: HashMap<(u16, u32), Option<Face>>,
}

/// 字体缓存：内部只持有 GDI 字体句柄与少量字形位图。
pub struct FontCache {
    inner: Mutex<Inner>,
}

/// 指定像素字号的轻量字体句柄（不持有大内存，可随意拷贝）。
#[derive(Clone, Copy)]
pub struct LoadedFont<'a> {
    cache: &'a FontCache,
    weight: u16,
    pub px: f32,
}

impl<'a> LoadedFont<'a> {
    pub fn ascent(&self) -> f32 {
        let mut g = self.cache.inner.lock().unwrap();
        g.faces
            .entry((self.weight, self.px.round() as u32))
            .or_insert_with(|| Face::new(self.weight, self.px))
            .as_ref()
            .map(|f| f.ascent)
            .unwrap_or(self.px * 0.8)
    }

    pub fn glyph(&self, ch: char) -> Option<Arc<GlyphBitmap>> {
        let mut g = self.cache.inner.lock().unwrap();
        let face = g
            .faces
            .entry((self.weight, self.px.round() as u32))
            .or_insert_with(|| Face::new(self.weight, self.px));
        face.as_mut().and_then(|f| f.glyph(ch))
    }

    /// 文本总前进宽度（像素）。
    pub fn measure(&self, text: &str) -> f32 {
        let mut sum = 0.0;
        for ch in text.chars() {
            if let Some(g) = self.glyph(ch) {
                sum += g.advance;
            }
        }
        sum
    }
}

impl FontCache {
    pub fn new() -> Self {
        FontCache { inner: Mutex::new(Inner::default()) }
    }

    /// 取指定逻辑字号的常规字体（内部按 SS 超采样放大）。
    pub fn get(&self, size_px: f32, ss: u32) -> LoadedFont<'_> {
        let pixel = (size_px * ss as f32).round().max(1.0);
        LoadedFont { cache: self, weight: 400, px: pixel }
    }

    /// 取半粗体（600）：用于百分比等关键数字。
    pub fn get_semibold(&self, size_px: f32, ss: u32) -> LoadedFont<'_> {
        let pixel = (size_px * ss as f32).round().max(1.0);
        LoadedFont { cache: self, weight: 600, px: pixel }
    }

    /// 取指定逻辑字号的粗体（700）。
    pub fn get_bold(&self, size_px: f32, ss: u32) -> LoadedFont<'_> {
        let pixel = (size_px * ss as f32).round().max(1.0);
        LoadedFont { cache: self, weight: 700, px: pixel }
    }
}
