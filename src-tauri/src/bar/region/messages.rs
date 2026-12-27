use super::super::ffi::*;
use super::{cursor_screen, finish_selection, overlay, state};

pub(super) unsafe extern "system" fn mask_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_LBUTTONDOWN => {
            start_drag();
            0
        }
        WM_MOUSEMOVE => {
            drag_to_cursor();
            0
        }
        WM_LBUTTONUP => {
            end_drag();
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
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn start_drag() {
    let point = cursor_screen();
    let mut state = state().lock().unwrap();
    state.dragging = true;
    state.origin = point;
    state.current = point;
}

fn drag_to_cursor() {
    let origin = {
        let state = state().lock().unwrap();
        if !state.dragging {
            return;
        }
        state.origin
    };
    let current = cursor_screen();
    {
        let mut state = state().lock().unwrap();
        state.current = current;
    }
    let x = origin.0.min(current.0);
    let y = origin.1.min(current.1);
    overlay::update(
        x,
        y,
        (origin.0 - current.0).abs(),
        (origin.1 - current.1).abs(),
    );
}

fn end_drag() {
    let dragging = state().lock().unwrap().dragging;
    if dragging {
        finish_selection(true);
    }
}

pub(super) unsafe extern "system" fn sel_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_PAINT => {
            paint_selection(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// 窗口区域已经裁成边框，只需刷出边框背景。
unsafe fn paint_selection(hwnd: HWND) {
    let mut paint: PAINTSTRUCT = std::mem::zeroed();
    let context = BeginPaint(hwnd, &mut paint);
    let mut rect = RECT::new(0, 0, 0, 0);
    GetClientRect(hwnd, &mut rect);
    let brush = CreateSolidBrush(0x00F6_823B);
    FillRect(context, &rect, brush);
    DeleteObject(brush);
    EndPaint(hwnd, &paint);
}

pub(super) unsafe extern "system" fn hint_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_PAINT => {
            paint_hint(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

unsafe fn paint_hint(hwnd: HWND) {
    let mut paint: PAINTSTRUCT = std::mem::zeroed();
    let context = BeginPaint(hwnd, &mut paint);
    let mut rect = RECT::new(0, 0, 0, 0);
    GetClientRect(hwnd, &mut rect);
    let brush = CreateSolidBrush(0x0028_1C16);
    FillRect(context, &rect, brush);
    DeleteObject(brush);
    let length = GetWindowTextLengthW(hwnd).max(1);
    let mut buffer = vec![0u16; (length + 1) as usize];
    let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), length + 1).max(0) as usize;
    SetBkMode(context, TRANSPARENT_BK);
    SetTextColor(context, 0x00FF_FFFF);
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
    let old_font = SelectObject(context, font);
    TextOutW(context, 11, 6, buffer.as_ptr(), written as i32);
    SelectObject(context, old_font);
    DeleteObject(font);
    EndPaint(hwnd, &paint);
}
