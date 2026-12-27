// ---------------- 原生窗口、消息事件与公开控制 ----------------
//
// 窗口形态：WS_EX_LAYERED 分层窗口 + 每像素 Alpha（GDI+ 绘制），
// 这样胶囊圆角、投影、图标都能抗锯齿；`SetWindowDisplayAffinity`
// 依然能把这个窗口从录屏里整体剔除（已经在 Win10 19045 上验证过普通
// Win32 窗口可用，这里只是把绘制换成 GDI+，窗口树没变）。

mod actions;
mod demo;
mod geometry;
mod menus;
mod messages;

use self::geometry::{
    apply_region, clamp_to_work, current_affinity, initial_position, scale_of, work_area,
    WindowSize,
};
use super::camera_preview;
use super::ffi::*;
use super::region;
use super::view::{
    apply_settings, close_menu, config, layout_for, read_view, BarMode, BarSettings, BarView,
    ThemeKind, APP_HANDLE, DEMO,
};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter};

static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_STARTED: OnceLock<()> = OnceLock::new();
/// GDI+ 令牌：窗口线程内 start/shutdown
static GDIP_TOKEN: AtomicIsize = AtomicIsize::new(0);

/// 读取状态、必要时调整窗口尺寸（胶囊贴屏幕下方，向上扩展菜单），并请求重绘
fn sync(hwnd: HWND) {
    let scale = scale_of(hwnd);
    let view = read_view();
    let layout = layout_for(view);
    let w = (layout.width * scale).round().max(1.0) as i32;
    let h = (layout.height * scale).round().max(1.0) as i32;

    let mut rc = RECT::new(0, 0, 0, 0);
    unsafe {
        GetWindowRect(hwnd, &mut rc);
    }
    if rc.width() != w || rc.height() != h {
        // 胶囊永远贴窗口底边：菜单展开时窗口向上长高，胶囊位置保持不动
        let x = rc.left + (rc.width() - w) / 2;
        let y = rc.bottom - h;
        let (x, y) = clamp_to_work(
            x,
            y,
            WindowSize {
                width: w,
                height: h,
            },
            work_area(),
        );
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST_CONST, x, y, w, h, SWP_NOACTIVATE);
        }
        apply_region(hwnd, &layout, scale);
    }

    unsafe {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    sync_camera_preview(view, unsafe { IsWindowVisible(hwnd) != 0 });
}

fn show_bar_window(hwnd: HWND) {
    unsafe {
        // 每次显示都收起菜单，避免残留的菜单把窗口撑高
        close_menu();
        ReleaseCapture();
        // 正式录制始终排除悬浮条；仅独立演示模式允许显式关闭排除用于截图调试。
        let exclude =
            !DEMO.load(Ordering::SeqCst) || std::env::var("RECORDLY_NO_EXCLUDE_CAPTURE").is_err();
        if IsWindowVisible(hwnd) != 0 {
            refresh_visible_bar_window(hwnd, exclude);
            return;
        }
        show_hidden_bar_window(hwnd, exclude);
    }
}

unsafe fn refresh_visible_bar_window(hwnd: HWND, exclude: bool) {
    // 窗口已可见时：只刷新，不重复 ShowWindow / 重设亲和性
    if exclude && current_affinity(hwnd) != WDA_EXCLUDEFROMCAPTURE {
        SetWindowDisplayAffinity(hwnd, 0);
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
    }
    SetTimer(hwnd, 1, 100, std::ptr::null_mut());
    sync(hwnd);
    crate::boot_log(&format!(
        "native recorder-bar already visible, keep exclusion: affinity={}",
        current_affinity(hwnd)
    ));
}

unsafe fn show_hidden_bar_window(hwnd: HWND, exclude: bool) {
    let scale = scale_of(hwnd);
    let layout = layout_for(read_view());
    let w = (layout.width * scale).round().max(1.0) as i32;
    let h = (layout.height * scale).round().max(1.0) as i32;
    let (x, y) = initial_position(
        WindowSize {
            width: w,
            height: h,
        },
        scale,
        work_area(),
    );

    // 关键顺序（实测验证）：
    // 1) 窗口隐藏时先把 DisplayAffinity 显式重置为 WDA_NONE(0)；
    // 2) 完成位置/尺寸设置，并把画面渲染好再 ShowWindow；
    // 3) 窗口可见后再设置 WDA_EXCLUDEFROMCAPTURE(0x11)。
    // 若窗口刚经历 SW_HIDE，不先重置为 0 就直接沿用旧值或设回 0x11，DWM 会退化成黑色遮挡块。
    SetWindowDisplayAffinity(hwnd, 0);
    apply_region(hwnd, &layout, scale);
    SetWindowPos(
        hwnd,
        HWND_TOPMOST_CONST,
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    InvalidateRect(hwnd, std::ptr::null(), 0);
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
    sync(hwnd);
}

fn hide_bar_window(hwnd: HWND) {
    camera_preview::sync(None);
    unsafe {
        close_menu();
        ReleaseCapture();
        KillTimer(hwnd, 1);
        ShowWindow(hwnd, SW_HIDE);
        // 隐藏后清为 WDA_NONE，下次显示再由 show_bar_window 显式重设，保证 DWM 重新生效
        SetWindowDisplayAffinity(hwnd, 0);
    }
}

/// 把悬浮条上的改动（麦克风 / 系统声音 / 摄像头 / 倒计时 / 录制源）同步给主窗口
pub(super) fn emit_settings(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let _ = app.emit_to(
        "main",
        "recorder-bar:settings",
        serde_json::json!({
            "mic": cfg.mic,
            "countdown": cfg.countdown,
            "displayIndex": cfg.display,
            "systemAudio": cfg.system_audio,
            "systemAudioDevice": cfg.system_audio_device,
            "camera": cfg.camera,
            "cameraPosition": cfg.camera_position,
            "cameraShape": cfg.camera_shape,
            "cameraScale": cfg.camera_scale,
            "cameraPreviewVisible": cfg.camera_preview_visible,
            "micDevice": cfg.mic_device,
            "cameraDevice": cfg.camera_device,
        }),
    );
}

fn sync_camera_preview(view: BarView, bar_visible: bool) {
    let cfg = config().lock().unwrap().clone();
    if !(bar_visible && cfg.camera && cfg.camera_preview_visible) {
        camera_preview::sync(None);
        return;
    }
    match view.mode {
        BarMode::Idle => {
            let device = APP_HANDLE.get().and_then(|app| {
                let (_, cameras) = menus::devices(app);
                cfg.camera_device
                    .as_ref()
                    .filter(|selected| cameras.iter().any(|name| name == *selected))
                    .cloned()
                    .or_else(|| cameras.first().cloned())
            });
            camera_preview::sync(device);
        }
        // 录制中摄像头被录制进程独占：预览窗显示录制进程旁路推来的实时帧
        BarMode::Active { .. } => camera_preview::show_recording(),
        // 倒计时/封装阶段需要把设备让给录制进程
        _ => camera_preview::sync(None),
    }
}

/// 区域选择结束后恢复悬浮条（由 region 覆盖层回调）
pub(super) fn restore_after_region() {
    let hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_BAR_SHOW, 0, 0);
        }
    }
}

fn create_bar_thread() {
    BAR_STARTED.get_or_init(|| {
        std::thread::spawn(|| unsafe { run_bar_thread() });
    });
}

unsafe fn run_bar_thread() {
    start_gdiplus();
    let hwnd = messages::create_bar_window();
    if hwnd.is_null() {
        crate::boot_log("native recorder-bar create failed");
        return;
    }
    BAR_HWND.store(hwnd as isize, Ordering::SeqCst);
    camera_preview::create();
    region::create();
    crate::boot_log("native recorder-bar window created");
    messages::run_message_loop();
    shutdown_gdiplus();
}

unsafe fn start_gdiplus() {
    // GDI+ 初始化：必须在绘制前、且在同一线程内 Shutdown
    let input = GDIP_STARTUP_INPUT {
        version: 1,
        callback: std::ptr::null_mut(),
        suppress_background_thread: 0,
        suppress_external_codecs: 0,
    };
    let mut token: usize = 0;
    if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0 {
        GDIP_TOKEN.store(token as isize, Ordering::SeqCst);
    } else {
        crate::boot_log("GdiplusStartup failed");
    }
}

unsafe fn shutdown_gdiplus() {
    let token = GDIP_TOKEN.load(Ordering::SeqCst) as usize;
    if token != 0 {
        GdiplusShutdown(token);
    }
}

fn wait_for_hwnd(attempts: usize) -> HWND {
    let mut hwnd: HWND = std::ptr::null_mut();
    for _ in 0..attempts {
        hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    hwnd
}

/// 显示原生悬浮条（由 `show_recorder_bar` 调用）
pub fn show(app: &AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    create_bar_thread();
    // 首次显示时窗口线程可能尚未创建完 HWND：等待一下就绪后再投递显示消息
    let hwnd = wait_for_hwnd(200);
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

/// 切换悬浮条主题（跟随应用主题：light / dark / midnight）
pub fn set_theme(name: &str) {
    ThemeKind::from_name(name).store();
}

/// 前端推送待机态参数（录制源 / 麦克风 / 倒计时 / 帧率 / 画质）
pub fn set_settings(s: BarSettings) {
    apply_settings(s);
}

/// 独立演示模式：不启动 Tauri / WebView2，仅显示悬浮条窗口，
/// 用于验证原生绘制效果与「录像中不可见」的捕获排除。
/// 通过环境变量 `RECORDLY_BAR_DEMO=1` 触发；`RECORDLY_BAR_THEME=dark|midnight`
/// 可指定主题；`RECORDLY_NO_EXCLUDE_CAPTURE=1` 可关闭排除以便截图检查外观。
pub fn run_demo() -> ! {
    demo::run()
}
