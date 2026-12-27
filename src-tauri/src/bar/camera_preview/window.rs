use super::super::ffi::*;
use super::super::view::config;
use super::placement::{apply_shape_region, finish_drag};
use super::{scale_of, FRAME, FRAME_BYTES, FRAME_H, FRAME_W, PREVIEW_HWND, WM_PREVIEW_HIDE};
use std::sync::atomic::Ordering;

const SRCCOPY: u32 = 0x00CC_0020;
const HALFTONE: i32 = 4;

pub(super) fn create() {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class_name = wide("RecordlyCameraPreview");
        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfn_wndproc: Some(preview_wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
        let title = wide("Recordly Camera Preview");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            FRAME_W,
            FRAME_H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            crate::boot_log("camera preview window create failed");
            return;
        }
        PREVIEW_HWND.store(hwnd as isize, Ordering::SeqCst);
    }
}

fn is_resize_corner(hwnd: HWND, x: i32, y: i32) -> bool {
    let mut rect = RECT::new(0, 0, 0, 0);
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return false;
    }
    let handle = (12.0 * scale_of(hwnd)).round() as i32;
    x >= rect.right - handle && x <= rect.right && y >= rect.bottom - handle && y <= rect.bottom
}

unsafe extern "system" fn preview_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_PREVIEW_HIDE => on_hide(hwnd),
        WM_CAMERA_FRAME => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_NCHITTEST => on_hit_test(hwnd, msg, wparam, lparam),
        WM_SETCURSOR => on_set_cursor(hwnd, msg, wparam, lparam),
        WM_SIZING => on_sizing(hwnd, lparam),
        WM_SIZE => on_size(hwnd),
        WM_PAINT => on_paint(hwnd),
        WM_LBUTTONDOWN => {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
            0
        }
        WM_EXITSIZEMOVE => {
            finish_drag(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn on_hide(hwnd: HWND) -> isize {
    ShowWindow(hwnd, SW_HIDE);
    SetWindowDisplayAffinity(hwnd, 0);
    0
}

unsafe fn on_hit_test(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    let x = (lparam & 0xffff) as i16 as i32;
    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
    if is_resize_corner(hwnd, x, y) {
        HTBOTTOMRIGHT
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe fn on_set_cursor(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    let mut point = POINT::new(0, 0);
    GetCursorPos(&mut point);
    if is_resize_corner(hwnd, point.x, point.y) {
        SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZENWSE));
        1
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe fn on_sizing(hwnd: HWND, lparam: isize) -> isize {
    let rect = &mut *(lparam as *mut RECT);
    let cfg = config().lock().unwrap().clone();
    let base_w = if cfg.camera_shape == "circle" {
        FRAME_H
    } else {
        FRAME_W
    };
    let dpi = scale_of(hwnd);
    let min_w = (base_w as f32 * dpi * 0.6).round() as i32;
    let max_w = (base_w as f32 * dpi * 1.8).round() as i32;
    let width = rect.width().clamp(min_w, max_w);
    let height = (width as i64 * FRAME_H as i64 / base_w as i64) as i32;
    rect.right = rect.left + width;
    rect.bottom = rect.top + height;
    1
}

unsafe fn on_size(hwnd: HWND) -> isize {
    let mut rect = RECT::new(0, 0, 0, 0);
    GetClientRect(hwnd, &mut rect);
    let shape = config().lock().unwrap().camera_shape.clone();
    apply_shape_region(hwnd, &shape, rect.width(), rect.height());
    InvalidateRect(hwnd, std::ptr::null(), 0);
    0
}

unsafe fn on_paint(hwnd: HWND) -> isize {
    let mut paint: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut paint);
    let mut rect = RECT::new(0, 0, FRAME_W, FRAME_H);
    GetWindowRect(hwnd, &mut rect);
    let frame = FRAME.lock().unwrap();
    if frame.len() == FRAME_BYTES {
        paint_frame(hdc, &rect, &frame);
    } else {
        paint_placeholder(hdc, &rect);
    }
    EndPaint(hwnd, &paint);
    0
}

unsafe fn paint_frame(hdc: HDC, rect: &RECT, frame: &[u8]) {
    let info = frame_bitmap_info();
    let circle = config().lock().unwrap().camera_shape == "circle";
    let (src_x, src_w) = if circle {
        ((FRAME_W - FRAME_H) / 2, FRAME_H)
    } else {
        (0, FRAME_W)
    };
    SetStretchBltMode(hdc, HALFTONE);
    StretchDIBits(
        hdc,
        0,
        0,
        rect.width(),
        rect.height(),
        src_x,
        0,
        src_w,
        FRAME_H,
        frame.as_ptr() as *const std::ffi::c_void,
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}

fn frame_bitmap_info() -> BITMAPINFO {
    BITMAPINFO {
        header: BITMAPINFOHEADER {
            bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: FRAME_W,
            bi_height: -FRAME_H,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: FRAME_BYTES as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [0],
    }
}

unsafe fn paint_placeholder(hdc: HDC, rect: &RECT) {
    let client = RECT::new(0, 0, rect.width(), rect.height());
    let brush = CreateSolidBrush(0x0018_202C);
    FillRect(hdc, &client, brush);
    DeleteObject(brush);
}
