// ---------------- 原生窗口、消息事件与公开控制 ----------------

use super::draw::draw_bar;
use super::ffi::*;
use super::view::{read_view, BarMode, Layout, APP_HANDLE, DEMO, DEMO_PAUSED};
use crate::AppState;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_STARTED: OnceLock<()> = OnceLock::new();
static HOVER: AtomicIsize = AtomicIsize::new(-1);

fn scale_of(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }
}

fn current_affinity(hwnd: HWND) -> u32 {
    let mut val = 0u32;
    unsafe {
        GetWindowDisplayAffinity(hwnd, &mut val);
    }
    val
}

fn show_bar_window(hwnd: HWND) {
    unsafe {
        let exclude = std::env::var("RECORDLY_NO_EXCLUDE_CAPTURE").is_err();

        // 窗口已可见时：只做刷新，不重设窗口区域、不重复 ShowWindow/SetWindowDisplayAffinity。
        // 实测在 Win10 上重复对可见窗口做这些操作会让 DWM 退回「纯黑遮挡块」行为。
        if IsWindowVisible(hwnd) != 0 {
            if exclude {
                // 若亲和性被外部清掉，按「先 0 后 0x11」恢复
                if current_affinity(hwnd) != WDA_EXCLUDEFROMCAPTURE {
                    SetWindowDisplayAffinity(hwnd, 0);
                    SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                }
            }
            SetTimer(hwnd, 1, 100, std::ptr::null_mut());
            InvalidateRect(hwnd, std::ptr::null(), 0);
            crate::boot_log(&format!(
                "native recorder-bar already visible, keep exclusion: affinity={}",
                current_affinity(hwnd)
            ));
            return;
        }

        let scale = scale_of(hwnd);
        let w = (400.0 * scale).round() as i32;
        let h = (80.0 * scale).round() as i32;

        // 主显示器工作区底部居中
        let mut work = RECT::new(0, 0, 1920, 1080);
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut RECT as *mut c_void,
            0,
        );
        let (x, y) = if ok != 0 {
            let x = work.left + (work.width() - w) / 2;
            let y = work.bottom - h - (36.0 * scale).round() as i32;
            (x, y)
        } else {
            (100, 100)
        };

        // 关键顺序（实测验证）：
        // 1) 窗口隐藏时先把 DisplayAffinity 显式重置为 WDA_NONE(0)；
        // 2) 完成区域/位置设置并 ShowWindow 让窗口可见；
        // 3) 窗口可见后再设置 WDA_EXCLUDEFROMCAPTURE(0x11)。
        // 若窗口刚经历 SW_HIDE，不先重置为 0 就直接沿用旧值或设回 0x11，DWM 会退化成黑色遮挡块。
        SetWindowDisplayAffinity(hwnd, 0);

        let radius = (18.0 * scale).round() as i32;
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2);
        if !rgn.is_null() {
            SetWindowRgn(hwnd, rgn, 1);
        }

        SetWindowPos(hwnd, HWND_TOPMOST_CONST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        UpdateWindow(hwnd);

        if exclude {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        crate::boot_log(&format!(
            "native recorder-bar shown: {w}x{h} at ({x},{y}) scale={scale} affinity={}",
            current_affinity(hwnd)
        ));

        SetTimer(hwnd, 1, 100, std::ptr::null_mut());
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn hide_bar_window(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, 1);
        ShowWindow(hwnd, SW_HIDE);
        // 隐藏后清为 WDA_NONE，下次显示再由 show_bar_window 显式重设，保证 DWM 重新生效
        SetWindowDisplayAffinity(hwnd, 0);
    }
}

/// 悬浮条按钮动作：在后台线程完成，避免阻塞 UI 消息循环
fn trigger_action(hwnd: HWND, action: usize) {
    let app = APP_HANDLE.get().cloned();
    match action {
        // 0: 暂停 / 继续
        0 => {
            if let Some(app) = app {
                let state = app.state::<AppState>();
                let mut guard = state.recorder.lock().unwrap();
                if let Some(session) = guard.as_mut() {
                    if session.is_paused() {
                        let ffmpeg = state.ffmpeg.clone();
                        let _ = session.resume(&ffmpeg);
                    } else {
                        let _ = session.pause();
                    }
                }
            }
            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
        }
        // 1: 打开主窗口
        1 => {
            if let Some(app) = app {
                if let Some(main) = app.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
        }
        // 2: 丢弃本次录制
        2 => {
            if let Some(app) = app {
                std::thread::spawn(move || {
                    let state = app.state::<AppState>();
                    let ok = crate::discard_session(&state);
                    crate::boot_log(&format!("bar discard finished: {ok}"));
                    let _ = app.emit_to(
                        "main",
                        "recorder-bar:finished",
                        serde_json::json!({ "discarded": true }),
                    );
                    crate::hide_bar_and_show_main(&app);
                });
            }
        }
        // 3: 停止并保存
        3 => {
            if let Some(app) = app {
                std::thread::spawn(move || {
                    let state = app.state::<AppState>();
                    let res = crate::stop_session(&state);
                    match &res {
                        Ok(p) => {
                            let _ = app.emit_to(
                                "main",
                                "recorder-bar:finished",
                                serde_json::json!({
                                    "path": p.to_string_lossy(),
                                    "error": serde_json::Value::Null,
                                    "discarded": false
                                }),
                            );
                        }
                        Err(e) => {
                            crate::boot_log(&format!("bar stop failed: {e}"));
                            let _ = app.emit_to(
                                "main",
                                "recorder-bar:finished",
                                serde_json::json!({
                                    "path": serde_json::Value::Null,
                                    "error": e,
                                    "discarded": false
                                }),
                            );
                        }
                    }
                    crate::hide_bar_and_show_main(&app);
                });
            }
        }
        _ => {}
    }
}

fn cancel_countdown() {
    if let Some(app) = APP_HANDLE.get() {
        let state = app.state::<AppState>();
        {
            let mut p = state.pending.lock().unwrap();
            if let Some(ps) = p.as_mut() {
                ps.cancelled = true;
            }
        }
        let _ = app.emit_to(
            "main",
            "recorder-bar:finished",
            serde_json::json!({ "path": serde_json::Value::Null, "error": serde_json::Value::Null, "discarded": false }),
        );
        crate::hide_bar_and_show_main(app);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_BAR_SHOW => {
            show_bar_window(hwnd);
            0
        }
        WM_BAR_HIDE => {
            hide_bar_window(hwnd);
            0
        }
        WM_TIMER => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::new(0, 0, 0, 0);
            GetClientRect(hwnd, &mut rc);
            let hover = match HOVER.load(Ordering::Relaxed) {
                v if v >= 0 => Some(v as usize),
                _ => None,
            };
            draw_bar(hdc, rc.width(), rc.height(), read_view(), hover);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let lay = Layout::new(scale_of(hwnd));
            let hit = lay.hit(x, y).map(|v| v as isize).unwrap_or(-1);
            if HOVER.swap(hit, Ordering::Relaxed) != hit {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_SETCURSOR => {
            let cursor = if HOVER.load(Ordering::Relaxed) >= 0 {
                LoadCursorW(std::ptr::null_mut(), IDC_HAND)
            } else {
                LoadCursorW(std::ptr::null_mut(), IDC_ARROW)
            };
            SetCursor(cursor);
            1
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let view = read_view();
            if matches!(view.mode, BarMode::Countdown(_)) {
                cancel_countdown();
                return 0;
            }
            let lay = Layout::new(scale_of(hwnd));
            if let Some(action) = lay.hit(x, y) {
                trigger_action(hwnd, action);
            } else {
                // 空白处按住拖动窗口
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => def_win_proc(hwnd, msg, wparam, lparam),
    }
}

#[inline]
unsafe fn def_win_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_bar_thread() {
    BAR_STARTED.get_or_init(|| {
        std::thread::spawn(|| unsafe {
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
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                100,
                100,
                500,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                crate::boot_log("native recorder-bar create failed");
                return;
            }
            BAR_HWND.store(hwnd as isize, Ordering::SeqCst);
            crate::boot_log("native recorder-bar window created");
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    });
}

/// 显示原生悬浮条（由 `show_recorder_bar` 调用）
pub fn show(app: &AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    create_bar_thread();
    // 首次显示时窗口线程可能尚未创建完 HWND：等待一下就绪后再投递显示消息
    let mut hwnd: HWND = std::ptr::null_mut();
    for _ in 0..200 {
        hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_BAR_SHOW, 0, 0);
        }
    } else {
        crate::boot_log("native recorder-bar hwnd not ready");
    }
}

/// 隐藏原生悬浮条（由 `hide_recorder_bar` 调用）
pub fn hide() {
    let hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_BAR_HIDE, 0, 0);
        }
    }
}

/// 独立演示模式：不启动 Tauri / WebView2，仅显示悬浮条窗口，
/// 用于验证原生绘制效果与「录像中不可见」的捕获排除。
/// 通过环境变量 `RECORDLY_BAR_DEMO=1` 触发；`RECORDLY_NO_EXCLUDE_CAPTURE=1` 可关闭排除以便截图检查外观。
pub fn run_demo() -> ! {
    DEMO.store(true, Ordering::Relaxed);
    unsafe {
        SetProcessDPIAware();
    }
    create_bar_thread();
    // 等窗口线程创建 HWND
    for _ in 0..500 {
        if BAR_HWND.load(Ordering::SeqCst) != 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_BAR_SHOW, 0, 0);
        }
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        // 演示态每 3 秒切换一次暂停/录制，方便肉眼确认状态切换
        let tick = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| (d.as_secs() / 3) % 2)
            .unwrap_or(0);
        DEMO_PAUSED.store(tick == 1, Ordering::Relaxed);
    }
}
