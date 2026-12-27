// ---------------- 区域录制：全屏选区覆盖层 ----------------
//
// 对齐原版 Recordly：在悬浮条「录制源」里选择「区域…」后，整个虚拟桌面变暗，
// 用户拖拽框选一块矩形，松开鼠标即记录该区域（物理像素），随后按该区域采集。
//
// 三层窗口（全部属于悬浮条的消息线程，因此共享同一个消息循环）：
//   * mask：整块虚拟桌面，`WS_EX_LAYERED` + 全局 alpha 做半透明黑色遮罩，
//           再用 `SetWindowRgn(全屏 - 选区)` 把选区挖空，选区内保持原亮度；
//   * sel ：贴合选区的 2px 实心边框（外框 - 内框）；
//   * hint：选区下方/内部的尺寸标签（"1280 × 720"）。
//
// 鼠标用 `SetCapture(mask)` 抓住，即使指针进入被挖空的选区内部也能持续收到
// 拖动消息；右键或过小的选区视为取消。

mod messages;
mod overlay;
mod windows;

use super::ffi::*;
use super::view::{config, APP_HANDLE};
use std::sync::atomic::AtomicIsize;
use std::sync::{Mutex, OnceLock};

static MASK_HWND: AtomicIsize = AtomicIsize::new(0);
static SEL_HWND: AtomicIsize = AtomicIsize::new(0);
static HINT_HWND: AtomicIsize = AtomicIsize::new(0);

/// 遮罩不透明度（0-255）：比原版稍轻，保证选区内外的桌面细节都看得清
const MASK_ALPHA: u8 = 112;
const BORDER_W: i32 = 2;
/// 有效选区的最小尺寸，再小视为误触
const MIN_REGION: i32 = 48;

struct SelectState {
    active: bool,
    dragging: bool,
    origin: (i32, i32),
    current: (i32, i32),
}

static STATE: OnceLock<Mutex<SelectState>> = OnceLock::new();

fn state() -> &'static Mutex<SelectState> {
    STATE.get_or_init(|| {
        Mutex::new(SelectState {
            active: false,
            dragging: false,
            origin: (0, 0),
            current: (0, 0),
        })
    })
}

/// 虚拟桌面（多屏并集）的物理像素矩形
fn virtual_rect() -> RECT {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        RECT::new(x, y, x + w, y + h)
    }
}

fn cursor_screen() -> (i32, i32) {
    let mut pt = POINT::new(0, 0);
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

/// 归一化拖拽矩形（支持从右下往左上拖）
fn drag_rect(state: &SelectState) -> (i32, i32, i32, i32) {
    let x0 = state.origin.0.min(state.current.0);
    let y0 = state.origin.1.min(state.current.1);
    let x1 = state.origin.0.max(state.current.0);
    let y1 = state.origin.1.max(state.current.1);
    (x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

/// 在悬浮条消息线程内创建三个覆盖层窗口（初始隐藏）。
pub(super) fn create() {
    windows::create();
}

/// 开始一次区域选择（由「录制源」菜单触发）
pub(super) fn begin() {
    overlay::begin();
}

/// 结束选择：有效则写回录制源，否则视为取消，最后恢复悬浮条
fn finish_selection(apply: bool) {
    let rect = {
        let state = state().lock().unwrap();
        drag_rect(&state)
    };
    overlay::end();
    let (x, y, width, height) = rect;
    if apply && width >= MIN_REGION && height >= MIN_REGION {
        {
            let mut config = config().lock().unwrap();
            config.region = Some((x, y, width as u32, height as u32));
            config.window = None;
            config.source_touched = true;
            config.source_label = format!("区域 {width} × {height}");
        }
        crate::boot_log(&format!("region selected: {width}x{height} at ({x},{y})"));
        if let Some(app) = APP_HANDLE.get() {
            super::window::emit_settings(app);
        }
    } else {
        crate::boot_log("region selection cancelled");
    }
    super::window::restore_after_region();
}
