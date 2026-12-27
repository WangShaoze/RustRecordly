use super::super::camera_preview;
use super::super::draw::{paint, DrawContext};
use super::super::ffi::*;
use super::super::view::{close_menu, hit_test, layout_for, menu, read_view, BarMode};
use super::actions;
use super::geometry::{hover_action, save_pos, scale_of};

pub(super) unsafe fn create_bar_window() -> HWND {
    let hinst = GetModuleHandleW(std::ptr::null());
    let class_name = wide("RecordlyNativeBar");
    let wc = WNDCLASSEXW {
        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0x0003, // CS_HREDRAW | CS_VREDRAW
        lpfn_wndproc: Some(wndproc),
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
    let title = wide("Recordly Bar");
    CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        100,
        100,
        400,
        52,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        hinst,
        std::ptr::null_mut(),
    )
}

pub(super) unsafe fn run_message_loop() {
    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_BAR_SHOW => {
            super::show_bar_window(hwnd);
            0
        }
        WM_BAR_HIDE => {
            super::hide_bar_window(hwnd);
            0
        }
        WM_REGION_BEGIN => {
            actions::start_region_selection(hwnd);
            0
        }
        WM_TIMER => {
            super::sync(hwnd);
            0
        }
        WM_PAINT => on_paint(hwnd),
        WM_MOUSEMOVE => {
            // 悬停高亮跟随真实光标位置，直接重绘（窗口很小，重绘成本可忽略）
            super::sync(hwnd);
            0
        }
        WM_SETCURSOR => on_set_cursor(hwnd),
        WM_LBUTTONDOWN => on_left_button_down(hwnd, lparam),
        WM_EXITSIZEMOVE => on_exit_size_move(hwnd),
        WM_DESTROY => {
            camera_preview::sync(None);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn on_paint(hwnd: HWND) -> isize {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let scale = scale_of(hwnd);
    let view = read_view();
    let layout = layout_for(view);
    let hover = hover_action(hwnd, &layout, scale);
    paint(DrawContext {
        target: hdc,
        layout: &layout,
        view,
        scale,
        hover,
    });
    EndPaint(hwnd, &ps);
    0
}

unsafe fn on_set_cursor(hwnd: HWND) -> isize {
    let scale = scale_of(hwnd);
    let layout = layout_for(read_view());
    let cursor = if hover_action(hwnd, &layout, scale).is_some() {
        LoadCursorW(std::ptr::null_mut(), IDC_HAND)
    } else {
        LoadCursorW(std::ptr::null_mut(), IDC_ARROW)
    };
    SetCursor(cursor);
    1
}

unsafe fn on_left_button_down(hwnd: HWND, lparam: isize) -> isize {
    let x = (lparam & 0xffff) as i16 as i32;
    let y = ((lparam >> 16) & 0xffff) as i16 as i32;
    let scale = scale_of(hwnd);
    let view = read_view();
    if matches!(view.mode, BarMode::Countdown(_)) {
        actions::cancel_countdown();
        return 0;
    }
    let layout = layout_for(view);
    match hit_test(&layout, x as f32 / scale, y as f32 / scale) {
        Some(action) => actions::trigger_action(hwnd, action),
        None => handle_blank_click(hwnd),
    }
    0
}

unsafe fn handle_blank_click(hwnd: HWND) {
    if menu().lock().unwrap().kind.is_some() {
        // 菜单展开时点击空白（含桌面其它位置）：收起菜单，不拖动窗口
        close_menu();
        ReleaseCapture();
        super::sync(hwnd);
    } else {
        // 空白处按住拖动窗口
        ReleaseCapture();
        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
    }
}

unsafe fn on_exit_size_move(hwnd: HWND) -> isize {
    // 拖动结束：记住胶囊位置（不是窗口左上角，菜单展开时窗口会更高）
    let mut rc = RECT::new(0, 0, 0, 0);
    GetWindowRect(hwnd, &mut rc);
    let scale = scale_of(hwnd);
    let layout = layout_for(read_view());
    let pill_top = rc.top + (layout.pill.y * scale).round() as i32;
    save_pos(rc.left, pill_top);
    super::sync(hwnd);
    0
}
