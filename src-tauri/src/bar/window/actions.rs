use super::super::camera_preview;
use super::super::ffi::*;
use super::super::region;
use super::super::view::{
    close_menu, config, menu, read_view, BarAction, BarConfig, BarMode, MenuKind, MenuValue,
    APP_HANDLE,
};
use super::menus;
use super::sync;
use crate::AppState;
use tauri::{AppHandle, Emitter, Manager};

/// 悬浮条按钮动作：在后台线程完成，避免阻塞 UI 消息循环
pub(super) fn trigger_action(hwnd: HWND, action: BarAction) {
    let app = APP_HANDLE.get().cloned();
    match action {
        BarAction::Record => start_recording(hwnd, app),
        BarAction::Mic | BarAction::Camera | BarAction::Countdown | BarAction::Source => {
            toggle_menu(hwnd, action, app);
        }
        BarAction::MenuPick(i) => pick_menu_entry(hwnd, app, i),
        BarAction::Close => close_bar(app),
        BarAction::Pause => toggle_pause(hwnd, app),
        BarAction::Home => navigate_home(app),
        BarAction::Discard => discard_session(app),
        BarAction::Stop => stop_session(app),
    }
}

fn start_recording(hwnd: HWND, app: Option<AppHandle>) {
    // 开录前先收起菜单，倒计时状态要立即回到紧凑形态
    close_menu();
    if let Some(app) = app {
        // 已在倒计时/录制中则不重复启动
        if session_is_busy(&app) {
            crate::boot_log("bar record ignored: session busy");
            return;
        }
        let cfg = config().lock().unwrap().clone();
        crate::boot_log(&format!(
            "bar record start: fps={} mic={} countdown={} display={:?} window={:?} camera={}",
            cfg.fps,
            cfg.mic,
            cfg.countdown,
            cfg.display,
            cfg.window.as_ref().map(|(h, _)| *h),
            cfg.camera
        ));
        record_in_background(app, cfg);
    }
    sync(hwnd);
}

fn session_is_busy(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    state.pending.lock().unwrap().is_some() || state.recorder.lock().unwrap().is_some()
}

fn record_in_background(app: AppHandle, cfg: BarConfig) {
    // 倒计时会让 begin_recording 阻塞数秒，必须放到后台线程，否则窗口消息循环卡住
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let params = recording_params(&cfg);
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

fn recording_params(cfg: &BarConfig) -> crate::capture::StartParams {
    let region = cfg
        .region
        .map(|(x, y, w, h)| vec![x, y, w as i32, h as i32]);
    crate::capture::StartParams {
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
    }
}

fn toggle_menu(hwnd: HWND, action: BarAction, app: Option<AppHandle>) {
    let kind = match action {
        BarAction::Mic => MenuKind::Mic,
        BarAction::Camera => MenuKind::Camera,
        BarAction::Countdown => MenuKind::Countdown,
        BarAction::Source => MenuKind::Source,
        _ => return,
    };
    if menu_is(kind) {
        close_menu();
    } else {
        open_action_menu(action, app);
    }
    grab_menu(hwnd);
    sync(hwnd);
}

fn open_action_menu(action: BarAction, app: Option<AppHandle>) {
    match action {
        BarAction::Countdown => menus::open_countdown_menu(),
        BarAction::Mic => {
            if let Some(app) = app {
                menus::open_mic_menu(&app);
            }
        }
        BarAction::Camera => {
            if let Some(app) = app {
                menus::open_camera_menu(&app);
            }
        }
        BarAction::Source => {
            if let Some(app) = app {
                menus::open_source_menu(&app);
            }
        }
        _ => {}
    }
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

fn pick_menu_entry(hwnd: HWND, app: Option<AppHandle>, index: usize) {
    let value = menu()
        .lock()
        .unwrap()
        .entries
        .get(index)
        .map(|e| e.value.clone());
    close_menu();
    unsafe {
        ReleaseCapture();
    }
    if let (Some(app), Some(value)) = (app, value) {
        if matches!(value, MenuValue::SelectRegion) {
            start_region_selection(hwnd);
        } else {
            menus::apply_menu_value(&app, value);
        }
    }
    sync(hwnd);
}

/// 进入区域选择：先收起悬浮条与摄像头预览，把整个桌面让给拖拽选区
pub(super) fn start_region_selection(hwnd: HWND) {
    camera_preview::sync(None);
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
    region::begin();
}

fn close_bar(app: Option<AppHandle>) {
    if let Some(app) = app {
        let _ = app.emit_to("main", "recorder-bar:close", serde_json::json!({}));
        crate::hide_bar_and_show_main(&app);
    }
}

fn toggle_pause(hwnd: HWND, app: Option<AppHandle>) {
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

fn navigate_home(app: Option<AppHandle>) {
    let Some(app) = app else {
        return;
    };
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

fn discard_session(app: Option<AppHandle>) {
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

fn stop_session(app: Option<AppHandle>) {
    if let Some(app) = app {
        std::thread::spawn(move || {
            let state = app.state::<AppState>();
            let result = crate::stop_session(&state);
            emit_stop_result(&app, &result);
            crate::hide_bar_and_show_main(&app);
        });
    }
}

fn emit_stop_result(app: &AppHandle, result: &Result<std::path::PathBuf, String>) {
    match result {
        Ok(path) => {
            let _ = app.emit_to(
                "main",
                "recorder-bar:finished",
                serde_json::json!({
                    "path": path.to_string_lossy(),
                    "error": serde_json::Value::Null,
                    "discarded": false
                }),
            );
        }
        Err(error) => {
            crate::boot_log(&format!("bar stop failed: {error}"));
            let _ = app.emit_to(
                "main",
                "recorder-bar:finished",
                serde_json::json!({
                    "path": serde_json::Value::Null,
                    "error": error,
                    "discarded": false
                }),
            );
        }
    }
}

/// 取消倒计时：回到待机态（悬浮条继续留在桌面上，由用户重新决定是否录制）
pub(super) fn cancel_countdown() {
    if let Some(app) = APP_HANDLE.get() {
        let state = app.state::<AppState>();
        {
            let mut pending = state.pending.lock().unwrap();
            if let Some(session) = pending.as_mut() {
                session.cancelled = true;
            }
        }
        // 通知前端把状态机复位为 idle；悬浮条本身不隐藏，直接从倒计时回到待机态
        let _ = app.emit_to("main", "recorder-bar:cancel", serde_json::json!({}));
    }
}
