// ---------------- 状态视图、主题与逻辑坐标布局 ----------------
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

use super::ffi::argb_a;
use crate::AppState;
use std::sync::atomic::{AtomicU8, Ordering};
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

// ---------------- 主题 ----------------

/// 与前端 `recordly:theme` 一一对应的三套主题
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeKind {
    Light,
    Dark,
    Midnight,
}

pub(crate) static THEME: AtomicU8 = AtomicU8::new(0);

impl ThemeKind {
    pub(crate) fn from_name(name: &str) -> Self {
        match name.trim() {
            "dark" => Self::Dark,
            "midnight" => Self::Midnight,
            _ => Self::Light,
        }
    }

    pub(crate) fn store(self) {
        THEME.store(self as u8, Ordering::Relaxed);
    }

    pub(crate) fn current() -> Self {
        match THEME.load(Ordering::Relaxed) {
            1 => Self::Dark,
            2 => Self::Midnight,
            _ => Self::Light,
        }
    }
}

/// GDI+ 颜色（0xAARRGGBB）调色板
pub(crate) struct Palette {
    pub(crate) bar_bg: u32,
    pub(crate) border: u32,
    pub(crate) text: u32,
    pub(crate) muted: u32,
    pub(crate) danger: u32,
    pub(crate) warning: u32,
    pub(crate) accent: u32,
    pub(crate) hover: u32,
    pub(crate) danger_hover: u32,
    pub(crate) divider: u32,
}

pub(crate) fn palette(theme: ThemeKind) -> Palette {
    match theme {
        ThemeKind::Light => Palette {
            bar_bg: 0xFFFF_FFFF,
            border: 0xFFD8_E0EE,
            text: 0xFF16_233D,
            muted: 0xFF7C_8AA3,
            danger: 0xFFC7_3036,
            warning: 0xFFD9_8324,
            accent: 0xFF33_63B6,
            hover: argb_a(0x12, 0x33, 0x63, 0xB6),
            danger_hover: argb_a(0x16, 0xC7, 0x30, 0x36),
            divider: 0xFFDB_E2EF,
        },
        ThemeKind::Dark => Palette {
            bar_bg: 0xFF1A_2231,
            border: 0xFF2C_3850,
            text: 0xFFEE_F3FF,
            muted: 0xFF84_94B0,
            danger: 0xFFFF_4D55,
            warning: 0xFFF0_A441,
            accent: 0xFF5B_8CE8,
            hover: argb_a(0x1C, 0x5B, 0x8C, 0xE8),
            danger_hover: argb_a(0x26, 0xFF, 0x4D, 0x55),
            divider: 0xFF2C_3850,
        },
        ThemeKind::Midnight => Palette {
            bar_bg: 0xFF13_1C3A,
            border: 0xFF24_325C,
            text: 0xFFEA_F1FF,
            muted: 0xFF73_87B0,
            danger: 0xFFFF_5470,
            warning: 0xFFE6_A94B,
            accent: 0xFF4A_7FD4,
            hover: argb_a(0x20, 0x4A, 0x7F, 0xD4),
            danger_hover: argb_a(0x28, 0xFF, 0x54, 0x70),
            divider: 0xFF24_325C,
        },
    }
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
    if let Some(pos) = s.camera_position {
        if !pos.trim().is_empty() {
            cfg.camera_position = pos;
        }
    }
    if let Some(shape) = s.camera_shape {
        if ["round", "rect", "circle"].contains(&shape.as_str()) {
            cfg.camera_shape = shape;
        }
    }
    if let Some(scale) = s.camera_scale {
        if scale.is_finite() {
            cfg.camera_scale = scale.clamp(0.6, 1.8);
        }
    }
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

// ---------------- 布局 ----------------

pub(crate) const BAR_HEIGHT: f32 = 52.0;
pub(crate) const BTN: f32 = 36.0;
pub(crate) const PAD: f32 = 12.0;
pub(crate) const GAP: f32 = 8.0;
pub(crate) const DIVIDER_SPACE: f32 = 8.0;
/// 下拉菜单：与胶囊的间距 / 每项高度 / 上下内边距 / 左右内边距 / 最小宽度
pub(crate) const MENU_GAP: f32 = 6.0;
pub(crate) const MENU_ITEM_H: f32 = 34.0;
pub(crate) const MENU_PAD_V: f32 = 6.0;
pub(crate) const MENU_PAD_H: f32 = 6.0;
pub(crate) const MENU_MIN_W: f32 = 260.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarAction {
    Pause,
    Home,
    Discard,
    Stop,
    /// 待机态红色录制圆钮：直接开始录制
    Record,
    /// 待机态录制源：展开显示器 / 窗口菜单
    Source,
    /// 待机态麦克风：展开音频设备菜单（麦克风 + 电脑音频同一入口）
    Mic,
    /// 待机态摄像头：展开摄像头设备菜单
    Camera,
    /// 待机态倒计时切换
    Countdown,
    /// 待机态关闭悬浮条（回到主窗口）
    Close,
    /// 下拉菜单项（索引对应 MenuState.entries）
    MenuPick(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct RectF {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl RectF {
    pub(crate) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub(crate) fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub(crate) fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub(crate) fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

pub(crate) struct Slot {
    pub(crate) action: BarAction,
    pub(crate) rect: RectF,
}

/// 展开的菜单：面板矩形 + 每一项的矩形（与 MenuState.entries 一一对应）
pub(crate) struct MenuLayout {
    pub(crate) panel: RectF,
    pub(crate) items: Vec<RectF>,
}

pub(crate) struct Layout {
    /// 窗口宽高（含阴影留白，逻辑像素）
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// 胶囊本体矩形
    pub(crate) pill: RectF,
    pub(crate) slots: Vec<Slot>,
    pub(crate) dividers: Vec<f32>,
    pub(crate) timer: Option<RectF>,
    pub(crate) hint: Option<RectF>,
    pub(crate) source: Option<RectF>,
    /// 倒计时圆/待机红点/封装转圈共用的方形区域
    pub(crate) glyph: Option<RectF>,
    /// 展开中的下拉菜单（胶囊上方）
    pub(crate) menu: Option<MenuLayout>,
}

/// 按状态生成胶囊布局（逻辑像素，原点为窗口左上角）
pub(crate) fn layout_for(view: BarView) -> Layout {
    let btn_top = (BAR_HEIGHT - BTN) / 2.0;
    let mut x = PAD;
    let mut slots: Vec<Slot> = Vec::new();
    let mut dividers: Vec<f32> = Vec::new();
    let mut timer = None;
    let mut hint = None;
    let mut source = None;
    let mut glyph = None;

    let push_btn = |x: &mut f32, action: BarAction, slots: &mut Vec<Slot>| {
        slots.push(Slot {
            action,
            rect: RectF::new(*x, btn_top, BTN, BTN),
        });
        *x += BTN + GAP;
    };
    let push_divider = |x: &mut f32, dividers: &mut Vec<f32>| {
        *x += DIVIDER_SPACE;
        dividers.push(*x + 0.5);
        *x += 1.0 + DIVIDER_SPACE;
    };

    match view.mode {
        BarMode::Active { .. } => {
            // [停止] [计时] | [暂停] [丢弃] | [主界面]
            push_btn(&mut x, BarAction::Stop, &mut slots);
            timer = Some(RectF::new(x, 0.0, 56.0, BAR_HEIGHT));
            x += 56.0 + GAP;
            push_divider(&mut x, &mut dividers);
            push_btn(&mut x, BarAction::Pause, &mut slots);
            push_btn(&mut x, BarAction::Discard, &mut slots);
            push_divider(&mut x, &mut dividers);
            push_btn(&mut x, BarAction::Home, &mut slots);
            x -= GAP;
        }
        BarMode::Countdown(_) => {
            glyph = Some(RectF::new(x, btn_top, BTN, BTN));
            x += BTN + 10.0;
            hint = Some(RectF::new(x, 0.0, 158.0, BAR_HEIGHT));
            x += 158.0;
        }
        BarMode::Stopping => {
            glyph = Some(RectF::new(x + 2.0, (BAR_HEIGHT - 18.0) / 2.0, 18.0, 18.0));
            x += 20.0 + 10.0;
            hint = Some(RectF::new(x, 0.0, 132.0, BAR_HEIGHT));
            x += 132.0;
        }
        BarMode::Idle => {
            // 对齐原版 HUD：
            // [录制圆钮][选择录制来源 ▾] │ [音频][摄像头] │ [倒计时] │ [主页][关闭]
            let rec = RectF::new(x, btn_top, BTN, BTN);
            glyph = Some(rec);
            slots.push(Slot {
                action: BarAction::Record,
                rect: rec,
            });
            x += BTN + GAP;
            let src = RectF::new(x, 0.0, 132.0, BAR_HEIGHT);
            source = Some(src);
            slots.push(Slot {
                action: BarAction::Source,
                rect: src,
            });
            x += 132.0 + GAP;
            push_divider(&mut x, &mut dividers);
            // 麦克风与系统声音共用一个入口（菜单里同时有设备列表和「电脑音频」）
            push_btn(&mut x, BarAction::Mic, &mut slots);
            push_btn(&mut x, BarAction::Camera, &mut slots);
            push_divider(&mut x, &mut dividers);
            let cd = RectF::new(x, btn_top, 46.0, BTN);
            slots.push(Slot {
                action: BarAction::Countdown,
                rect: cd,
            });
            x += 46.0;
            push_divider(&mut x, &mut dividers);
            push_btn(&mut x, BarAction::Home, &mut slots);
            push_btn(&mut x, BarAction::Close, &mut slots);
            x -= GAP;
        }
    }

    let pill_w = x + PAD;
    let mut layout = Layout {
        width: pill_w,
        height: BAR_HEIGHT,
        pill: RectF::new(0.0, 0.0, pill_w, BAR_HEIGHT),
        slots,
        dividers,
        timer,
        hint,
        source,
        glyph,
        menu: None,
    };

    // 下拉菜单在胶囊上方展开（原版 HUD 贴屏幕底部，向上弹出不会出屏）
    let (kind, entries) = menu_snapshot();
    if kind.is_some() && !entries.is_empty() && matches!(view.mode, BarMode::Idle) {
        let panel_h = entries.len() as f32 * MENU_ITEM_H + MENU_PAD_V * 2.0;
        let panel_w = pill_w.max(MENU_MIN_W);
        let shift = panel_h + MENU_GAP;
        layout.pill.y += shift;
        for s in &mut layout.slots {
            s.rect.y += shift;
        }
        for opt in [
            &mut layout.timer,
            &mut layout.hint,
            &mut layout.source,
            &mut layout.glyph,
        ] {
            if let Some(r) = opt.as_mut() {
                r.y += shift;
            }
        }
        let items: Vec<RectF> = (0..entries.len())
            .map(|i| {
                RectF::new(
                    MENU_PAD_H,
                    MENU_PAD_V + i as f32 * MENU_ITEM_H,
                    panel_w - MENU_PAD_H * 2.0,
                    MENU_ITEM_H,
                )
            })
            .collect();
        layout.menu = Some(MenuLayout {
            panel: RectF::new(0.0, 0.0, panel_w, panel_h),
            items,
        });
        layout.width = panel_w.max(pill_w);
        layout.height = shift + BAR_HEIGHT;
    }

    layout
}

/// 命中测试：返回被点中的按钮或菜单项（逻辑像素坐标）
pub(crate) fn hit_test(layout: &Layout, px: f32, py: f32) -> Option<BarAction> {
    if let Some(menu) = &layout.menu {
        for (i, r) in menu.items.iter().enumerate() {
            if r.contains(px, py) {
                return Some(BarAction::MenuPick(i));
            }
        }
    }
    layout
        .slots
        .iter()
        .find(|s| s.rect.contains(px, py))
        .map(|s| s.action)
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
