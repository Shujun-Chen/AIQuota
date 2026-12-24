//! Win32 分层窗口：逐像素透明合成。
//!
//! 与 Python 版 usage_widget.py 的 LayeredWindow 对应：
//!   - WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
//!   - WS_POPUP 顶层窗口，鼠标穿透、不抢焦点
//!   - UpdateLayeredWindow + ULW_ALPHA + AC_SRC_ALPHA（需要预乘 alpha）

use crate::canvas::Canvas;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BLENDFUNCTION, HDC, HGDIOBJ, HBITMAP, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowLongPtrW, IsIconic, IsWindowVisible, RegisterClassW, SetWindowPos,
    ShowWindow, UpdateLayeredWindow, GWL_EXSTYLE, WINDOW_EX_STYLE, WINDOW_LONG_PTR_INDEX, WNDCLASSW,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WM_SYSCOMMAND, WS_POPUP,
};

pub const CLASS_NAME: &str = "DshUsageWidgetClass";
pub const WS_EX_LAYERED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0008_0000);
pub const WS_EX_TRANSPARENT: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0000_0020);
pub const WS_EX_TOOLWINDOW: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0000_0080);
pub const WS_EX_NOACTIVATE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0800_0000);
pub const WS_EX_TOPMOST: WINDOW_EX_STYLE = WINDOW_EX_STYLE(0x0000_0008);

/// 宽字符字符串。
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 一个分层窗口。
pub struct LayeredWindow {
    pub hwnd: HWND,
    memdc: Option<HDC>,
    dib: Option<HBITMAP>,
    old_obj: Option<HGDIOBJ>,
    /// 最近一次 UpdateLayeredWindow 的目标位置与尺寸。
    /// 分层窗口的像素内容在 SetWindowPos 之后会被丢弃（窗口退化成一块黑底），
    /// 所以任何 SetWindowPos 之后都必须用这些参数把内容重新贴回去。
    last_dst: Option<POINT>,
    last_size: Option<SIZE>,
    last_alpha: u8,
    pub width: i32,
    pub height: i32,
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::WM_CLOSE;
        if msg == WM_CLOSE {
            return LRESULT(0);
        }
        // 忽略“最小化”系统命令（任务栏“显示桌面”/Win+M 会对顶层窗口发 SC_MINIMIZE），
        // 桌面挂件必须常驻不消失；WM_SYSCOMMAND 低 4 位是系统保留标志。
        if msg == WM_SYSCOMMAND && ((wparam.0 as u32) & 0xFFF0) == 0xF020 {
            return LRESULT(0);
        }
        windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

impl LayeredWindow {
    /// 创建窗口（初始隐藏）。
    pub fn new(title: &str, x: i32, y: i32, w: i32, h: i32) -> Option<LayeredWindow> {
        unsafe {
            let hinstance = GetModuleHandleW(None).ok()?;
            let class = wide(CLASS_NAME);
            let wcls = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wcls);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let t = wide(title);
            let hwnd = CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                PCWSTR(t.as_ptr()),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .ok()?;
            ShowWindow(hwnd, SW_HIDE);
            Some(LayeredWindow {
                hwnd,
                memdc: None,
                dib: None,
                old_obj: None,
                last_dst: None,
                last_size: None,
                last_alpha: 255,
                width: w,
                height: h,
            })
        }
    }

    /// 把画布贴到窗口（预乘 alpha + BGRA）。
    pub fn blit(&mut self, canvas: &Canvas, x: i32, y: i32) -> bool {
        let w = canvas.w as i32;
        let h = canvas.h as i32;
        if w <= 0 || h <= 0 {
            return false;
        }
        unsafe {
            if self.memdc.is_none() {
                self.memdc = Some(CreateCompatibleDC(None));
            }
            let memdc = match self.memdc {
                Some(dc) => dc,
                None => return false,
            };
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
            let dib = match CreateDIBSection(Some(memdc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(d) => d,
                Err(_) => return false,
            };
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(dib.0));
                return false;
            }
            // 直接写入 DIB 位图（预乘 alpha + BGRA），不再额外分配同尺寸临时数组。
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w as usize) * (h as usize) * 4);
            for i in 0..(w as usize) * (h as usize) {
                let r = canvas.data[i * 4] as u32;
                let g = canvas.data[i * 4 + 1] as u32;
                let b = canvas.data[i * 4 + 2] as u32;
                let a = canvas.data[i * 4 + 3] as u32;
                dst[i * 4] = ((b * a) / 255) as u8;
                dst[i * 4 + 1] = ((g * a) / 255) as u8;
                dst[i * 4 + 2] = ((r * a) / 255) as u8;
                dst[i * 4 + 3] = a as u8;
            }
            let old = SelectObject(memdc, HGDIOBJ(dib.0));
            let dst = POINT { x, y };
            let size = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: 1,
            };
            let ok = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst as *const POINT),
                Some(&size as *const SIZE),
                Some(memdc),
                Some(&src as *const POINT),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok();
            if ok {
                self.last_dst = Some(dst);
                self.last_size = Some(size);
            }
            SelectObject(memdc, old);
            if ok {
                if let Some(prev) = self.dib {
                    let _ = DeleteObject(HGDIOBJ(prev.0));
                }
                self.dib = Some(dib);
            } else {
                let _ = DeleteObject(HGDIOBJ(dib.0));
            }
            self.width = w;
            self.height = h;
            ok
        }
    }

    pub fn move_to(&self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// 自愈“显示桌面”/最小化/置顶丢失：不激活窗口地恢复尺寸与可见性，并重新置顶。
    /// 系统的“显示桌面”会最小化甚至清掉顶层窗口的 WS_EX_TOPMOST；主循环每轮调用本方法，
    /// 一旦发现窗口被最小化、隐藏或失去置顶，就用 SW_SHOWNOACTIVATE 还原并重新贴图。
    pub fn ensure_pinned(&mut self, x: i32, y: i32, w: i32, h: i32) {
        unsafe {
            let iconic = IsIconic(self.hwnd).as_bool();
            let visible = IsWindowVisible(self.hwnd).as_bool();
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as usize;
            let topmost = (ex & WS_EX_TOPMOST.0 as usize) != 0;
            if iconic || !visible || !topmost {
                if iconic || !visible {
                    // SW_SHOWNOACTIVATE：还原到上次大小/位置但不抢前台焦点
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                // SetWindowPos 后分层窗口内容会被丢弃，必须重新贴一次
                self.reapply();
            }
        }
    }

    /// 抬 Z 序。分层窗口在 SetWindowPos 之后会丢掉自己的像素内容，
    /// 所以这里必须把最近一次的内容重新贴一次，否则窗口会变成一块黑底。
    pub fn raise_z(&mut self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.reapply();
    }

    /// 用保留的 DIB 重新执行一次 UpdateLayeredWindow（不重建位图）。
    fn reapply(&mut self) {
        let (dst, alpha) = match (self.last_dst, self.last_alpha) {
            (Some(d), a) => (d, a),
            _ => return,
        };
        self.present(dst, alpha);
    }

    /// 最近一次贴图的目标位置。
    pub fn current_pos(&self) -> (i32, i32) {
        self.last_dst.map(|p| (p.x, p.y)).unwrap_or((0, 0))
    }

    /// 动画帧：直接复用已贴好的 DIB，只改窗口位置与整体不透明度，零额外内存分配。
    pub fn present_at(&mut self, x: i32, y: i32, alpha: u8) {
        self.present(POINT { x, y }, alpha);
    }

    fn present(&mut self, dst: POINT, alpha: u8) {
        let size = match self.last_size {
            Some(s) => s,
            None => return,
        };
        let memdc = match self.memdc {
            Some(dc) => dc,
            None => return,
        };
        let dib = match self.dib {
            Some(d) => d,
            None => return,
        };
        unsafe {
            let old = SelectObject(memdc, HGDIOBJ(dib.0));
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: 1,
            };
            let ok = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst as *const POINT),
                Some(&size as *const SIZE),
                Some(memdc),
                Some(&src as *const POINT),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok();
            SelectObject(memdc, old);
            if ok {
                self.last_dst = Some(dst);
                self.last_alpha = alpha;
            }
        }
    }

    pub fn show(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn destroy(&mut self) {
        unsafe {
            if let Some(d) = self.dib.take() {
                let _ = DeleteObject(HGDIOBJ(d.0));
            }
            if let Some(dc) = self.memdc.take() {
                let _ = DeleteDC(dc);
            }
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
        }
    }
}
