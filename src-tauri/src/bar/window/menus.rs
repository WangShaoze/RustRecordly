use super::super::ffi::*;
use super::super::view::{config, open_menu, BarConfig, MenuEntry, MenuKind, MenuValue};
use super::emit_settings;
use crate::AppState;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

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

pub(super) fn devices(app: &AppHandle) -> &'static (Vec<String>, Vec<String>) {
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

pub(super) fn open_source_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let mut entries = vec![MenuEntry {
        label: "选择区域…".to_owned(),
        checked: cfg.region.is_some(),
        value: MenuValue::SelectRegion,
    }];
    append_display_entries(&mut entries, &cfg, app);
    append_window_entries(&mut entries, &cfg);
    open_menu(MenuKind::Source, entries);
}

fn append_display_entries(entries: &mut Vec<MenuEntry>, cfg: &BarConfig, app: &AppHandle) {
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
}

fn append_window_entries(entries: &mut Vec<MenuEntry>, cfg: &BarConfig) {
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
}

pub(super) fn open_mic_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let (mics, _) = devices(app);
    let mut entries = vec![MenuEntry {
        label: "关闭麦克风".to_owned(),
        checked: !cfg.mic,
        value: MenuValue::MicOff,
    }];
    append_microphone_entries(&mut entries, &cfg, mics);
    append_system_audio_entries(&mut entries, &cfg);
    open_menu(MenuKind::Mic, entries);
    crate::wasapi::set_meter_active(true);
}

fn append_microphone_entries(entries: &mut Vec<MenuEntry>, cfg: &BarConfig, mics: &[String]) {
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
}

fn append_system_audio_entries(entries: &mut Vec<MenuEntry>, cfg: &BarConfig) {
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
        return;
    }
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

pub(super) fn open_camera_menu(app: &AppHandle) {
    let cfg = config().lock().unwrap().clone();
    let (_, cameras) = devices(app);
    let mut entries = vec![MenuEntry {
        label: "关闭摄像头".to_owned(),
        checked: !cfg.camera,
        value: MenuValue::CameraOff,
    }];
    append_camera_entries(&mut entries, &cfg, cameras);
    if cfg.camera {
        append_camera_options(&mut entries, &cfg);
    }
    open_menu(MenuKind::Camera, entries);
}

fn append_camera_entries(entries: &mut Vec<MenuEntry>, cfg: &BarConfig, cameras: &[String]) {
    for (i, dev) in cameras.iter().enumerate() {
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
}

fn append_camera_options(entries: &mut Vec<MenuEntry>, cfg: &BarConfig) {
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

pub(super) fn open_countdown_menu() {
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
pub(super) fn apply_menu_value(app: &AppHandle, value: MenuValue) {
    update_config(value);
    emit_settings(app);
}

fn update_config(value: MenuValue) {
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
