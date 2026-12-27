use super::super::ffi::*;
use super::super::view::{hit_test, BarAction, Layout};
use std::path::PathBuf;

/// 位置记忆文件（%LOCALAPPDATA%\<identifier>\bar-pos.txt）
const POS_FILE: &str = "bar-pos.txt";

pub(super) fn scale_of(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }
}

pub(super) fn current_affinity(hwnd: HWND) -> u32 {
    let mut val = 0u32;
    unsafe {
        GetWindowDisplayAffinity(hwnd, &mut val);
    }
    val
}

pub(super) fn work_area() -> RECT {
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

pub(super) fn save_pos(x: i32, y: i32) {
    if let Some(f) = pos_file() {
        let _ = std::fs::write(f, format!("{x},{y}"));
    }
}

#[derive(Clone, Copy)]
pub(super) struct WindowSize {
    pub(super) width: i32,
    pub(super) height: i32,
}

/// 把目标矩形限制在工作区内，避免记忆位置落在已拔掉的显示器上
pub(super) fn clamp_to_work(x: i32, y: i32, size: WindowSize, work: RECT) -> (i32, i32) {
    let max_x = (work.right - size.width).max(work.left);
    let max_y = (work.bottom - size.height).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

pub(super) fn initial_position(size: WindowSize, scale: f32, work: RECT) -> (i32, i32) {
    // 位置：优先使用上次拖拽保存的位置，否则底部居中（距工作区底部 36px）
    let (x, y) = load_pos().unwrap_or_else(|| {
        (
            work.left + (work.width() - size.width) / 2,
            work.bottom - size.height - (36.0 * scale).round() as i32,
        )
    });
    clamp_to_work(x, y, size, work)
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

pub(super) fn hover_action(hwnd: HWND, layout: &Layout, scale: f32) -> Option<BarAction> {
    let (lx, ly) = cursor_client(hwnd, scale)?;
    hit_test(layout, lx, ly)
}

/// 按胶囊 + 下拉菜单的并集设置窗口区域（窗口不透明，圆角靠区域裁切）
pub(super) fn apply_region(hwnd: HWND, layout: &Layout, scale: f32) {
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
