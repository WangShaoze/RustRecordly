// ---------------- Win32 / GDI+ FFI 与常量 ----------------
//
// 这里只声明悬浮条实际用到的 API：
//   * user32：原生窗口、分层窗口（UpdateLayeredWindow）、捕获排除
//   * gdi32：32 位 DIB 画布
//   * gdiplus：抗锯齿圆角、投影、矢量图标、文本
//
// 类型和结构体沿用 Win32 官方名称，确保 FFI 声明可与平台文档直接对照。
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub(crate) type HWND = *mut c_void;
pub(crate) type HINSTANCE = *mut c_void;
pub(crate) type HDC = *mut c_void;
pub(crate) type HGDIOBJ = *mut c_void;
pub(crate) type HCURSOR = *mut c_void;
pub(crate) type HBITMAP = *mut c_void;
pub(crate) type HANDLE = *mut c_void;
/// GDI+ 对象指针（Graphics / Brush / Pen / Path / Font 等统一按不透明指针处理）
pub(crate) type GP = *mut c_void;
pub(crate) type GpGraphics = GP;
pub(crate) type GpBrush = GP;
pub(crate) type GpPen = GP;
pub(crate) type GpPath = GP;
pub(crate) type GpFont = GP;
pub(crate) type GpFontFamily = GP;
pub(crate) type GpStringFormat = GP;

pub(crate) const WS_POPUP: u32 = 0x8000_0000;
pub(crate) const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub(crate) const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub(crate) const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub(crate) const WS_EX_LAYERED: u32 = 0x0008_0000;
pub(crate) const SW_SHOWNOACTIVATE: i32 = 4;
pub(crate) const SW_HIDE: i32 = 0;
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_SIZE: u32 = 0x0005;
pub(crate) const WM_PAINT: u32 = 0x000F;
pub(crate) const WM_NCHITTEST: u32 = 0x0084;
pub(crate) const WM_MOUSEMOVE: u32 = 0x0200;
pub(crate) const WM_LBUTTONDOWN: u32 = 0x0201;
pub(crate) const WM_LBUTTONUP: u32 = 0x0202;
pub(crate) const WM_RBUTTONUP: u32 = 0x0205;
pub(crate) const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub(crate) const WM_SETCURSOR: u32 = 0x0020;
pub(crate) const WM_TIMER: u32 = 0x0113;
pub(crate) const WM_SIZING: u32 = 0x0214;
pub(crate) const WM_EXITSIZEMOVE: u32 = 0x0232;
pub(crate) const WM_APP: u32 = 0x8000;
pub(crate) const WM_BAR_SHOW: u32 = WM_APP + 1;
pub(crate) const WM_BAR_HIDE: u32 = WM_APP + 2;
pub(crate) const WM_CAMERA_FRAME: u32 = WM_APP + 3;
/// 由任意线程请求进入区域选择（begin 必须在悬浮条消息线程执行）
pub(crate) const WM_REGION_BEGIN: u32 = WM_APP + 5;
pub(crate) const HTCAPTION: usize = 2;
pub(crate) const HTBOTTOMRIGHT: isize = 17;
pub(crate) const SWP_NOACTIVATE: u32 = 0x0010;
pub(crate) const SWP_SHOWWINDOW: u32 = 0x0040;
pub(crate) const IDC_ARROW: usize = 32512;
pub(crate) const IDC_HAND: usize = 32649;
pub(crate) const IDC_SIZENWSE: usize = 32642;
pub(crate) const IDC_CROSS: usize = 32515;
pub(crate) const SPI_GETWORKAREA: u32 = 0x0030;
/// 虚拟桌面（多屏并集）尺寸查询
pub(crate) const SM_XVIRTUALSCREEN: i32 = 76;
pub(crate) const SM_YVIRTUALSCREEN: i32 = 77;
pub(crate) const SM_CXVIRTUALSCREEN: i32 = 78;
pub(crate) const SM_CYVIRTUALSCREEN: i32 = 79;
pub(crate) const LWA_ALPHA: u32 = 0x0000_0002;
pub(crate) const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
/// 区域布尔运算（CombineRgn）
pub(crate) const RGN_OR: i32 = 2;
pub(crate) const RGN_DIFF: i32 = 4;
/// GDI 透明背景文字
pub(crate) const TRANSPARENT_BK: i32 = 1;
pub(crate) const FW_SEMIBOLD: i32 = 600;

// ---------- DIB 画布 ----------
pub(crate) const DIB_RGB_COLORS: u32 = 0;
pub(crate) const BI_RGB: u32 = 0;

// ---------- GDI+ 常量 ----------
pub(crate) const SMOOTHING_MODE_ANTIALIAS: i32 = 4;
pub(crate) const TEXT_RENDERING_ANTIALIAS: i32 = 4;
pub(crate) const PIXEL_OFFSET_HIGH_QUALITY: i32 = 2;
pub(crate) const UNIT_PIXEL: i32 = 2;
pub(crate) const FILL_MODE_WINDING: i32 = 1;
pub(crate) const LINE_CAP_ROUND: i32 = 2;
pub(crate) const LINE_JOIN_ROUND: i32 = 2;
pub(crate) const STRING_ALIGN_CENTER: i32 = 1;
pub(crate) const STRING_ALIGN_NEAR: i32 = 0;
pub(crate) const STRING_TRIMMING_ELLIPSIS_CHAR: i32 = 3;
pub(crate) const FONT_STYLE_REGULAR: i32 = 0;
pub(crate) const FONT_STYLE_BOLD: i32 = 1;

#[repr(C)]
pub(crate) struct RECT {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}
impl RECT {
    pub(crate) const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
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
    pub(crate) x: i32,
    pub(crate) y: i32,
}
impl POINT {
    pub(crate) const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[repr(C)]
pub(crate) struct BITMAPINFOHEADER {
    pub(crate) bi_size: u32,
    pub(crate) bi_width: i32,
    pub(crate) bi_height: i32,
    pub(crate) bi_planes: u16,
    pub(crate) bi_bit_count: u16,
    pub(crate) bi_compression: u32,
    pub(crate) bi_size_image: u32,
    pub(crate) bi_x_pels_per_meter: i32,
    pub(crate) bi_y_pels_per_meter: i32,
    pub(crate) bi_clr_used: u32,
    pub(crate) bi_clr_important: u32,
}

#[repr(C)]
pub(crate) struct BITMAPINFO {
    pub(crate) header: BITMAPINFOHEADER,
    pub(crate) colors: [u32; 1],
}

#[repr(C)]
pub(crate) struct GDIP_STARTUP_INPUT {
    pub(crate) version: u32,
    pub(crate) callback: *mut c_void,
    pub(crate) suppress_background_thread: i32,
    pub(crate) suppress_external_codecs: i32,
}

#[repr(C)]
pub(crate) struct GDIP_RECTF {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}
impl GDIP_RECTF {
    pub(crate) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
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

#[derive(Clone, Copy)]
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
    pub(crate) hbr_background: HGDIOBJ,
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
    pub(crate) fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub(crate) fn TranslateMessage(msg: *const MSG) -> i32;
    pub(crate) fn DispatchMessageW(msg: *const MSG) -> isize;
    pub(crate) fn PostQuitMessage(code: i32);
    pub(crate) fn PostMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub(crate) fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub(crate) fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub(crate) fn SetWindowDisplayAffinity(hwnd: HWND, affinity: u32) -> i32;
    pub(crate) fn GetWindowDisplayAffinity(hwnd: HWND, affinity: *mut u32) -> i32;
    pub(crate) fn IsWindowVisible(hwnd: HWND) -> i32;
    pub(crate) fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: i32) -> i32;
    pub(crate) fn SetWindowRgn(hwnd: HWND, rgn: HANDLE, redraw: i32) -> i32;
    pub(crate) fn SetWindowPos(
        hwnd: HWND,
        after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub(crate) fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub(crate) fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> i32;
    pub(crate) fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub(crate) fn LoadCursorW(instance: HINSTANCE, name: usize) -> HCURSOR;
    pub(crate) fn SetCursor(cursor: HCURSOR) -> HCURSOR;
    pub(crate) fn ReleaseCapture() -> i32;
    pub(crate) fn SendMessageW(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub(crate) fn SystemParametersInfoW(
        action: u32,
        param: u32,
        ptr: *mut c_void,
        win_ini: u32,
    ) -> i32;
    pub(crate) fn SetProcessDPIAware() -> i32;
    pub(crate) fn GetCursorPos(point: *mut POINT) -> i32;
    pub(crate) fn ScreenToClient(hwnd: HWND, point: *mut POINT) -> i32;
    pub(crate) fn EnumWindows(
        callback: Option<unsafe extern "system" fn(HWND, isize) -> i32>,
        lparam: isize,
    ) -> i32;
    pub(crate) fn IsIconic(hwnd: HWND) -> i32;
    pub(crate) fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub(crate) fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    pub(crate) fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub(crate) fn SetCapture(hwnd: HWND) -> HWND;
    pub(crate) fn FillRect(hdc: HDC, rect: *const RECT, brush: HGDIOBJ) -> i32;
    pub(crate) fn SetLayeredWindowAttributes(hwnd: HWND, key: u32, alpha: u8, flags: u32) -> i32;
    pub(crate) fn GetSystemMetrics(index: i32) -> i32;
    pub(crate) fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub(crate) fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub(crate) fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub(crate) fn DeleteObject(obj: HGDIOBJ) -> i32;
    pub(crate) fn DeleteDC(hdc: HDC) -> i32;
    pub(crate) fn BitBlt(
        dst: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: HDC,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    pub(crate) fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> HANDLE;
    pub(crate) fn CreateEllipticRgn(l: i32, t: i32, r: i32, b: i32) -> HANDLE;
    pub(crate) fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> HANDLE;
    pub(crate) fn CombineRgn(dst: HANDLE, src1: HANDLE, src2: HANDLE, mode: i32) -> i32;
    pub(crate) fn CreateDIBSection(
        hdc: HDC,
        info: *const BITMAPINFO,
        usage: u32,
        bits: *mut *mut c_void,
        section: HANDLE,
        offset: u32,
    ) -> HBITMAP;
    pub(crate) fn SetStretchBltMode(hdc: HDC, mode: i32) -> i32;
    pub(crate) fn StretchDIBits(
        hdc: HDC,
        x_dest: i32,
        y_dest: i32,
        dest_width: i32,
        dest_height: i32,
        x_src: i32,
        y_src: i32,
        src_width: i32,
        src_height: i32,
        bits: *const c_void,
        info: *const BITMAPINFO,
        usage: u32,
        rop: u32,
    ) -> i32;
    pub(crate) fn CreateSolidBrush(color: u32) -> HGDIOBJ;
    pub(crate) fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub(crate) fn SetTextColor(hdc: HDC, color: u32) -> u32;
    pub(crate) fn TextOutW(hdc: HDC, x: i32, y: i32, text: *const u16, len: i32) -> i32;
    pub(crate) fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face_name: *const u16,
    ) -> HGDIOBJ;
}

#[link(name = "gdiplus")]
extern "system" {
    pub(crate) fn GdiplusStartup(
        token: *mut usize,
        input: *const GDIP_STARTUP_INPUT,
        output: *mut c_void,
    ) -> i32;
    pub(crate) fn GdiplusShutdown(token: usize);
    pub(crate) fn GdipCreateFromHDC(hdc: HDC, graphics: *mut GpGraphics) -> i32;
    pub(crate) fn GdipDeleteGraphics(graphics: GpGraphics) -> i32;
    pub(crate) fn GdipGraphicsClear(graphics: GpGraphics, color: u32) -> i32;
    pub(crate) fn GdipSetSmoothingMode(graphics: GpGraphics, mode: i32) -> i32;
    pub(crate) fn GdipSetTextRenderingHint(graphics: GpGraphics, hint: i32) -> i32;
    pub(crate) fn GdipSetPixelOffsetMode(graphics: GpGraphics, mode: i32) -> i32;
    pub(crate) fn GdipCreateSolidFill(color: u32, brush: *mut GpBrush) -> i32;
    pub(crate) fn GdipDeleteBrush(brush: GpBrush) -> i32;
    pub(crate) fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut GpPen) -> i32;
    pub(crate) fn GdipDeletePen(pen: GpPen) -> i32;
    pub(crate) fn GdipSetPenStartCap(pen: GpPen, cap: i32) -> i32;
    pub(crate) fn GdipSetPenEndCap(pen: GpPen, cap: i32) -> i32;
    pub(crate) fn GdipSetPenLineJoin(pen: GpPen, join: i32) -> i32;
    pub(crate) fn GdipCreatePath(fill_mode: i32, path: *mut GpPath) -> i32;
    pub(crate) fn GdipDeletePath(path: GpPath) -> i32;
    pub(crate) fn GdipAddPathArc(
        path: GpPath,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        start: f32,
        sweep: f32,
    ) -> i32;
    pub(crate) fn GdipAddPathLine(path: GpPath, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    pub(crate) fn GdipClosePathFigure(path: GpPath) -> i32;
    pub(crate) fn GdipFillPath(graphics: GpGraphics, brush: GpBrush, path: GpPath) -> i32;
    pub(crate) fn GdipDrawPath(graphics: GpGraphics, pen: GpPen, path: GpPath) -> i32;
    pub(crate) fn GdipDrawLine(
        graphics: GpGraphics,
        pen: GpPen,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    ) -> i32;
    pub(crate) fn GdipDrawArc(
        graphics: GpGraphics,
        pen: GpPen,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        start: f32,
        sweep: f32,
    ) -> i32;
    pub(crate) fn GdipCreateFontFamilyFromName(
        name: *const u16,
        collection: *mut c_void,
        family: *mut GpFontFamily,
    ) -> i32;
    pub(crate) fn GdipDeleteFontFamily(family: GpFontFamily) -> i32;
    pub(crate) fn GdipCreateFont(
        family: GpFontFamily,
        em_size: f32,
        style: i32,
        unit: i32,
        font: *mut GpFont,
    ) -> i32;
    pub(crate) fn GdipDeleteFont(font: GpFont) -> i32;
    pub(crate) fn GdipCreateStringFormat(
        attributes: i32,
        language: u16,
        format: *mut GpStringFormat,
    ) -> i32;
    pub(crate) fn GdipDeleteStringFormat(format: GpStringFormat) -> i32;
    pub(crate) fn GdipSetStringFormatAlign(format: GpStringFormat, align: i32) -> i32;
    pub(crate) fn GdipSetStringFormatLineAlign(format: GpStringFormat, align: i32) -> i32;
    pub(crate) fn GdipSetStringFormatTrimming(format: GpStringFormat, trimming: i32) -> i32;
    pub(crate) fn GdipDrawString(
        graphics: GpGraphics,
        string: *const u16,
        length: i32,
        font: GpFont,
        layout: *const GDIP_RECTF,
        format: GpStringFormat,
        brush: GpBrush,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub(crate) fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    pub(crate) fn GetCurrentProcessId() -> u32;
}

pub(crate) const HWND_TOPMOST_CONST: HWND = -1isize as HWND;

/// 带透明度的 GDI+ 颜色（0xAARRGGBB）
pub(crate) fn argb_a(a: u32, r: u32, g: u32, b: u32) -> u32 {
    (a << 24) | (r << 16) | (g << 8) | b
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
