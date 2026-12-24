//! 壁纸亮度采样：决定圆环轨道用深灰还是浅灰。
//!
//! 与 Python 版 usage_widget.py 的 sample_backdrop_luma 对应：
//!   - 贴左下角时本体左侧没有空间，采样本体正上方的窄带
//!   - 采样带避开本体矩形，取到的就是壁纸像素

use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC, HGDIOBJ, SRCCOPY,
};

/// 采样矩形内壁画的灰度中位数（0-255）；失败返回 None。
///
/// 用中位数而不是均值：采样区就是挂件自己所在的位置，里面已经画了彩弧和
/// 轨道，均值会被这些像素带偏（历史上就因此把轨道判成深色、压在深色背景上
/// 看不见，环只剩几段彩弧，看着像卡死转圈）。中位数对少量彩弧不敏感。
pub fn sample_luma(rect: (i32, i32, i32, i32)) -> Option<f64> {
    let (x0, y0, x1, y1) = rect;
    if x1 - x0 < 8 || y1 - y0 < 8 {
        return None;
    }
    let w = x1 - x0;
    let h = y1 - y0;
    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen_dc));
        if mem.0.is_null() {
            let _ = ReleaseDC(None, screen_dc);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: DIB_RGB_COLORS.0,
                ..Default::default()
            },
            bmiColors: Default::default(),
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(d) => d,
            Err(_) => {
                let _ = DeleteDC(mem);
                let _ = ReleaseDC(None, screen_dc);
                return None;
            }
        };
        let old = SelectObject(mem, HGDIOBJ(dib.0));
        let ok = BitBlt(mem, 0, 0, w, h, Some(screen_dc), x0, y0, SRCCOPY).is_ok();
        let mut samples: Vec<f32> = Vec::new();
        if ok && !bits.is_null() {
            let data = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
            for i in 0..(w * h) as usize {
                let p = i * 4;
                let b = data[p] as f32;
                let g = data[p + 1] as f32;
                let r = data[p + 2] as f32;
                samples.push(0.299 * r + 0.587 * g + 0.114 * b);
            }
        }
        SelectObject(mem, old);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen_dc);
        if samples.is_empty() {
            return None;
        }
        samples.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = samples.len() / 2;
        let m = if samples.len() % 2 == 0 {
            (samples[mid - 1] + samples[mid]) * 0.5
        } else {
            samples[mid]
        };
        Some(m as f64)
    }
}

/// 采样带的选择：本体左侧有空间就采左侧，否则采正上方。
pub fn sample_band(rect: (i32, i32, i32, i32), wa: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (x0, y0, x1, y1) = rect;
    if x0 - wa.0 >= 50 {
        return (x0 - 46, y0, x0 - 4, y1);
    }
    (x0, wa.1.max(y0 - 34), x1, wa.1.max(y0 - 4).max(wa.1 + 8))
}
