// ---------------- 摄像头悬浮预览 ----------------
//
// 与录制条同属一个 Win32 消息线程；视频帧由独立 FFmpeg 进程输出 raw BGRA，
// 读帧线程写入共享缓冲后投递重绘消息。录制启动前必须停掉预览进程，避免
// dshow 摄像头被独占。窗口使用 WDA_EXCLUDEFROMCAPTURE，不会进入屏幕录像。

use super::ffi::*;
use super::view::{config, APP_HANDLE};
use crate::process::{drain_stream, last_error_line, no_window};
use crate::AppState;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::Manager;

const FRAME_W: i32 = 320;
const FRAME_H: i32 = 180;
const FRAME_BYTES: usize = FRAME_W as usize * FRAME_H as usize * 4;
const WM_PREVIEW_HIDE: u32 = WM_APP + 4;
const SRCCOPY: u32 = 0x00CC_0020;
const HALFTONE: i32 = 4;

static PREVIEW_HWND: AtomicIsize = AtomicIsize::new(0);
static FRAME: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static CAPTURE: Mutex<Option<PreviewCapture>> = Mutex::new(None);
static LAST_ATTEMPT: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// 上次自动摆放使用的「位置 + 目标矩形 + 形状 + 缩放」，自由拖动时不反复抢位置。
type PlacementKey = (String, (i32, i32, i32, i32), String, u32);
static LAST_PLACEMENT: Mutex<Option<PlacementKey>> = Mutex::new(None);

struct PreviewCapture {
    device: String,
    child: Arc<Mutex<Child>>,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
}

impl PreviewCapture {
    fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        drop(child);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// 预览帧的缩放/补边滤镜（待机预览与录制中旁路推流共用，尺寸必须一致）
pub(crate) fn preview_filter() -> String {
    format!(
        "scale={FRAME_W}:{FRAME_H}:force_original_aspect_ratio=decrease,pad={FRAME_W}:{FRAME_H}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1"
    )
}

fn start_capture(ffmpeg: &Path, device: &str) -> Result<PreviewCapture, String> {
    let filter = preview_filter();
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-f")
        .arg("dshow")
        .arg("-i")
        .arg(format!("video={device}"))
        .arg("-an")
        .arg("-vf")
        .arg(filter)
        .arg("-r")
        .arg("15")
        .arg("-pix_fmt")
        .arg("bgra")
        .arg("-f")
        .arg("rawvideo")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动摄像头预览：{e}"))?;
    let stderr = Arc::new(Mutex::new(String::new()));
    if let Some(stream) = child.stderr.take() {
        let sink = Arc::clone(&stderr);
        std::thread::spawn(move || drain_stream(stream, sink));
    }
    let mut stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("无法读取摄像头预览帧".to_owned());
        }
    };
    let child = Arc::new(Mutex::new(child));
    let stop = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(true));
    let thread_stop = Arc::clone(&stop);
    let thread_running = Arc::clone(&running);
    let thread_device = device.to_owned();
    let reader = std::thread::spawn(move || {
        let mut buffer = vec![0u8; FRAME_BYTES];
        loop {
            if thread_stop.load(Ordering::SeqCst) {
                break;
            }
            match stdout.read_exact(&mut buffer) {
                Ok(()) => {
                    {
                        let mut frame = FRAME.lock().unwrap();
                        if frame.len() != FRAME_BYTES {
                            frame.resize(FRAME_BYTES, 0);
                        }
                        frame.copy_from_slice(&buffer);
                    }
                    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
                    if hwnd.is_null() {
                        break;
                    }
                    unsafe {
                        PostMessageW(hwnd, WM_CAMERA_FRAME, 0, 0);
                    }
                }
                Err(_) => break,
            }
        }
        thread_running.store(false, Ordering::SeqCst);
        if !thread_stop.load(Ordering::SeqCst) {
            let message = last_error_line(&stderr.lock().unwrap());
            crate::boot_log(&format!(
                "camera preview stopped: {thread_device}: {message}"
            ));
        }
    });
    crate::boot_log(&format!("camera preview started: {device}"));
    Ok(PreviewCapture {
        device: device.to_owned(),
        child,
        stop,
        running,
        reader: Some(reader),
    })
}

fn stop_capture() {
    if let Some(capture) = CAPTURE.lock().unwrap().take() {
        capture.stop();
    }
}

fn scale_of(hwnd: HWND) -> f32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }
}

/// 预览位置相对实际录制目标计算：窗口录制用窗口矩形，否则用选中的显示器。
fn target_rect() -> (i32, i32, i32, i32) {
    let cfg = config().lock().unwrap().clone();
    if let Some((hwnd, _)) = cfg.window {
        let mut rc = RECT::new(0, 0, 0, 0);
        if unsafe { GetWindowRect(hwnd as HWND, &mut rc) } != 0 && rc.width() > 0 && rc.height() > 0
        {
            return (rc.left, rc.top, rc.right, rc.bottom);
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
            let p = monitor.position();
            let s = monitor.size();
            return (p.x, p.y, p.x + s.width as i32, p.y + s.height as i32);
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

fn apply_shape_region(hwnd: HWND, shape: &str, w: i32, h: i32) {
    let rgn = unsafe {
        match shape {
            "rect" => CreateRectRgn(0, 0, w + 1, h + 1),
            "circle" => CreateEllipticRgn(0, 0, w + 1, h + 1),
            _ => {
                let corner = (h as f32 * 0.12).round().max(8.0) as i32;
                CreateRoundRectRgn(0, 0, w + 1, h + 1, corner * 2, corner * 2)
            }
        }
    };
    if !rgn.is_null() {
        unsafe { SetWindowRgn(hwnd, rgn, 1) };
    }
}

fn place_window(
    hwnd: HWND,
    position: &str,
    shape: &str,
    camera_scale: f32,
    target: (i32, i32, i32, i32),
) {
    let scale = scale_of(hwnd);
    let (w, h) = preview_size(hwnd, shape, camera_scale);
    let margin = (20.0 * scale).round() as i32;
    let (left, top, right, bottom) = target;
    let x = if position.ends_with("Left") {
        left + margin
    } else if position.ends_with("Right") {
        right - w - margin
    } else {
        left + (right - left - w) / 2
    };
    let y = if position.starts_with("top") {
        top + margin
    } else if position.starts_with("bottom") {
        bottom - h - margin
    } else {
        top + (bottom - top - h) / 2
    };
    let x = x.clamp(left, (right - w).max(left));
    let y = y.clamp(top, (bottom - h).max(top));
    apply_shape_region(hwnd, shape, w, h);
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

fn finish_drag(hwnd: HWND) {
    let mut rc = RECT::new(0, 0, 0, 0);
    if unsafe { GetWindowRect(hwnd, &mut rc) } == 0 {
        return;
    }
    let target = target_rect();
    let mut cfg = config().lock().unwrap();
    let (expected_w, expected_h) = preview_size(hwnd, &cfg.camera_shape, cfg.camera_scale);
    if (rc.width() - expected_w).abs() > 2 || (rc.height() - expected_h).abs() > 2 {
        let base_w = if cfg.camera_shape == "circle" {
            FRAME_H
        } else {
            FRAME_W
        };
        cfg.camera_scale = (rc.width() as f32 / (base_w as f32 * scale_of(hwnd))).clamp(0.6, 1.8);
    }
    let position = nearest_position(rc.left + rc.width() / 2, rc.top + rc.height() / 2, target);
    cfg.camera_position = position.clone();
    *LAST_PLACEMENT.lock().unwrap() = Some((
        position,
        target,
        cfg.camera_shape.clone(),
        cfg.camera_scale.to_bits(),
    ));
    drop(cfg);
    apply_shape_region(
        hwnd,
        &config().lock().unwrap().camera_shape,
        rc.width(),
        rc.height(),
    );
    if let Some(app) = APP_HANDLE.get() {
        super::window::emit_settings(app);
    }
}

/// 在悬浮条消息线程中创建预览窗口（初始隐藏）。
pub(super) fn create() {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class_name = wide("RecordlyCameraPreview");
        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfn_wndproc: Some(preview_wndproc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);
        let title = wide("Recordly Camera Preview");
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            FRAME_W,
            FRAME_H,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            crate::boot_log("camera preview window create failed");
            return;
        }
        PREVIEW_HWND.store(hwnd as isize, Ordering::SeqCst);
    }
}

/// 摄像头录制进程（`-f rawvideo` 第二输出）逐帧读到缓冲后重绘预览窗。
/// 录制期间待机预览进程必须停掉（摄像头独占），画面改由这一路推流。
pub(crate) fn spawn_pipe_reader(
    mut stdout: impl Read + Send + 'static,
) -> Option<JoinHandle<()>> {
    Some(std::thread::spawn(move || {
        let mut buffer = vec![0u8; FRAME_BYTES];
        loop {
            match stdout.read_exact(&mut buffer) {
                Ok(()) => {
                    {
                        let mut frame = FRAME.lock().unwrap();
                        if frame.len() != FRAME_BYTES {
                            frame.resize(FRAME_BYTES, 0);
                        }
                        frame.copy_from_slice(&buffer);
                    }
                    // 窗口可能还没显示（倒计时阶段）：照样把管道读空，避免 ffmpeg 写管道阻塞
                    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
                    if !hwnd.is_null() {
                        unsafe {
                            PostMessageW(hwnd, WM_CAMERA_FRAME, 0, 0);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }))
}

/// 录制中：由摄像头录制进程供帧，预览窗只负责摆放与显示。
pub(super) fn show_recording() {
    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
    if hwnd.is_null() {
        return;
    }
    // 待机预览进程必须先释放摄像头，否则录制进程打不开设备
    stop_capture();
    let cfg = config().lock().unwrap().clone();
    let position = cfg.camera_position.clone();
    let target = target_rect();
    let placement: PlacementKey = (
        position.clone(),
        target,
        cfg.camera_shape.clone(),
        cfg.camera_scale.to_bits(),
    );
    let placement_changed = LAST_PLACEMENT.lock().unwrap().as_ref() != Some(&placement);
    let was_visible = unsafe { IsWindowVisible(hwnd) != 0 };
    if placement_changed || !was_visible {
        if !was_visible {
            unsafe { SetWindowDisplayAffinity(hwnd, 0) };
        }
        place_window(hwnd, &position, &cfg.camera_shape, cfg.camera_scale, target);
        *LAST_PLACEMENT.lock().unwrap() = Some(placement);
    }
    if !super::view::DEMO.load(Ordering::SeqCst)
        || std::env::var("RECORDLY_NO_EXCLUDE_CAPTURE").is_err()
    {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
}

/// 由悬浮条定时器驱动；device=None 表示当前状态不应显示或采集。
pub(super) fn sync(device: Option<String>) {
    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
    if hwnd.is_null() {
        return;
    }
    let Some(device) = device else {
        stop_capture();
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                ShowWindow(hwnd, SW_HIDE);
                SetWindowDisplayAffinity(hwnd, 0);
            }
        }
        return;
    };

    let needs_restart = {
        let capture = CAPTURE.lock().unwrap();
        capture
            .as_ref()
            .map(|c| c.device != device || !c.running.load(Ordering::SeqCst))
            .unwrap_or(true)
    };
    if needs_restart {
        stop_capture();
        let should_attempt = {
            let last = LAST_ATTEMPT.lock().unwrap();
            last.as_ref()
                .map(|(name, at)| name != &device || at.elapsed() >= Duration::from_secs(2))
                .unwrap_or(true)
        };
        if should_attempt {
            *LAST_ATTEMPT.lock().unwrap() = Some((device.clone(), Instant::now()));
            if let Some(app) = APP_HANDLE.get() {
                let ffmpeg = app.state::<AppState>().ffmpeg.clone();
                match start_capture(&ffmpeg, &device) {
                    Ok(capture) => *CAPTURE.lock().unwrap() = Some(capture),
                    Err(e) => crate::boot_log(&format!("camera preview start failed: {e}")),
                }
            }
        }
    }

    let cfg = config().lock().unwrap().clone();
    let position = cfg.camera_position.clone();
    let target = target_rect();
    let placement: PlacementKey = (
        position.clone(),
        target,
        cfg.camera_shape.clone(),
        cfg.camera_scale.to_bits(),
    );
    let placement_changed = LAST_PLACEMENT.lock().unwrap().as_ref() != Some(&placement);
    let was_visible = unsafe { IsWindowVisible(hwnd) != 0 };
    if placement_changed || !was_visible {
        if !was_visible {
            unsafe { SetWindowDisplayAffinity(hwnd, 0) };
        }
        place_window(hwnd, &position, &cfg.camera_shape, cfg.camera_scale, target);
        *LAST_PLACEMENT.lock().unwrap() = Some(placement);
    }
    // 正式录制始终排除桌面预览；仅独立演示模式允许显式关闭排除用于截图调试。
    if !super::view::DEMO.load(Ordering::SeqCst)
        || std::env::var("RECORDLY_NO_EXCLUDE_CAPTURE").is_err()
    {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
}

/// 录制进程启动前同步释放摄像头；pending 已设置，悬浮条不会立刻重启预览。
pub(crate) fn suspend() {
    stop_capture();
    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe { SendMessageW(hwnd, WM_PREVIEW_HIDE, 0, 0) };
    }
}

fn is_resize_corner(hwnd: HWND, x: i32, y: i32) -> bool {
    let mut rc = RECT::new(0, 0, 0, 0);
    if unsafe { GetWindowRect(hwnd, &mut rc) } == 0 {
        return false;
    }
    let handle = (12.0 * scale_of(hwnd)).round() as i32;
    x >= rc.right - handle && x <= rc.right && y >= rc.bottom - handle && y <= rc.bottom
}

unsafe extern "system" fn preview_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_PREVIEW_HIDE => {
            ShowWindow(hwnd, SW_HIDE);
            SetWindowDisplayAffinity(hwnd, 0);
            0
        }
        WM_CAMERA_FRAME => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_NCHITTEST => {
            let x = (lparam & 0xffff) as i16 as i32;
            let y = ((lparam >> 16) & 0xffff) as i16 as i32;
            if is_resize_corner(hwnd, x, y) {
                HTBOTTOMRIGHT
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_SETCURSOR => {
            let mut pt = POINT::new(0, 0);
            GetCursorPos(&mut pt);
            if is_resize_corner(hwnd, pt.x, pt.y) {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZENWSE));
                1
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_SIZING => {
            let rc = &mut *(lparam as *mut RECT);
            let cfg = config().lock().unwrap().clone();
            let base_w = if cfg.camera_shape == "circle" {
                FRAME_H
            } else {
                FRAME_W
            };
            let dpi = scale_of(hwnd);
            let min_w = (base_w as f32 * dpi * 0.6).round() as i32;
            let max_w = (base_w as f32 * dpi * 1.8).round() as i32;
            let w = rc.width().clamp(min_w, max_w);
            let h = (w as i64 * FRAME_H as i64 / base_w as i64) as i32;
            rc.right = rc.left + w;
            rc.bottom = rc.top + h;
            1
        }
        WM_SIZE => {
            let mut rc = RECT::new(0, 0, 0, 0);
            GetClientRect(hwnd, &mut rc);
            let shape = config().lock().unwrap().camera_shape.clone();
            apply_shape_region(hwnd, &shape, rc.width(), rc.height());
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::new(0, 0, FRAME_W, FRAME_H);
            GetWindowRect(hwnd, &mut rc);
            let info = BITMAPINFO {
                header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: FRAME_W,
                    bi_height: -FRAME_H,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: FRAME_BYTES as u32,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                colors: [0],
            };
            let frame = FRAME.lock().unwrap();
            if frame.len() == FRAME_BYTES {
                let circle = config().lock().unwrap().camera_shape == "circle";
                let (src_x, src_w) = if circle {
                    ((FRAME_W - FRAME_H) / 2, FRAME_H)
                } else {
                    (0, FRAME_W)
                };
                SetStretchBltMode(hdc, HALFTONE);
                StretchDIBits(
                    hdc,
                    0,
                    0,
                    rc.width(),
                    rc.height(),
                    src_x,
                    0,
                    src_w,
                    FRAME_H,
                    frame.as_ptr() as *const std::ffi::c_void,
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            } else {
                let client = RECT::new(0, 0, rc.width(), rc.height());
                let brush = CreateSolidBrush(0x0018_202C);
                FillRect(hdc, &client, brush);
                DeleteObject(brush);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0);
            0
        }
        WM_EXITSIZEMOVE => {
            finish_drag(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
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
