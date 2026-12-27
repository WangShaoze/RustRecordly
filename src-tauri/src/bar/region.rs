// ---------------- 区域录制：全屏选区覆盖层 ----------------
//
// 对齐原版 Recordly：在悬浮条「录制源」里选择「区域…」后，整个虚拟桌面变暗，
// 用户拖拽框选一块矩形，松开鼠标即记录该区域（物理像素），随后按该区域采集。
//
// 三层窗口（全部属于悬浮条的消息线程，因此共享同一个消息循环）：
//   * mask：整块虚拟桌面，`WS_EX_LAYERED` + 全局 alpha 做半透明黑色遮罩，
//           再用 `SetWindowRgn(全屏 - 选区)` 把选区挖空，选区内保持原亮度；
//   * sel ：贴合选区的 2px 实心边框（外框 - 内框）；
//   * hint：选区下方/内部的尺寸标签（"1280 × 720"）。
//
// 鼠标用 `SetCapture(mask)` 抓住，即使指针进入被挖空的选区内部也能持续收到
// 拖动消息；右键或过小的选区视为取消。

use super::ffi::*;
use super::view::{config, APP_HANDLE};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

static MASK_HWND: AtomicIsize = AtomicIsize::new(0);
static SEL_HWND: AtomicIsize = AtomicIsize::new(0);
static HINT_HWND: AtomicIsize = AtomicIsize::new(0);

/// 遮罩不透明度（0-255）：比原版稍轻，保证选区内外的桌面细节都看得清
const MASK_ALPHA: u8 = 112;
const BORDER_W: i32 = 2;
/// 有效选区的最小尺寸，再小视为误触
const MIN_REGION: i32 = 48;

struct SelectState {
    active: bool,
    dragging: bool,
    origin: (i32, i32),
    current: (i32, i32),
}

static STATE: OnceLock<Mutex<SelectState>> = OnceLock::new();

fn state() -> &'static Mutex<SelectState> {
    STATE.get_or_init(|| {
        Mutex::new(SelectState {
            active: false,
            dragging: false,
            origin: (0, 0),
            current: (0, 0),
        })
    })
}

/// 虚拟桌面（多屏并集）的物理像素矩形
fn virtual_rect() -> RECT {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        RECT::new(x, y, x + w, y + h)
    }
}

fn cursor_screen() -> (i32, i32) {
    let mut pt = POINT::new(0, 0);
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

/// 归一化拖拽矩形（支持从右下往左上拖）
fn drag_rect(state: &SelectState) -> (i32, i32, i32, i32) {
    let x0 = state.origin.0.min(state.current.0);
    let y0 = state.origin.1.min(state.current.1);
    let x1 = state.origin.0.max(state.current.0);
    let y1 = state.origin.1.max(state.current.1);
    (x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

/// 在悬浮条消息线程内创建三个覆盖层窗口（初始隐藏）。
pub(super) fn create() {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("RecordlyRegionMask");
        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfn_wndproc: Some(mask_wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_CROSS),
            hbr_background: CreateSolidBrush(0x0000_0000),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let sel_class = wide("RecordlyRegionSel");
        let swc = WNDCLASSEXW {
            lpsz_class_name: sel_class.as_ptr(),
            lpfn_wndproc: Some(sel_wndproc),
            // 选区边框：亮蓝色（COLORREF = 0x00BBGGRR）
            hbr_background: CreateSolidBrush(0x00F6_823B),
            ..wc
        };
        RegisterClassExW(&swc);

        let hint_class = wide("RecordlyRegionHint");
        let hwc = WNDCLASSEXW {
            lpsz_class_name: hint_class.as_ptr(),
            lpfn_wndproc: Some(hint_wndproc),
            // 尺寸标签：深灰蓝底色
            hbr_background: CreateSolidBrush(0x0028_1C16),
            ..wc
        };
        RegisterClassExW(&hwc);

        let v = virtual_rect();
        let mask = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("Recordly Region Mask").as_ptr(),
            WS_POPUP,
            v.left,
            v.top,
            v.width(),
            v.height(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        let sel = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            sel_class.as_ptr(),
            wide("Recordly Region Border").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        let hint = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            hint_class.as_ptr(),
            wide("Recordly Region Size").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        if mask.is_null() || sel.is_null() || hint.is_null() {
            crate::boot_log("region overlay window create failed");
            return;
        }
        SetLayeredWindowAttributes(mask, 0, MASK_ALPHA, LWA_ALPHA);
        MASK_HWND.store(mask as isize, Ordering::SeqCst);
        SEL_HWND.store(sel as isize, Ordering::SeqCst);
        HINT_HWND.store(hint as isize, Ordering::SeqCst);
    }
}

/// 开始一次区域选择（由「录制源」菜单触发）
pub(super) fn begin() {
    let (mask, sel, hint) = (
        MASK_HWND.load(Ordering::SeqCst) as HWND,
        SEL_HWND.load(Ordering::SeqCst) as HWND,
        HINT_HWND.load(Ordering::SeqCst) as HWND,
    );
    if mask.is_null() {
        return;
    }
    {
        let mut s = state().lock().unwrap();
        s.active = true;
        s.dragging = false;
        s.origin = (0, 0);
        s.current = (0, 0);
    }
    let v = virtual_rect();
    unsafe {
        ShowWindow(sel, SW_HIDE);
        ShowWindow(hint, SW_HIDE);
        SetLayeredWindowAttributes(mask, 0, MASK_ALPHA, LWA_ALPHA);
        SetWindowPos(
            mask,
            HWND_TOPMOST_CONST,
            v.left,
            v.top,
            v.width(),
            v.height(),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let full = CreateRectRgn(v.left, v.top, v.right, v.bottom);
        SetWindowRgn(mask, full, 1);
        SetCapture(mask);
    }
    crate::boot_log("region selection started");
}

fn end_overlay() {
    let (mask, sel, hint) = (
        MASK_HWND.load(Ordering::SeqCst) as HWND,
        SEL_HWND.load(Ordering::SeqCst) as HWND,
        HINT_HWND.load(Ordering::SeqCst) as HWND,
    );
    {
        let mut s = state().lock().unwrap();
        s.active = false;
        s.dragging = false;
    }
    unsafe {
        ReleaseCapture();
        if !hint.is_null() {
            ShowWindow(hint, SW_HIDE);
        }
        if !sel.is_null() {
            ShowWindow(sel, SW_HIDE);
        }
        if !mask.is_null() {
            ShowWindow(mask, SW_HIDE);
        }
    }
}

/// 把拖拽矩形同步到遮罩镂空 / 边框 / 尺寸标签
fn update_overlay(x: i32, y: i32, w: i32, h: i32) {
    let (mask, sel, hint) = (
        MASK_HWND.load(Ordering::SeqCst) as HWND,
        SEL_HWND.load(Ordering::SeqCst) as HWND,
        HINT_HWND.load(Ordering::SeqCst) as HWND,
    );
    unsafe {
        if w < 1 || h < 1 {
            if !sel.is_null() {
                ShowWindow(sel, SW_HIDE);
            }
            if !hint.is_null() {
                ShowWindow(hint, SW_HIDE);
            }
            return;
        }
        // 遮罩：整块虚拟桌面减去选区
        let v = virtual_rect();
        let full = CreateRectRgn(v.left, v.top, v.right, v.bottom);
        let hole = CreateRectRgn(x, y, x + w, y + h);
        let diff = CreateRectRgn(0, 0, 1, 1);
        CombineRgn(diff, full, hole, RGN_DIFF);
        SetWindowRgn(mask, diff, 1);
        DeleteObject(full);
        DeleteObject(hole);

        // 边框：窗口铺满选区，区域只保留外圈 BORDER_W 像素
        SetWindowPos(
            sel,
            HWND_TOPMOST_CONST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let outer = CreateRectRgn(0, 0, w, h);
        let inner = CreateRectRgn(BORDER_W, BORDER_W, (w - BORDER_W).max(1), (h - BORDER_W).max(1));
        let ring = CreateRectRgn(0, 0, 1, 1);
        CombineRgn(ring, outer, inner, RGN_DIFF);
        SetWindowRgn(sel, ring, 1);
        DeleteObject(outer);
        DeleteObject(inner);
        InvalidateRect(sel, std::ptr::null(), 0);

        // 尺寸标签：优先贴在选区下方，放不下就放到选区内部底端
        let label = wide(&format!("{w} × {h}"));
        SetWindowTextW(hint, label.as_ptr());
        let label_w = (label.len() as i32 - 1) * 9 + 22;
        let label_h = 30;
        let vv = virtual_rect();
        let hx = (x + w - label_w).max(x);
        let mut hy = y + h + 8;
        if hy + label_h > vv.bottom {
            hy = (y + h - label_h - 8).max(y);
        }
        SetWindowPos(
            hint,
            HWND_TOPMOST_CONST,
            hx,
            hy,
            label_w,
            label_h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(hint, std::ptr::null(), 0);
    }
}

/// 结束选择：有效则写回录制源，否则视为取消，最后恢复悬浮条
fn finish_selection(apply: bool) {
    let rect = {
        let s = state().lock().unwrap();
        drag_rect(&s)
    };
    end_overlay();
    let (x, y, w, h) = rect;
    if apply && w >= MIN_REGION && h >= MIN_REGION {
        {
            let mut cfg = config().lock().unwrap();
            cfg.region = Some((x, y, w as u32, h as u32));
            cfg.window = None;
            cfg.source_touched = true;
            cfg.source_label = format!("区域 {w} × {h}");
        }
        crate::boot_log(&format!("region selected: {w}x{h} at ({x},{y})"));
        if let Some(app) = APP_HANDLE.get() {
            super::window::emit_settings(app);
        }
    } else {
        crate::boot_log("region selection cancelled");
    }
    super::window::restore_after_region();
}

unsafe extern "system" fn mask_wndproc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_LBUTTONDOWN => {
            let pt = cursor_screen();
            let mut s = state().lock().unwrap();
            s.dragging = true;
            s.origin = pt;
            s.current = pt;
            drop(s);
            0
        }
        WM_MOUSEMOVE => {
            let origin = {
                let s = state().lock().unwrap();
                if !s.dragging {
                    return 0;
                }
                s.origin
            };
            let cur = cursor_screen();
            {
                let mut s = state().lock().unwrap();
                s.current = cur;
            }
            let x0 = origin.0.min(cur.0);
            let y0 = origin.1.min(cur.1);
            update_overlay(x0, y0, (origin.0 - cur.0).abs(), (origin.1 - cur.1).abs());
            0
        }
        WM_LBUTTONUP => {
            let dragging = state().lock().unwrap().dragging;
            if dragging {
                finish_selection(true);
            }
            0
        }
        WM_RBUTTONUP => {
            finish_selection(false);
            0
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_CROSS));
            1
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn sel_wndproc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_PAINT => {
            // 区域已经把窗口裁成边框，这里只需要把背景刷出来
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::new(0, 0, 0, 0);
            GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(0x00F6_823B);
            FillRect(hdc, &rc, brush);
            DeleteObject(brush);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn hint_wndproc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::new(0, 0, 0, 0);
            GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(0x0028_1C16);
            FillRect(hdc, &rc, brush);
            DeleteObject(brush);
            let len = GetWindowTextLengthW(hwnd).max(1);
            let mut buf = vec![0u16; (len + 1) as usize];
            let written = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1).max(0) as usize;
            SetBkMode(hdc, TRANSPARENT_BK);
            SetTextColor(hdc, 0x00FF_FFFF);
            let font = CreateFontW(
                -15,
                0,
                0,
                0,
                FW_SEMIBOLD,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide("Segoe UI").as_ptr(),
            );
            let old = SelectObject(hdc, font);
            TextOutW(hdc, 11, 6, buf.as_ptr(), written as i32);
            SelectObject(hdc, old);
            DeleteObject(font);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
