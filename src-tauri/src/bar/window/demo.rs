use super::super::ffi::*;
use super::super::view::{
    apply_settings, open_menu, BarSettings, MenuEntry, MenuKind, MenuValue, DEMO, DEMO_IDLE,
    DEMO_PAUSED,
};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn run() -> ! {
    DEMO.store(true, Ordering::Relaxed);
    configure_theme();
    configure_idle();
    unsafe {
        SetProcessDPIAware();
    }
    super::create_bar_thread();
    show_window();
    configure_region_demo();
    configure_menu_demo();
    run_pause_loop()
}

fn configure_theme() {
    if let Ok(theme) = std::env::var("RECORDLY_BAR_THEME") {
        super::set_theme(&theme);
    }
}

fn configure_idle() {
    if std::env::var("RECORDLY_BAR_IDLE").is_err() {
        return;
    }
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

fn show_window() {
    // 等窗口线程创建 HWND
    let hwnd = super::wait_for_hwnd(500);
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_BAR_SHOW, 0, 0);
        }
    }
}

fn configure_region_demo() {
    // 演示区域选择覆盖层：RECORDLY_BAR_REGION=1（配合鼠标拖拽检查选区外观）
    if std::env::var("RECORDLY_BAR_REGION").is_err() {
        return;
    }
    std::thread::sleep(std::time::Duration::from_millis(600));
    let hwnd = super::BAR_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_REGION_BEGIN, 0, 0);
        }
    }
}

fn configure_menu_demo() {
    // 演示下拉菜单外观：RECORDLY_BAR_MENU=countdown|source|mic|camera
    let Ok(kind) = std::env::var("RECORDLY_BAR_MENU") else {
        return;
    };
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

fn run_pause_loop() -> ! {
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
