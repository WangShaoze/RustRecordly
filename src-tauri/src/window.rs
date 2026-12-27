use crate::bar;
use crate::diagnostics::run_startup_selftest;
use crate::paths::{find_ffmpeg, DATA_DIR};
use crate::process::boot_log;
use crate::state::AppState;
use std::sync::{atomic::AtomicBool, Mutex};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State,
};

// ---------- 系统托盘辅助 ----------
fn tray_hide_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
        // 同步前端的托盘占位 UI（悬浮控制条）
        let _ = app.emit("tray://hide-window", ());
    }
}

fn tray_show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit("tray://show-window", ());
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(true) {
            tray_hide_window(app);
        } else {
            tray_show_window(app);
        }
    }
}

/// 隐藏悬浮条并恢复主窗口：原生悬浮条完成「停止 / 丢弃 / 取消倒计时」后调用
pub(crate) fn hide_bar_and_show_main(app: &AppHandle) {
    bar::hide();
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// 显示独立悬浮录制条：主窗口真正隐藏，显示原生 Win32 悬浮条。
/// 悬浮条使用 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` 排除屏幕捕获，
/// 录出的视频里该位置什么都不留（不再使用 WebView2 窗口，见 bar.rs 顶部说明）。
/// `theme` 用于让悬浮条跟随应用主题（light / dark / midnight）。
#[tauri::command]
pub(crate) fn show_recorder_bar(app: AppHandle, theme: Option<String>) -> Result<(), String> {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    if let Some(theme) = theme {
        bar::set_theme(&theme);
    }
    bar::show(&app);
    Ok(())
}

/// 运行中切换悬浮条主题（用户录制过程中改了主题）
#[tauri::command]
pub(crate) fn set_bar_theme(theme: String) {
    bar::set_theme(&theme);
}

/// 前端把当前录制参数推送给原生悬浮条：
/// 待机态可以直接在条上切换录制源 / 麦克风 / 倒计时，并由红色录制钮启动录制。
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BarSettingsInput {
    fps: u32,
    quality: String,
    mic: bool,
    countdown: u32,
    display: Option<usize>,
    source_label: Option<String>,
    displays: Option<Vec<String>>,
    system_audio: bool,
    system_audio_device: Option<String>,
    camera: bool,
    camera_position: Option<String>,
    camera_shape: Option<String>,
    camera_scale: Option<f32>,
    camera_preview_visible: bool,
    mic_device: Option<String>,
    camera_device: Option<String>,
}

impl From<BarSettingsInput> for bar::BarSettings {
    fn from(input: BarSettingsInput) -> Self {
        Self {
            fps: input.fps,
            quality: input.quality,
            mic: input.mic,
            countdown: input.countdown,
            display: input.display,
            source_label: input.source_label,
            displays: input.displays,
            system_audio: input.system_audio,
            system_audio_device: input.system_audio_device,
            camera: input.camera,
            camera_position: input.camera_position,
            camera_shape: input.camera_shape,
            camera_scale: input.camera_scale,
            camera_preview_visible: input.camera_preview_visible,
            mic_device: input.mic_device,
            camera_device: input.camera_device,
        }
    }
}

#[tauri::command]
pub(crate) fn set_bar_settings(settings: BarSettingsInput) {
    bar::set_settings(settings.into());
}

/// 隐藏悬浮录制条并恢复主窗口
#[tauri::command]
pub(crate) fn hide_recorder_bar(app: AppHandle) {
    hide_bar_and_show_main(&app);
}

/// 用户确认「直接退出」：先优雅停止 ffmpeg（写完 MP4 索引），再退出进程
#[tauri::command]
pub(crate) fn exit_app(app: AppHandle, state: State<AppState>) {
    let session = state.recorder.lock().unwrap().take();
    if let Some(session) = session {
        eprintln!("[exit] recording active, stopping gracefully");
        let _ = session.finish(&state.ffmpeg);
    }
    app.exit(0);
}

fn initial_state() -> AppState {
    AppState {
        recorder: Mutex::new(None),
        ffmpeg: find_ffmpeg(),
        pending: Mutex::new(None),
        stopping: AtomicBool::new(false),
        export: Default::default(),
    }
}

fn init_data_dir(app: &AppHandle) {
    // 安装到 Program Files 时 exe 同级目录不可写，录制文件必须落在用户数据目录。
    if let Ok(dir) = app.path().app_local_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = DATA_DIR.set(dir);
        boot_log(&format!("data dir = {:?}", DATA_DIR.get()));
    }
}

fn configure_main_window(window: &tauri::WebviewWindow) {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let size = monitor.size();
        let width = (size.width as f64 * 0.8).round() as u32;
        let height = (size.height as f64 * 0.8).round() as u32;
        boot_log(&format!(
            "setup monitor {}x{} scale={}",
            size.width,
            size.height,
            monitor.scale_factor()
        ));
        if width > 1024 {
            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
            let _ = window.center();
        }
    } else {
        boot_log("setup no monitor found");
    }

    // 窗口先按屏幕计算尺寸并居中，再显示，避免启动时发生尺寸跳变。
    let _ = window.show();
    let _ = window.set_focus();
    let main = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = main.emit("app://close-requested", ());
        }
    });
}

fn handle_tray_icon_event(app: &AppHandle, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        toggle_main_window(app);
    }
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    match id {
        "tray_toggle" => toggle_main_window(app),
        "tray_hide" => tray_hide_window(app),
        "tray_record" => {
            // 录制状态机在前端，托盘只发送完整流程的触发信号。
            let _ = app.emit("tray://toggle-recording", ());
        }
        "tray_quit" => {
            let state: State<AppState> = app.state();
            let session = state.recorder.lock().unwrap().take();
            if let Some(session) = session {
                let _ = session.finish(&state.ffmpeg);
            }
            app.exit(0);
        }
        _ => {}
    }
}

fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let toggle = MenuItem::with_id(app, "tray_toggle", "显示 / 隐藏主窗口", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "tray_hide", "最小化到托盘", true, None::<&str>)?;
    let record = MenuItem::with_id(app, "tray_record", "开始 / 停止录制", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray_quit", "退出 Recordly", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &hide, &record, &quit])?;
    let icon = app
        .default_window_icon()
        .cloned()
        .expect("bundle icon is required for tray");

    // 原生 Win32 悬浮条替代 WebView2，确保录制时可被 DisplayAffinity 排除。
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .menu(&menu)
        .tooltip("Recordly · Rust Edition")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| handle_tray_icon_event(tray.app_handle(), event))
        .on_menu_event(|tray, event| handle_tray_menu_event(tray.app_handle(), event.id().as_ref()))
        .build(app)?;
    Ok(())
}

fn setup_app(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    boot_log("setup() entered");
    init_data_dir(app.handle());
    if std::env::var("RECORDLY_SELFTEST").is_ok() {
        run_startup_selftest(app.handle().clone());
    }
    if let Some(window) = app.get_webview_window("main") {
        configure_main_window(&window);
    }
    setup_tray(app)
}

pub(crate) fn run() {
    // 独立演示入口只显示原生悬浮条，用于验证外观与捕获排除。
    if std::env::var("RECORDLY_BAR_DEMO").is_ok() {
        bar::run_demo();
    }
    boot_log("main() entered");
    std::panic::set_hook(Box::new(|info| boot_log(&format!("PANIC: {info}"))));

    let builder = tauri::Builder::default().manage(initial_state());
    let context = tauri::generate_context!();
    builder
        .setup(|app| setup_app(app))
        .invoke_handler(tauri::generate_handler![
            crate::media::primary_resolution,
            crate::media::probe_video,
            crate::media::make_thumbnail,
            crate::library::list_recordings,
            crate::library::pick_video,
            crate::library::import_video,
            crate::library::pick_save_mp4,
            crate::library::save_overlay_png,
            crate::library::save_annotation_image,
            crate::library::save_project_file,
            crate::library::read_project_file,
            crate::library::pick_project_file,
            crate::library::pick_project_save,
            crate::library::reveal_path,
            crate::diagnostics::list_audio_devices,
            crate::capture::list_displays,
            crate::diagnostics::ffmpeg_status,
            crate::diagnostics::diagnose_recording,
            crate::capture::start_recording,
            crate::capture::cancel_recording_start,
            crate::control::stop_recording,
            crate::control::pause_recording,
            crate::control::resume_recording,
            crate::control::discard_recording,
            crate::control::get_recording_state,
            crate::exporter::export_video,
            crate::exporter::cancel_export,
            crate::library::delete_recording,
            crate::library::get_cursor_meta,
            crate::library::rename_recording,
            crate::library::get_storage_folders,
            crate::library::open_storage_folder,
            crate::library::choose_storage_folder,
            crate::project::list_projects,
            crate::project::open_project,
            crate::project::delete_project,
            crate::project::rename_project,
            exit_app,
            show_recorder_bar,
            hide_recorder_bar,
            set_bar_theme,
            set_bar_settings,
        ])
        .run(context)
        .expect("error while running tauri application");
}
