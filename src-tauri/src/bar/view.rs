// ---------------- 状态视图、运行时配置与下拉菜单 ----------------
//
// 视觉基准对齐 GitHub 原版 Recordly 的悬浮 HUD（Electron 版被放弃，
// 但布局/层级/配色沿用原版设计语言）：
//   * 胶囊形（圆角 = 高度一半）、细描边、随应用主题切换浅色/深色/午夜蓝
//   * 待机态（原版录制入口）：[红色录制圆钮] [录制源 ▾] | [音频][摄像头] | [倒计时] | [主页][关闭]
//     麦克风与系统声音共用一个音频入口，菜单里既有麦克风设备也有「电脑音频」
//   * 录制态：[停止方块] [红色计时] | [暂停/继续] [丢弃] | [主界面]
//   * 倒计时：红圆内大号数字 + “准备录制 · 点击取消”，点击任意处取消
//   * 封装中：转圈 + “正在封装视频…”
//   * 所有按钮 36×36 图标按钮，悬停显示半透明底

mod layout;
mod theme;

pub(crate) use layout::{hit_test, layout_for, BarAction, Layout, MenuLayout, RectF};
pub(crate) use theme::{palette, Palette, ThemeKind};

use crate::AppState;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager};

pub(crate) static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
pub(crate) static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) static DEMO_PAUSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// 演示待机态外观（RECORDLY_BAR_IDLE=1）
pub(crate) static DEMO_IDLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 悬浮条状态快照（每次重绘时从后端实时读取）
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum BarMode {
    Countdown(u64),
    Active { paused: bool, elapsed_ms: u64 },
    Stopping,
    Idle,
}

#[derive(Clone, Copy)]
pub(crate) struct BarView {
    pub(crate) mode: BarMode,
}

pub(crate) fn read_view() -> BarView {
    if DEMO.load(Ordering::Relaxed) {
        if DEMO_IDLE.load(Ordering::Relaxed) {
            return BarView {
                mode: BarMode::Idle,
            };
        }
        return BarView {
            mode: BarMode::Active {
                paused: DEMO_PAUSED.load(Ordering::Relaxed),
                elapsed_ms: 72_000,
            },
        };
    }
    let Some(app) = APP_HANDLE.get() else {
        return BarView {
            mode: BarMode::Idle,
        };
    };
    let state = app.state::<AppState>();
    if let Some(p) = state.pending.lock().unwrap().as_ref() {
        return BarView {
            mode: BarMode::Countdown(p.countdown_ms),
        };
    }
    if state.stopping.load(Ordering::SeqCst) {
        return BarView {
            mode: BarMode::Stopping,
        };
    }
    if let Some(s) = state.recorder.lock().unwrap().as_ref() {
        return BarView {
            mode: BarMode::Active {
                paused: s.is_paused(),
                elapsed_ms: s.elapsed_ms(),
            },
        };
    }
    BarView {
        mode: BarMode::Idle,
    }
}

// ---------------- 待机态交互配置 ----------------

/// 待机态悬浮条上的可调参数：前端 `set_bar_settings` 推送初始值，
/// 用户在条上切换麦克风 / 倒计时 / 录制源时回写，并通过事件同步主窗口。
#[derive(Clone)]
pub(crate) struct BarConfig {
    pub(crate) fps: u32,
    pub(crate) quality: String,
    pub(crate) mic: bool,
    pub(crate) countdown: u32,
    /// 选中的显示器序号（None = 主显示器）
    pub(crate) display: Option<usize>,
    /// 录制源显示名（无显示器列表时使用）
    pub(crate) source_label: String,
    /// 可用显示器名称；长度大于 1 时点击录制源可切换
    pub(crate) displays: Vec<String>,
    /// 是否采集系统声音，以及选中的 WASAPI 输出端点友好名
    pub(crate) system_audio: bool,
    pub(crate) system_audio_device: Option<String>,
    /// 是否叠加摄像头画中画
    pub(crate) camera: bool,
    pub(crate) camera_position: String,
    /// round / rect / circle；桌面预览与成片共用
    pub(crate) camera_shape: String,
    /// 1.0 为标准大小，允许拖动右下角在 0.6～1.8 之间调整
    pub(crate) camera_scale: f32,
    /// 待机时是否显示可拖动的摄像头悬浮预览
    pub(crate) camera_preview_visible: bool,
    /// 选中的麦克风设备（None = 系统默认）
    pub(crate) mic_device: Option<String>,
    /// 选中的摄像头设备（None = 第一个可用）
    pub(crate) camera_device: Option<String>,
    /// 按窗口录制：句柄 + 标题（None = 按显示器录制）
    pub(crate) window: Option<(isize, String)>,
    /// 自定义区域（虚拟桌面物理像素 x, y, w, h）；由「选择区域…」写入
    pub(crate) region: Option<(i32, i32, u32, u32)>,
    /// 用户是否在悬浮条上手动选过录制源（选过之后不再被主窗口推送覆盖）
    pub(crate) source_touched: bool,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            fps: 30,
            quality: "standard".to_owned(),
            mic: true,
            countdown: 3,
            display: None,
            source_label: "主显示器".to_owned(),
            displays: Vec::new(),
            system_audio: false,
            system_audio_device: None,
            camera: false,
            camera_position: "bottomRight".to_owned(),
            camera_shape: "round".to_owned(),
            camera_scale: 1.0,
            camera_preview_visible: true,
            mic_device: None,
            camera_device: None,
            window: None,
            region: None,
            source_touched: false,
        }
    }
}

static CONFIG: OnceLock<Mutex<BarConfig>> = OnceLock::new();

pub(crate) fn config() -> &'static Mutex<BarConfig> {
    CONFIG.get_or_init(|| Mutex::new(BarConfig::default()))
}

/// 前端推送的悬浮条设置
pub(crate) struct BarSettings {
    pub(crate) fps: u32,
    pub(crate) quality: String,
    pub(crate) mic: bool,
    pub(crate) countdown: u32,
    pub(crate) display: Option<usize>,
    pub(crate) source_label: Option<String>,
    pub(crate) displays: Option<Vec<String>>,
    pub(crate) system_audio: bool,
    pub(crate) system_audio_device: Option<String>,
    pub(crate) camera: bool,
    pub(crate) camera_position: Option<String>,
    pub(crate) camera_shape: Option<String>,
    pub(crate) camera_scale: Option<f32>,
    pub(crate) camera_preview_visible: bool,
    pub(crate) mic_device: Option<String>,
    pub(crate) camera_device: Option<String>,
}

pub(crate) fn apply_settings(s: BarSettings) {
    let mut cfg = config().lock().unwrap();
    cfg.fps = s.fps.clamp(1, 120);
    if !s.quality.trim().is_empty() {
        cfg.quality = s.quality;
    }
    cfg.mic = s.mic;
    if [0, 3, 5, 10].contains(&s.countdown) {
        cfg.countdown = s.countdown;
    }
    if !cfg.source_touched {
        cfg.display = s.display;
    }
    cfg.system_audio = s.system_audio;
    cfg.system_audio_device = s.system_audio_device;
    cfg.camera = s.camera;
    cfg.camera_preview_visible = s.camera_preview_visible;
    cfg.mic_device = s.mic_device;
    cfg.camera_device = s.camera_device;
    apply_camera_settings(&mut cfg, s.camera_position, s.camera_shape, s.camera_scale);
    if let Some(d) = s.displays {
        cfg.displays = d;
    }
    if let Some(label) = s.source_label {
        if !label.trim().is_empty() {
            cfg.source_label = label;
        }
    }
    if let Some(i) = cfg.display {
        if i >= cfg.displays.len().max(1) {
            cfg.display = None;
        }
    }
}

fn apply_camera_settings(
    cfg: &mut BarConfig,
    position: Option<String>,
    shape: Option<String>,
    scale: Option<f32>,
) {
    if let Some(pos) = position {
        if !pos.trim().is_empty() {
            cfg.camera_position = pos;
        }
    }
    if let Some(shape) = shape {
        if ["round", "rect", "circle"].contains(&shape.as_str()) {
            cfg.camera_shape = shape;
        }
    }
    if let Some(scale) = scale {
        if scale.is_finite() {
            cfg.camera_scale = scale.clamp(0.6, 1.8);
        }
    }
}

/// 录制源显示文本：按窗口录制时显示窗口标题，自定义区域显示尺寸，否则显示显示器名
pub(crate) fn source_text(cfg: &BarConfig) -> String {
    if let Some((_, title)) = &cfg.window {
        return title.clone();
    }
    if let Some((_, _, w, h)) = cfg.region {
        return format!("区域 {w} × {h}");
    }
    match cfg.display {
        Some(i) => cfg
            .displays
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("显示器 {}", i + 1)),
        None => {
            if cfg.source_label.trim().is_empty() {
                "主显示器".to_owned()
            } else {
                cfg.source_label.clone()
            }
        }
    }
}

// ---------------- 下拉菜单 ----------------

/// 待机条上可展开的菜单（对齐原版 HUD：来源 / 麦克风 / 摄像头 / 倒计时）
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuKind {
    Source,
    Mic,
    Camera,
    Countdown,
}

/// 菜单项被点中后要落到的值
#[derive(Clone)]
pub(crate) enum MenuValue {
    /// 按第 n 块显示器录制
    Display(usize),
    /// 按窗口录制（句柄 + 标题）
    Window(isize, String),
    /// 进入全屏拖拽选区（结果由 region 覆盖层写回 BarConfig）
    SelectRegion,
    /// 关闭 / 打开麦克风
    MicOff,
    MicDevice(String),
    /// 系统声音回环：关闭或选择 WASAPI 输出端点（空字符串 = 默认输出）
    SystemAudioOff,
    SystemAudioDevice(String),
    CameraOff,
    CameraDevice(String),
    CameraShape(String),
    CameraScale(f32),
    /// 仅切换悬浮预览，不影响成片中的摄像头画中画
    ToggleCameraPreview,
    Countdown(u32),
}

pub(crate) struct MenuEntry {
    pub(crate) label: String,
    pub(crate) checked: bool,
    pub(crate) value: MenuValue,
}

pub(crate) struct MenuState {
    pub(crate) kind: Option<MenuKind>,
    pub(crate) entries: Vec<MenuEntry>,
}

static MENU: OnceLock<Mutex<MenuState>> = OnceLock::new();

pub(crate) fn menu() -> &'static Mutex<MenuState> {
    MENU.get_or_init(|| {
        Mutex::new(MenuState {
            kind: None,
            entries: Vec::new(),
        })
    })
}

pub(crate) fn open_menu(kind: MenuKind, entries: Vec<MenuEntry>) {
    crate::wasapi::set_meter_active(false);
    let mut m = menu().lock().unwrap();
    m.kind = Some(kind);
    m.entries = entries;
}

pub(crate) fn close_menu() {
    crate::wasapi::set_meter_active(false);
    let mut m = menu().lock().unwrap();
    m.kind = None;
    m.entries.clear();
}

#[derive(Clone)]
pub(crate) struct MenuItemSnapshot {
    pub(crate) label: String,
    pub(crate) checked: bool,
    /// 仅麦克风设备项有实时峰值（0..1）
    pub(crate) level: Option<f32>,
}

/// 当前展开的菜单（拷贝一份，避免绘制时长时间持锁）
pub(crate) fn menu_snapshot() -> (Option<MenuKind>, Vec<MenuItemSnapshot>) {
    let m = menu().lock().unwrap();
    let entries = m
        .entries
        .iter()
        .map(|e| MenuItemSnapshot {
            label: e.label.clone(),
            checked: e.checked,
            level: match &e.value {
                MenuValue::MicDevice(device) => Some(crate::wasapi::level_for(device)),
                _ => None,
            },
        })
        .collect();
    (m.kind, entries)
}

/// 计时文本：不足 1 小时显示 MM:SS，超过则 H:MM:SS
pub(crate) fn format_time(elapsed_ms: u64) -> String {
    let total = elapsed_ms / 1000;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
