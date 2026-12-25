// ---------------- Win32 FFI 与常量 ----------------

use std::ffi::c_void;

pub(crate) type HWND = *mut c_void;
pub(crate) type HINSTANCE = *mut c_void;
pub(crate) type HDC = *mut c_void;
pub(crate) type HBRUSH = *mut c_void;
pub(crate) type HPEN = *mut c_void;
pub(crate) type HFONT = *mut c_void;
pub(crate) type HRGN = *mut c_void;
pub(crate) type HGDIOBJ = *mut c_void;
pub(crate) type HCURSOR = *mut c_void;

pub(crate) const WS_POPUP: u32 = 0x8000_0000;
pub(crate) const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub(crate) const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub(crate) const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub(crate) const SW_SHOWNOACTIVATE: i32 = 4;
pub(crate) const SW_HIDE: i32 = 0;
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_PAINT: u32 = 0x000F;
pub(crate) const WM_MOUSEMOVE: u32 = 0x0200;
pub(crate) const WM_LBUTTONDOWN: u32 = 0x0201;
pub(crate) const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub(crate) const WM_SETCURSOR: u32 = 0x0020;
pub(crate) const WM_TIMER: u32 = 0x0113;
pub(crate) const WM_APP: u32 = 0x8000;
pub(crate) const WM_BAR_SHOW: u32 = WM_APP + 1;
pub(crate) const WM_BAR_HIDE: u32 = WM_APP + 2;
pub(crate) const HTCAPTION: usize = 2;
pub(crate) const SWP_NOACTIVATE: u32 = 0x0010;
pub(crate) const SWP_SHOWWINDOW: u32 = 0x0040;
pub(crate) const IDC_ARROW: usize = 32512;
pub(crate) const IDC_HAND: usize = 32649;
pub(crate) const DT_CENTER: u32 = 0x0001;
pub(crate) const DT_VCENTER: u32 = 0x0004;
pub(crate) const DT_SINGLELINE: u32 = 0x0020;
pub(crate) const NULL_BRUSH: i32 = 5;
pub(crate) const NULL_PEN: i32 = 8;
pub(crate) const SPI_GETWORKAREA: u32 = 0x0030;
pub(crate) const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
pub(crate) const TRANSPARENT_BK: i32 = 1;

#[repr(C)]
pub(crate) struct RECT {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}
impl RECT {
    pub(crate) const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { left: l, top: t, right: r, bottom: b }
    }
    pub(crate) fn width(&self) -> i32 {
        self.right - self.left
    }
    pub(crate) fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
pub(crate) struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
pub(crate) struct MSG {
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
pub(crate) struct WNDCLASSEXW {
    pub(crate) cb_size: u32,
    pub(crate) style: u32,
    pub(crate) lpfn_wndproc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    pub(crate) cb_cls_extra: i32,
    pub(crate) cb_wnd_extra: i32,
    pub(crate) h_instance: HINSTANCE,
    pub(crate) h_icon: *mut c_void,
    pub(crate) h_cursor: HCURSOR,
    pub(crate) hbr_background: HBRUSH,
    pub(crate) lpsz_menu_name: *const u16,
    pub(crate) lpsz_class_name: *const u16,
    pub(crate) h_icon_sm: *mut c_void,
}

#[repr(C)]
pub(crate) struct PAINTSTRUCT {
    hdc: HDC,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[link(name = "user32")]
extern "system" {
    pub(crate) fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub(crate) fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: *mut c_void,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    pub(crate) fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub(crate) fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub(crate) fn UpdateWindow(hwnd: HWND);
    pub(crate) fn SetTimer(hwnd: HWND, id: usize, elapse: u32, timer_func: *mut c_void) -> usize;
    pub(crate) fn KillTimer(hwnd: HWND, id: usize) -> i32;
    pub(crate) fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    pub(crate) fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub(crate) fn TranslateMessage(msg: *const MSG) -> i32;
    pub(crate) fn DispatchMessageW(msg: *const MSG) -> isize;
    pub(crate) fn PostQuitMessage(code: i32);
    pub(crate) fn PostMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub(crate) fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub(crate) fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub(crate) fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub(crate) fn SetWindowRgn(hwnd: HWND, rgn: HRGN, redraw: i32) -> i32;
    pub(crate) fn SetWindowDisplayAffinity(hwnd: HWND, affinity: u32) -> i32;
    pub(crate) fn GetWindowDisplayAffinity(hwnd: HWND, affinity: *mut u32) -> i32;
    pub(crate) fn IsWindowVisible(hwnd: HWND) -> i32;
    pub(crate) fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub(crate) fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub(crate) fn LoadCursorW(instance: HINSTANCE, name: usize) -> HCURSOR;
    pub(crate) fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    pub(crate) fn ReleaseCapture() -> i32;
    pub(crate) fn SendMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub(crate) fn SystemParametersInfoW(action: u32, param: u32, ptr: *mut c_void, win_ini: u32) -> i32;
    pub(crate) fn SetProcessDPIAware() -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub(crate) fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub(crate) fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> *mut c_void;
    pub(crate) fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub(crate) fn DeleteObject(obj: HGDIOBJ) -> i32;
    pub(crate) fn DeleteDC(hdc: HDC) -> i32;
    pub(crate) fn BitBlt(dst: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> i32;
    pub(crate) fn CreateSolidBrush(color: u32) -> HBRUSH;
    pub(crate) fn CreatePen(style: i32, width: i32, color: u32) -> HPEN;
    pub(crate) fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    pub(crate) fn Ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub(crate) fn Rectangle(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub(crate) fn DrawTextW(hdc: HDC, text: *const u16, len: i32, rect: *mut RECT, format: u32) -> i32;
    pub(crate) fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub(crate) fn SetTextColor(hdc: HDC, color: u32) -> u32;
    pub(crate) fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> HFONT;
    pub(crate) fn GetStockObject(index: i32) -> HGDIOBJ;
    pub(crate) fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> HRGN;
}

#[link(name = "kernel32")]
extern "system" {
    pub(crate) fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}

pub(crate) const HWND_TOPMOST_CONST: HWND = -1isize as HWND;

pub(crate) fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
