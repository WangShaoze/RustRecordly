// ---------------- 状态视图与逻辑坐标布局 ----------------

use super::ffi::RECT;
use crate::AppState;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

pub(crate) static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
pub(crate) static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(crate) static DEMO_PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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
        return BarView {
            mode: BarMode::Active {
                paused: DEMO_PAUSED.load(Ordering::Relaxed),
                elapsed_ms: 72_000,
            },
        };
    }
    let Some(app) = APP_HANDLE.get() else {
        return BarView { mode: BarMode::Idle };
    };
    let state = app.state::<AppState>();
    if let Some(p) = state.pending.lock().unwrap().as_ref() {
        return BarView { mode: BarMode::Countdown(p.countdown_ms) };
    }
    if state.stopping.load(Ordering::SeqCst) {
        return BarView { mode: BarMode::Stopping };
    }
    if let Some(s) = state.recorder.lock().unwrap().as_ref() {
        return BarView {
            mode: BarMode::Active { paused: s.is_paused(), elapsed_ms: s.elapsed_ms() },
        };
    }
    BarView { mode: BarMode::Idle }
}

/// 逻辑坐标（400×80 为基准）下的按钮布局
pub(crate) struct Layout {
    pub(crate) pause: RECT,
    pub(crate) open_main: RECT,
    pub(crate) discard: RECT,
    pub(crate) stop: RECT,
}

impl Layout {
    pub(crate) fn new(scale: f32) -> Self {
        let s = |v: f32| (v * scale).round() as i32;
        let top = s(18.0);
        let bottom = s(62.0);
        Self {
            pause: RECT::new(s(132.0), top, s(188.0), bottom),
            open_main: RECT::new(s(196.0), top, s(252.0), bottom),
            discard: RECT::new(s(260.0), top, s(316.0), bottom),
            stop: RECT::new(s(324.0), top, s(392.0), bottom),
        }
    }
    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if inside(&self.stop) {
            Some(3)
        } else if inside(&self.discard) {
            Some(2)
        } else if inside(&self.open_main) {
            Some(1)
        } else if inside(&self.pause) {
            Some(0)
        } else {
            None
        }
    }
}

pub(crate) fn format_time(elapsed_ms: u64) -> String {
    let total = elapsed_ms / 1000;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}
