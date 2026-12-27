use super::super::ffi::*;
use super::{state, virtual_rect, BORDER_W, HINT_HWND, MASK_ALPHA, MASK_HWND, SEL_HWND};
use std::sync::atomic::Ordering;

#[derive(Clone, Copy)]
struct SelectionRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

pub(super) fn begin() {
    let (mask, selection, hint) = overlay_windows();
    if mask.is_null() {
        return;
    }
    reset_state();
    let desktop = virtual_rect();
    unsafe {
        ShowWindow(selection, SW_HIDE);
        ShowWindow(hint, SW_HIDE);
        SetLayeredWindowAttributes(mask, 0, MASK_ALPHA, LWA_ALPHA);
        SetWindowPos(
            mask,
            HWND_TOPMOST_CONST,
            desktop.left,
            desktop.top,
            desktop.width(),
            desktop.height(),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let full = CreateRectRgn(desktop.left, desktop.top, desktop.right, desktop.bottom);
        SetWindowRgn(mask, full, 1);
        SetCapture(mask);
    }
    crate::boot_log("region selection started");
}

fn overlay_windows() -> (HWND, HWND, HWND) {
    (
        MASK_HWND.load(Ordering::SeqCst) as HWND,
        SEL_HWND.load(Ordering::SeqCst) as HWND,
        HINT_HWND.load(Ordering::SeqCst) as HWND,
    )
}

fn reset_state() {
    let mut state = state().lock().unwrap();
    state.active = true;
    state.dragging = false;
    state.origin = (0, 0);
    state.current = (0, 0);
}

pub(super) fn end() {
    let (mask, selection, hint) = overlay_windows();
    {
        let mut state = state().lock().unwrap();
        state.active = false;
        state.dragging = false;
    }
    unsafe {
        ReleaseCapture();
        if !hint.is_null() {
            ShowWindow(hint, SW_HIDE);
        }
        if !selection.is_null() {
            ShowWindow(selection, SW_HIDE);
        }
        if !mask.is_null() {
            ShowWindow(mask, SW_HIDE);
        }
    }
}

/// 把拖拽矩形同步到遮罩镂空、边框和尺寸标签。
pub(super) fn update(x: i32, y: i32, width: i32, height: i32) {
    let (mask, selection, hint) = overlay_windows();
    let rect = SelectionRect {
        x,
        y,
        width,
        height,
    };
    if width < 1 || height < 1 {
        hide_selection(selection, hint);
        return;
    }
    unsafe {
        cut_mask(mask, rect);
        place_border(selection, rect);
        place_hint(hint, rect);
    }
}

fn hide_selection(selection: HWND, hint: HWND) {
    unsafe {
        if !selection.is_null() {
            ShowWindow(selection, SW_HIDE);
        }
        if !hint.is_null() {
            ShowWindow(hint, SW_HIDE);
        }
    }
}

/// 遮罩区域为整块虚拟桌面减去选区。
unsafe fn cut_mask(mask: HWND, rect: SelectionRect) {
    let desktop = virtual_rect();
    let full = CreateRectRgn(desktop.left, desktop.top, desktop.right, desktop.bottom);
    let hole = CreateRectRgn(rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    let difference = CreateRectRgn(0, 0, 1, 1);
    CombineRgn(difference, full, hole, RGN_DIFF);
    SetWindowRgn(mask, difference, 1);
    DeleteObject(full);
    DeleteObject(hole);
}

/// 边框窗口铺满选区，窗口区域只保留外圈 BORDER_W 像素。
unsafe fn place_border(selection: HWND, rect: SelectionRect) {
    SetWindowPos(
        selection,
        HWND_TOPMOST_CONST,
        rect.x,
        rect.y,
        rect.width,
        rect.height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    let outer = CreateRectRgn(0, 0, rect.width, rect.height);
    let inner = CreateRectRgn(
        BORDER_W,
        BORDER_W,
        (rect.width - BORDER_W).max(1),
        (rect.height - BORDER_W).max(1),
    );
    let ring = CreateRectRgn(0, 0, 1, 1);
    CombineRgn(ring, outer, inner, RGN_DIFF);
    SetWindowRgn(selection, ring, 1);
    DeleteObject(outer);
    DeleteObject(inner);
    InvalidateRect(selection, std::ptr::null(), 0);
}

/// 尺寸标签优先贴在选区下方，放不下就放到选区内部底端。
unsafe fn place_hint(hint: HWND, rect: SelectionRect) {
    let label = wide(&format!("{} × {}", rect.width, rect.height));
    SetWindowTextW(hint, label.as_ptr());
    let label_width = (label.len() as i32 - 1) * 9 + 22;
    let label_height = 30;
    let desktop = virtual_rect();
    let x = (rect.x + rect.width - label_width).max(rect.x);
    let mut y = rect.y + rect.height + 8;
    if y + label_height > desktop.bottom {
        y = (rect.y + rect.height - label_height - 8).max(rect.y);
    }
    SetWindowPos(
        hint,
        HWND_TOPMOST_CONST,
        x,
        y,
        label_width,
        label_height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(hint, std::ptr::null(), 0);
}
