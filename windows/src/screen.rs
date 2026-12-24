//! 屏幕与工作区查询。

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SystemParametersInfoW, SPI_GETWORKAREA, SM_CXSCREEN, SM_CYSCREEN,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

/// 工作区 (left, top, right, bottom)；失败时回退整屏。
pub fn work_area() -> (i32, i32, i32, i32) {
    unsafe {
        let mut r = RECT::default();
        let pv = Some(&mut r as *mut RECT as *mut core::ffi::c_void);
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, pv, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok() {
            return (r.left, r.top, r.right, r.bottom);
        }
        let cx = GetSystemMetrics(SM_CXSCREEN);
        let cy = GetSystemMetrics(SM_CYSCREEN);
        (0, 0, cx, cy)
    }
}

/// 当前鼠标位置。
pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut p = windows::Win32::Foundation::POINT::default();
        if GetCursorPos(&mut p).is_ok() {
            return Some((p.x, p.y));
        }
        None
    }
}

/// 当前前台窗口。
pub fn foreground_window() -> Option<windows::Win32::Foundation::HWND> {
    let h = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    if h.0.is_null() {
        None
    } else {
        Some(h)
    }
}