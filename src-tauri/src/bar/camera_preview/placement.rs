use super::super::ffi::*;
use super::super::view::{config, APP_HANDLE};
use super::{scale_of, PlacementKey, FRAME_H, FRAME_W, LAST_PLACEMENT};

/// 预览位置相对实际录制目标计算：窗口录制用窗口矩形，否则用选中的显示器。
pub(super) fn target_rect() -> (i32, i32, i32, i32) {
    let cfg = config().lock().unwrap().clone();
    if let Some((hwnd, _)) = cfg.window {
        let mut rect = RECT::new(0, 0, 0, 0);
        if unsafe { GetWindowRect(hwnd as HWND, &mut rect) } != 0
            && rect.width() > 0
            && rect.height() > 0
        {
            return (rect.left, rect.top, rect.right, rect.bottom);
        }
    }
    if let Some(app) = APP_HANDLE.get() {
        let primary = app.primary_monitor().ok().flatten();
        let monitors = app.available_monitors().unwrap_or_default();
        let monitor = match cfg.display {
            Some(index) => monitors.get(index).cloned(),
            None => primary.or_else(|| monitors.first().cloned()),
        };
        if let Some(monitor) = monitor {
            let position = monitor.position();
            let size = monitor.size();
            return (
                position.x,
                position.y,
                position.x + size.width as i32,
                position.y + size.height as i32,
            );
        }
    }
    let mut work = RECT::new(0, 0, 1920, 1080);
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut work as *mut RECT as *mut std::ffi::c_void,
            0,
        );
    }
    (work.left, work.top, work.right, work.bottom)
}

fn nearest_position(center_x: i32, center_y: i32, target: (i32, i32, i32, i32)) -> String {
    let (left, top, right, bottom) = target;
    let width = (right - left).max(1) as i64;
    let height = (bottom - top).max(1) as i64;
    let x = (center_x - left).clamp(0, width as i32) as i64;
    let y = (center_y - top).clamp(0, height as i32) as i64;
    let column = if x * 3 < width {
        0
    } else if x * 3 < width * 2 {
        1
    } else {
        2
    };
    let row = if y * 3 < height {
        0
    } else if y * 3 < height * 2 {
        1
    } else {
        2
    };
    const POSITIONS: [[&str; 3]; 3] = [
        ["topLeft", "topCenter", "topRight"],
        ["middleLeft", "middleCenter", "middleRight"],
        ["bottomLeft", "bottomCenter", "bottomRight"],
    ];
    POSITIONS[row][column].to_owned()
}

fn preview_size(hwnd: HWND, shape: &str, camera_scale: f32) -> (i32, i32) {
    let dpi = scale_of(hwnd);
    let base_w = if shape == "circle" { FRAME_H } else { FRAME_W };
    (
        (base_w as f32 * dpi * camera_scale).round().max(32.0) as i32,
        (FRAME_H as f32 * dpi * camera_scale).round().max(32.0) as i32,
    )
}

pub(super) fn apply_shape_region(hwnd: HWND, shape: &str, w: i32, h: i32) {
    let region = unsafe {
        match shape {
            "rect" => CreateRectRgn(0, 0, w + 1, h + 1),
            "circle" => CreateEllipticRgn(0, 0, w + 1, h + 1),
            _ => {
                let corner = (h as f32 * 0.12).round().max(8.0) as i32;
                CreateRoundRectRgn(0, 0, w + 1, h + 1, corner * 2, corner * 2)
            }
        }
    };
    if !region.is_null() {
        unsafe { SetWindowRgn(hwnd, region, 1) };
    }
}

pub(super) struct PreviewPlacement<'a> {
    pub(super) position: &'a str,
    pub(super) shape: &'a str,
    pub(super) camera_scale: f32,
    pub(super) target: (i32, i32, i32, i32),
}

pub(super) fn place_window(hwnd: HWND, placement: PreviewPlacement<'_>) {
    let scale = scale_of(hwnd);
    let (w, h) = preview_size(hwnd, placement.shape, placement.camera_scale);
    let margin = (20.0 * scale).round() as i32;
    let (left, top, right, bottom) = placement.target;
    let x = if placement.position.ends_with("Left") {
        left + margin
    } else if placement.position.ends_with("Right") {
        right - w - margin
    } else {
        left + (right - left - w) / 2
    };
    let y = if placement.position.starts_with("top") {
        top + margin
    } else if placement.position.starts_with("bottom") {
        bottom - h - margin
    } else {
        top + (bottom - top - h) / 2
    };
    let x = x.clamp(left, (right - w).max(left));
    let y = y.clamp(top, (bottom - h).max(top));
    apply_shape_region(hwnd, placement.shape, w, h);
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST_CONST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

pub(super) fn finish_drag(hwnd: HWND) {
    let mut rect = RECT::new(0, 0, 0, 0);
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let target = target_rect();
    let mut cfg = config().lock().unwrap();
    let (expected_w, expected_h) = preview_size(hwnd, &cfg.camera_shape, cfg.camera_scale);
    if (rect.width() - expected_w).abs() > 2 || (rect.height() - expected_h).abs() > 2 {
        let base_w = if cfg.camera_shape == "circle" {
            FRAME_H
        } else {
            FRAME_W
        };
        cfg.camera_scale = (rect.width() as f32 / (base_w as f32 * scale_of(hwnd))).clamp(0.6, 1.8);
    }
    let position = nearest_position(
        rect.left + rect.width() / 2,
        rect.top + rect.height() / 2,
        target,
    );
    cfg.camera_position = position.clone();
    let placement: PlacementKey = (
        position,
        target,
        cfg.camera_shape.clone(),
        cfg.camera_scale.to_bits(),
    );
    *LAST_PLACEMENT.lock().unwrap() = Some(placement);
    drop(cfg);
    apply_shape_region(
        hwnd,
        &config().lock().unwrap().camera_shape,
        rect.width(),
        rect.height(),
    );
    if let Some(app) = APP_HANDLE.get() {
        super::super::window::emit_settings(app);
    }
}

#[cfg(test)]
mod tests {
    use super::nearest_position;

    #[test]
    fn drag_position_maps_to_nine_grid() {
        let target = (0, 0, 1920, 1080);
        assert_eq!(nearest_position(20, 20, target), "topLeft");
        assert_eq!(nearest_position(960, 20, target), "topCenter");
        assert_eq!(nearest_position(1900, 1060, target), "bottomRight");
        assert_eq!(nearest_position(960, 540, target), "middleCenter");
        assert_eq!(nearest_position(10, 1060, target), "bottomLeft");
    }
}
