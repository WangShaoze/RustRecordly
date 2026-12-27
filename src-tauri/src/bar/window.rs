// ---------------- 原生窗口、消息事件与公开控制 ----------------
//
// 窗口形态：WS_EX_LAYERED 分层窗口 + 每像素 Alpha（GDI+ 绘制），
// 这样胶囊圆角、投影、图标都能抗锯齿；`SetWindowDisplayAffinity`
// 依然能把这个窗口从录屏里整体剔除（已经在 Win10 19045 上验证过普通
// Win32 窗口可用，这里只是把绘制换成 GDI+，窗口树没变）。

use super::camera_preview;
use super::draw::paint;
use super::ffi::*;
use super::region;
use super::view::{
    apply_settings, close_menu, config, hit_test, layout_for, menu, open_menu, read_view,
    BarAction, BarMode, BarSettings, BarView, Layout, MenuEntry, MenuKind, MenuValue, ThemeKind,
    APP_HANDLE, DEMO, DEMO_IDLE, DEMO_PAUSED,
};
use crate::AppState;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static BAR_STARTED: OnceLock<()> = OnceLock::new();
/// GDI+ 令牌：窗口线程内 start/shutdown
static GDIP_TOKEN: AtomicIsize = AtomicIsize::new(0);
/// 位置记忆文件（%LOCALAPPDATA%\<identifier>\bar-pos.txt）
const POS_FILE: &str = "bar-pos.txt";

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

fn work_area() -> RECT {
    let mut work = RECT::new(0, 0, 1920, 1080);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut RECT as *mut std::ffi::c_void,
            0,
        )
    };
    if ok == 0 {
        RECT::new(0, 0, 1920, 1080)
    } else {
        work
    }
}

fn pos_file() -> Option<PathBuf> {
    crate::paths::DATA_DIR.get().map(|d| d.join(POS_FILE))
}

fn load_pos() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(pos_file()?).ok()?;
    let mut parts = text.trim().split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    Some((x, y))
}

fn save_pos(x: i32, y: i32) {
    if let Some(f) = pos_file() {
        let _ = std::fs::write(f, format!("{x},{y}"));
    }
}

/// 把目标矩形限制在工作区内，避免记忆位置落在已拔掉的显示器上
fn clamp_to_work(x: i32, y: i32, w: i32, h: i32, work: RECT) -> (i32, i32) {
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

/// 光标相对窗口的客户区坐标（逻辑像素）
fn cursor_client(hwnd: HWND, scale: f32) -> Option<(f32, f32)> {
    unsafe {
        let mut pt = POINT::new(0, 0);
        if GetCursorPos(&mut pt) == 0 {
            return None;
        }
        if ScreenToClient(hwnd, &mut pt) == 0 {
            return None;
        }
        Some((pt.x as f32 / scale, pt.y as f32 / scale))
    }
}

fn hover_action(hwnd: HWND, layout: &Layout, scale: f32) -> Option<BarAction> {
    let (lx, ly) = cursor_client(hwnd, scale)?;
    hit_test(layout, lx, ly)
}

/// 按胶囊 + 下拉菜单的并集设置窗口区域（窗口不透明，圆角靠区域裁切）
fn apply_region(hwnd: HWND, layout: &Layout, scale: f32) {
    unsafe {
        let pill = layout.pill;
        let px = (pill.x * scale).round() as i32;
        let py = (pill.y * scale).round() as i32;
        let pw = (pill.w * scale).round().max(1.0) as i32;
        let ph = (pill.h * scale).round().max(1.0) as i32;
        let pr = (ph / 2).max(1);
        let pill_rgn = CreateRoundRectRgn(px, py, px + pw + 1, py + ph + 1, pr * 2, pr * 2);
        if pill_rgn.is_null() {
            return;
        }
        let total = match &layout.menu {
            Some(menu) => {
                let p = menu.panel;
                let mx = (p.x * scale).round() as i32;
                let my = (p.y * scale).round() as i32;
                let mw = (p.w * scale).round().max(1.0) as i32;
                let mh = (p.h * scale).round().max(1.0) as i32;
                let r = (12.0 * scale).round().max(1.0) as i32;
                let menu_rgn = CreateRoundRectRgn(mx, my, mx + mw + 1, my + mh + 1, r * 2, r * 2);
                let combined = CreateRectRgn(0, 0, 1, 1);
                CombineRgn(combined, pill_rgn, menu_rgn, RGN_OR);
                DeleteObject(pill_rgn);
                DeleteObject(menu_rgn);
                combined
            }
            None => pill_rgn,
        };
        if !total.is_null() {
            SetWindowRgn(hwnd, total, 1);
        }
    }
}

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
        let mut x = rc.left + (rc.width() - w) / 2;
        let mut y = rc.bottom - h;
        let work = work_area();
        let (cx, cy) = clamp_to_work(x, y, w, h, work);
        x = cx;
        y = cy;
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

        // 窗口已可见时：只刷新，不重复 ShowWindow / 重设亲和性
        if IsWindowVisible(hwnd) != 0 {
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
            return;
        }

        let scale = scale_of(hwnd);
        let layout = layout_for(read_view());
        let w = (layout.width * scale).round().max(1.0) as i32;
        let h = (layout.height * scale).round().max(1.0) as i32;
        let work = work_area();

        // 位置：优先使用上次拖拽保存的位置，否则底部居中（距工作区底部 36px）
        let (x, y) = load_pos().unwrap_or_else(|| {
            (
                work.left + (work.width() - w) / 2,
                work.bottom - h - (36.0 * scale).round() as i32,
            )
        });
        let (x, y) = clamp_to_work(x, y, w, h, work);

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

/// 当前是否展开了某个菜单
fn menu_is(kind: MenuKind) -> bool {
    menu().lock().unwrap().kind == Some(kind)
}

/// 菜单展开时抓住鼠标：这样点击桌面其它位置也能收到消息并收起菜单
fn grab_menu(hwnd: HWND) {
    if menu().lock().unwrap().kind.is_some() {
        unsafe {
            SetCapture(hwnd);
        }
    }
}

// ---------------- 录制源 / 设备枚举 ----------------

/// 枚举当前可见、可录制的顶层窗口（跳过自身进程、最小化、过小的窗口）
fn list_capture_windows() -> Vec<(isize, String)> {
    let mut list: Vec<(isize, String)> = Vec::new();
    unsafe {
        EnumWindows(
            Some(enum_window_proc),
            &mut list as *mut Vec<(isize, String)> as isize,
        );
    }
    list
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: isize) -> i32 {
    let list = &mut *(lparam as *mut Vec<(isize, String)>);
    if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return 1;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == GetCurrentProcessId() {
        return 1; // 自己家的窗口（主界面 / 悬浮条）不可选
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return 1;
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let written = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
    if written <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buf[..written as usize]);
    if title.trim().is_empty() {
        return 1;
    }
    let mut rc = RECT::new(0, 0, 0, 0);
    if GetWindowRect(hwnd, &mut rc) == 0 || rc.width() < 320 || rc.height() < 200 {
        return 1;
    }
    list.push((hwnd as isize, title));
    1
}

/// dshow 设备列表（麦克风 / 摄像头），首次调用后缓存
static DEVICES: OnceLock<(Vec<String>, Vec<String>)> = OnceLock::new();

fn devices(app: &AppHandle) -> &'static (Vec<String>, Vec<String>) {
    DEVICES.get_or_init(|| {
        let state = app.state::<AppState>();
        let all = crate::diagnostics::probe_dshow_devices(&state.ffmpeg);
        let mics = all
            .microphones
            .into_iter()
            .filter(|m| !crate::diagnostics::is_loopback_name(m))
            .collect();
        (mics, all.cameras)
    })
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
                let (_, cameras) = devices(app);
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

fn open_source_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let mut entries = vec![MenuEntry {
        label: "选择区域…".to_owned(),
        checked: cfg.region.is_some(),
        value: MenuValue::SelectRegion,
    }];
    let monitors = app.available_monitors().unwrap_or_default();
    let count = monitors.len().max(1);
    for i in 0..count {
        let label = cfg
            .displays
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("显示器 {}", i + 1));
        let checked = cfg.window.is_none()
            && cfg.region.is_none()
            && match cfg.display {
                Some(d) => d == i,
                None => i == 0,
            };
        entries.push(MenuEntry {
            label: format!("显示器 · {label}"),
            checked,
            value: MenuValue::Display(i),
        });
    }
    for (hwnd, title) in list_capture_windows() {
        let checked = cfg
            .window
            .as_ref()
            .map(|(h, _)| *h == hwnd)
            .unwrap_or(false);
        entries.push(MenuEntry {
            label: format!("窗口 · {title}"),
            checked,
            value: MenuValue::Window(hwnd, title),
        });
    }
    open_menu(MenuKind::Source, entries);
}

fn open_mic_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let (mics, _) = devices(app);
    let mut entries = vec![MenuEntry {
        label: "关闭麦克风".to_owned(),
        checked: !cfg.mic,
        value: MenuValue::MicOff,
    }];
    for (i, dev) in mics.iter().enumerate() {
        let checked = cfg.mic
            && match &cfg.mic_device {
                Some(d) => d == dev,
                None => i == 0,
            };
        entries.push(MenuEntry {
            label: dev.clone(),
            checked,
            value: MenuValue::MicDevice(dev.clone()),
        });
    }
    entries.push(MenuEntry {
        label: "关闭电脑音频".to_owned(),
        checked: !cfg.system_audio,
        value: MenuValue::SystemAudioOff,
    });
    let outputs = crate::wasapi::output_devices();
    if outputs.is_empty() {
        entries.push(MenuEntry {
            label: "电脑音频 · 默认输出设备".to_owned(),
            checked: cfg.system_audio,
            value: MenuValue::SystemAudioDevice(String::new()),
        });
    } else {
        for (i, name) in outputs.into_iter().enumerate() {
            let checked = cfg.system_audio
                && match &cfg.system_audio_device {
                    Some(selected) => selected == &name,
                    None => i == 0,
                };
            entries.push(MenuEntry {
                label: format!("电脑音频 · {name}"),
                checked,
                value: MenuValue::SystemAudioDevice(name),
            });
        }
    }
    open_menu(MenuKind::Mic, entries);
    crate::wasapi::set_meter_active(true);
}

fn open_camera_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let (_, cams) = devices(app);
    let mut entries = vec![MenuEntry {
        label: "关闭摄像头".to_owned(),
        checked: !cfg.camera,
        value: MenuValue::CameraOff,
    }];
    for (i, dev) in cams.iter().enumerate() {
        let checked = cfg.camera
            && match &cfg.camera_device {
                Some(d) => d == dev,
                None => i == 0,
            };
        entries.push(MenuEntry {
            label: dev.clone(),
            checked,
            value: MenuValue::CameraDevice(dev.clone()),
        });
    }
    if cfg.camera {
        for (shape, label) in [
            ("round", "圆角矩形"),
            ("rect", "直角矩形"),
            ("circle", "圆形"),
        ] {
            entries.push(MenuEntry {
                label: format!("形状 · {label}"),
                checked: cfg.camera_shape == shape,
                value: MenuValue::CameraShape(shape.to_owned()),
            });
        }
        for (scale, label) in [(0.75, "较小 75%"), (1.0, "标准 100%"), (1.35, "较大 135%")] {
            entries.push(MenuEntry {
                label: format!("大小 · {label}"),
                checked: (cfg.camera_scale - scale).abs() < 0.01,
                value: MenuValue::CameraScale(scale),
            });
        }
        entries.push(MenuEntry {
            label: if cfg.camera_preview_visible {
                "隐藏悬浮预览".to_owned()
            } else {
                "显示悬浮预览".to_owned()
            },
            checked: cfg.camera_preview_visible,
            value: MenuValue::ToggleCameraPreview,
        });
    }
    open_menu(MenuKind::Camera, entries);
}

fn open_countdown_menu() {
    let cfg = config().lock().unwrap().clone();
    let entries = [0u32, 3, 5, 10]
        .into_iter()
        .map(|n| MenuEntry {
            label: if n == 0 {
                "无延迟".to_owned()
            } else {
                format!("{n} 秒")
            },
            checked: cfg.countdown == n,
            value: MenuValue::Countdown(n),
        })
        .collect();
    open_menu(MenuKind::Countdown, entries);
}

/// 应用菜单选择结果
fn apply_menu_value(app: &AppHandle, value: MenuValue) {
    {
        let mut cfg = config().lock().unwrap();
        match value {
            MenuValue::Display(i) => {
                cfg.source_touched = true;
                cfg.window = None;
                cfg.region = None;
                cfg.display = Some(i);
                cfg.source_label = cfg
                    .displays
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("显示器 {}", i + 1));
            }
            MenuValue::Window(hwnd, title) => {
                cfg.source_touched = true;
                cfg.window = Some((hwnd, title));
                cfg.region = None;
            }
            // 区域选择由 region 覆盖层交互完成后直接写回配置
            MenuValue::SelectRegion => {}
            MenuValue::MicOff => cfg.mic = false,
            MenuValue::MicDevice(dev) => {
                cfg.mic = true;
                cfg.mic_device = Some(dev);
            }
            MenuValue::SystemAudioOff => cfg.system_audio = false,
            MenuValue::SystemAudioDevice(dev) => {
                cfg.system_audio = true;
                cfg.system_audio_device = if dev.trim().is_empty() {
                    None
                } else {
                    Some(dev)
                };
            }
            MenuValue::CameraOff => cfg.camera = false,
            MenuValue::CameraDevice(dev) => {
                cfg.camera = true;
                cfg.camera_device = Some(dev);
            }
            MenuValue::CameraShape(shape) => cfg.camera_shape = shape,
            MenuValue::CameraScale(scale) => cfg.camera_scale = scale.clamp(0.6, 1.8),
            MenuValue::ToggleCameraPreview => {
                cfg.camera_preview_visible = !cfg.camera_preview_visible;
            }
            MenuValue::Countdown(n) => cfg.countdown = n,
        }
    }
    emit_settings(app);
}

/// 进入区域选择：先收起悬浮条与摄像头预览，把整个桌面让给拖拽选区
fn start_region_selection(hwnd: HWND) {
    camera_preview::sync(None);
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
    region::begin();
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

/// 悬浮条按钮动作：在后台线程完成，避免阻塞 UI 消息循环
fn trigger_action(hwnd: HWND, action: BarAction) {
    let app = APP_HANDLE.get().cloned();
    match action {
        BarAction::Record => {
            // 开录前先收起菜单，倒计时状态要立即回到紧凑形态
            close_menu();
            if let Some(app) = app {
                // 已在倒计时/录制中则不重复启动
                let state = app.state::<AppState>();
                let busy = state.pending.lock().unwrap().is_some()
                    || state.recorder.lock().unwrap().is_some();
                if busy {
                    crate::boot_log("bar record ignored: session busy");
                    return;
                }
                let cfg = config().lock().unwrap().clone();
                crate::boot_log(&format!(
                    "bar record start: fps={} mic={} countdown={} display={:?} window={:?} camera={}",
                    cfg.fps, cfg.mic, cfg.countdown, cfg.display,
                    cfg.window.as_ref().map(|(h, _)| *h), cfg.camera
                ));
                // 倒计时会让 begin_recording 阻塞数秒，必须放到后台线程，否则窗口消息循环卡住
                std::thread::spawn(move || {
                    let state = app.state::<AppState>();
                    let region = cfg
                        .region
                        .map(|(x, y, w, h)| vec![x, y, w as i32, h as i32]);
                    let params = crate::capture::StartParams {
                        fps: cfg.fps,
                        region_enabled: region.is_some(),
                        region,
                        mic: cfg.mic,
                        mic_device: cfg.mic_device.clone(),
                        system_audio: cfg.system_audio,
                        system_audio_device: cfg.system_audio_device.clone(),
                        camera: cfg.camera,
                        camera_device: cfg.camera_device.clone(),
                        camera_position: Some(cfg.camera_position.clone()),
                        camera_shape: Some(cfg.camera_shape.clone()),
                        camera_scale: Some(cfg.camera_scale),
                        quality: Some(cfg.quality.clone()),
                        countdown: cfg.countdown,
                        display: cfg.display,
                        window: if cfg.region.is_some() {
                            None
                        } else {
                            cfg.window.as_ref().map(|(h, _)| *h)
                        },
                    };
                    match crate::capture::begin_recording(&app, state.inner(), params) {
                        Ok(path) => {
                            crate::boot_log(&format!("bar record started: {path}"));
                            let _ = app.emit_to(
                                "main",
                                "recorder-bar:started",
                                serde_json::json!({ "path": path }),
                            );
                        }
                        Err(e) => {
                            crate::boot_log(&format!("bar record failed: {e}"));
                            let _ = app.emit_to(
                                "main",
                                "recorder-bar:start-failed",
                                serde_json::json!({ "error": e }),
                            );
                        }
                    }
                });
            }
            sync(hwnd);
        }
        BarAction::Mic => {
            if menu_is(MenuKind::Mic) {
                close_menu();
            } else if let Some(app) = app {
                open_mic_menu(&app);
            }
            grab_menu(hwnd);
            sync(hwnd);
        }
        BarAction::Camera => {
            if menu_is(MenuKind::Camera) {
                close_menu();
            } else if let Some(app) = app {
                open_camera_menu(&app);
            }
            grab_menu(hwnd);
            sync(hwnd);
        }
        BarAction::Countdown => {
            if menu_is(MenuKind::Countdown) {
                close_menu();
            } else {
                open_countdown_menu();
            }
            grab_menu(hwnd);
            sync(hwnd);
        }
        BarAction::Source => {
            if menu_is(MenuKind::Source) {
                close_menu();
            } else if let Some(app) = app {
                open_source_menu(&app);
            }
            grab_menu(hwnd);
            sync(hwnd);
        }
        BarAction::MenuPick(i) => {
            let value = menu()
                .lock()
                .unwrap()
                .entries
                .get(i)
                .map(|e| e.value.clone());
            close_menu();
            unsafe {
                ReleaseCapture();
            }
            if let (Some(app), Some(v)) = (app, value) {
                if matches!(v, MenuValue::SelectRegion) {
                    start_region_selection(hwnd);
                } else {
                    apply_menu_value(&app, v);
                }
            }
            sync(hwnd);
        }
        BarAction::Close => {
            if let Some(app) = app {
                let _ = app.emit_to("main", "recorder-bar:close", serde_json::json!({}));
                crate::hide_bar_and_show_main(&app);
            }
        }
        BarAction::Pause => {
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
            sync(hwnd);
        }
        BarAction::Home => {
            if let Some(app) = app {
                if matches!(read_view().mode, BarMode::Idle) {
                    // 待机态：主界面按钮 = 收起悬浮条并回到主窗口
                    let _ = app.emit_to("main", "recorder-bar:close", serde_json::json!({}));
                    crate::hide_bar_and_show_main(&app);
                } else if let Some(main) = app.get_webview_window("main") {
                    // 录制中：显示主窗口但悬浮条留在原地，方便随时停止
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
        }
        BarAction::Discard => {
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
        BarAction::Stop => {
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
    }
}

/// 取消倒计时：回到待机态（悬浮条继续留在桌面上，由用户重新决定是否录制）
fn cancel_countdown() {
    if let Some(app) = APP_HANDLE.get() {
        let state = app.state::<AppState>();
        {
            let mut p = state.pending.lock().unwrap();
            if let Some(ps) = p.as_mut() {
                ps.cancelled = true;
            }
        }
        // 通知前端把状态机复位为 idle；悬浮条本身不隐藏，直接从倒计时回到待机态
        let _ = app.emit_to("main", "recorder-bar:cancel", serde_json::json!({}));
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
        WM_REGION_BEGIN => {
            start_region_selection(hwnd);
            0
        }
        WM_TIMER => {
            sync(hwnd);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let scale = scale_of(hwnd);
            let view = read_view();
            let layout = layout_for(view);
            let hover = hover_action(hwnd, &layout, scale);
            paint(hdc, &layout, view, scale, hover);
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            // 悬停高亮跟随真实光标位置，直接重绘（窗口很小，重绘成本可忽略）
            sync(hwnd);
            0
        }
        WM_SETCURSOR => {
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
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            let scale = scale_of(hwnd);
            let view = read_view();
            if matches!(view.mode, BarMode::Countdown(_)) {
                cancel_countdown();
                return 0;
            }
            let layout = layout_for(view);
            match hit_test(&layout, x as f32 / scale, y as f32 / scale) {
                Some(action) => trigger_action(hwnd, action),
                None => {
                    if menu().lock().unwrap().kind.is_some() {
                        // 菜单展开时点击空白（含桌面其它位置）：收起菜单，不拖动窗口
                        close_menu();
                        ReleaseCapture();
                        sync(hwnd);
                    } else {
                        // 空白处按住拖动窗口
                        ReleaseCapture();
                        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
                    }
                }
            }
            0
        }
        WM_EXITSIZEMOVE => {
            // 拖动结束：记住胶囊位置（不是窗口左上角，菜单展开时窗口会更高）
            let mut rc = RECT::new(0, 0, 0, 0);
            GetWindowRect(hwnd, &mut rc);
            let scale = scale_of(hwnd);
            let layout = layout_for(read_view());
            let pill_top = rc.top + (layout.pill.y * scale).round() as i32;
            save_pos(rc.left, pill_top);
            sync(hwnd);
            0
        }
        WM_DESTROY => {
            camera_preview::sync(None);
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
                400,
                52,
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
            camera_preview::create();
            region::create();
            crate::boot_log("native recorder-bar window created");
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let token = GDIP_TOKEN.load(Ordering::SeqCst) as usize;
            if token != 0 {
                GdiplusShutdown(token);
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
    DEMO.store(true, Ordering::Relaxed);
    if let Ok(theme) = std::env::var("RECORDLY_BAR_THEME") {
        set_theme(&theme);
    }
    if std::env::var("RECORDLY_BAR_IDLE").is_ok() {
        // 演示待机态：给出两个示例显示器，方便肉眼确认录制源切换
        DEMO_IDLE.store(true, Ordering::Relaxed);
        apply_settings(BarSettings {
            fps: 30,
            quality: "standard".to_owned(),
            mic: true,
            countdown: 3,
            display: None,
            source_label: Some("主显示器".to_owned()),
            displays: Some(vec!["主显示器".to_owned(), "显示器 2".to_owned()]),
            system_audio: false,
            system_audio_device: None,
            camera: false,
            camera_position: Some("bottomRight".to_owned()),
            camera_shape: Some("round".to_owned()),
            camera_scale: Some(1.0),
            camera_preview_visible: true,
            mic_device: None,
            camera_device: None,
        });
    }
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
    // 演示区域选择覆盖层：RECORDLY_BAR_REGION=1（配合鼠标拖拽检查选区外观）
    if std::env::var("RECORDLY_BAR_REGION").is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(600));
        let hwnd = BAR_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_REGION_BEGIN, 0, 0);
            }
        }
    }
    // 演示下拉菜单外观：RECORDLY_BAR_MENU=countdown|source|mic|camera
    if let Ok(kind) = std::env::var("RECORDLY_BAR_MENU") {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let entries = vec![
            MenuEntry {
                label: "无延迟".to_owned(),
                checked: false,
                value: MenuValue::Countdown(0),
            },
            MenuEntry {
                label: "3 秒".to_owned(),
                checked: true,
                value: MenuValue::Countdown(3),
            },
            MenuEntry {
                label: "5 秒".to_owned(),
                checked: false,
                value: MenuValue::Countdown(5),
            },
            MenuEntry {
                label: "10 秒".to_owned(),
                checked: false,
                value: MenuValue::Countdown(10),
            },
        ];
        let kind = match kind.as_str() {
            "source" => MenuKind::Source,
            "mic" => MenuKind::Mic,
            "camera" => MenuKind::Camera,
            _ => MenuKind::Countdown,
        };
        open_menu(kind, entries);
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
