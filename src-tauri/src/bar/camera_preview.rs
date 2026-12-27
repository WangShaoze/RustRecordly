// ---------------- 摄像头悬浮预览 ----------------
//
// 与录制条同属一个 Win32 消息线程；视频帧由独立 FFmpeg 进程输出 raw BGRA，
// 读帧线程写入共享缓冲后投递重绘消息。录制启动前必须停掉预览进程，避免
// dshow 摄像头被独占。窗口使用 WDA_EXCLUDEFROMCAPTURE，不会进入屏幕录像。

mod placement;
mod window;

use super::ffi::*;
use super::view::{config, APP_HANDLE};
use crate::process::{drain_stream, last_error_line, no_window};
use crate::AppState;
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::Manager;

const FRAME_W: i32 = 320;
const FRAME_H: i32 = 180;
const FRAME_BYTES: usize = FRAME_W as usize * FRAME_H as usize * 4;
const WM_PREVIEW_HIDE: u32 = WM_APP + 4;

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
    let mut child = preview_command(ffmpeg, device)
        .spawn()
        .map_err(|e| format!("无法启动摄像头预览：{e}"))?;
    let stderr = Arc::new(Mutex::new(String::new()));
    if let Some(stream) = child.stderr.take() {
        let sink = Arc::clone(&stderr);
        std::thread::spawn(move || drain_stream(stream, sink));
    }
    let stdout = take_stdout(&mut child)?;
    let child = Arc::new(Mutex::new(child));
    let stop = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(true));
    let reader_state = CaptureReader {
        device: device.to_owned(),
        stop: Arc::clone(&stop),
        running: Arc::clone(&running),
        stderr,
    };
    let reader = spawn_capture_reader(stdout, reader_state);
    crate::boot_log(&format!("camera preview started: {device}"));
    Ok(PreviewCapture {
        device: device.to_owned(),
        child,
        stop,
        running,
        reader: Some(reader),
    })
}

fn preview_command(ffmpeg: &Path, device: &str) -> Command {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-f")
        .arg("dshow")
        .arg("-i")
        .arg(format!("video={device}"))
        .arg("-an")
        .arg("-vf")
        .arg(preview_filter())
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
    no_window(&mut command);
    command
}

fn take_stdout(child: &mut Child) -> Result<ChildStdout, String> {
    match child.stdout.take() {
        Some(stdout) => Ok(stdout),
        None => {
            let _ = child.kill();
            let _ = child.wait();
            Err("无法读取摄像头预览帧".to_owned())
        }
    }
}

struct CaptureReader {
    device: String,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    stderr: Arc<Mutex<String>>,
}

fn spawn_capture_reader(stdout: ChildStdout, state: CaptureReader) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut stdout = stdout;
        let mut buffer = vec![0u8; FRAME_BYTES];
        loop {
            if state.stop.load(Ordering::SeqCst) {
                break;
            }
            match stdout.read_exact(&mut buffer) {
                Ok(()) => {
                    store_frame(&buffer);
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
        state.running.store(false, Ordering::SeqCst);
        if !state.stop.load(Ordering::SeqCst) {
            let message = last_error_line(&state.stderr.lock().unwrap());
            crate::boot_log(&format!(
                "camera preview stopped: {}: {message}",
                state.device
            ));
        }
    })
}

fn store_frame(buffer: &[u8]) {
    let mut frame = FRAME.lock().unwrap();
    if frame.len() != FRAME_BYTES {
        frame.resize(FRAME_BYTES, 0);
    }
    frame.copy_from_slice(buffer);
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

/// 在悬浮条消息线程中创建预览窗口（初始隐藏）。
pub(super) fn create() {
    window::create();
}

/// 摄像头录制进程（`-f rawvideo` 第二输出）逐帧读到缓冲后重绘预览窗。
/// 录制期间待机预览进程必须停掉（摄像头独占），画面改由这一路推流。
pub(crate) fn spawn_pipe_reader(mut stdout: impl Read + Send + 'static) -> Option<JoinHandle<()>> {
    Some(std::thread::spawn(move || {
        let mut buffer = vec![0u8; FRAME_BYTES];
        loop {
            if let Err(error) = stdout.read_exact(&mut buffer) {
                crate::boot_log(&format!("camera recording preview read failed: {error}"));
                break;
            }
            store_frame(&buffer);
            // 窗口可能还没显示（倒计时阶段）：照样把管道读空，避免 ffmpeg 写管道阻塞
            let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
            if !hwnd.is_null() {
                unsafe {
                    PostMessageW(hwnd, WM_CAMERA_FRAME, 0, 0);
                }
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
    show_preview(hwnd);
}

fn show_preview(hwnd: HWND) {
    let cfg = config().lock().unwrap().clone();
    let position = cfg.camera_position.clone();
    let target = placement::target_rect();
    let placement_key: PlacementKey = (
        position.clone(),
        target,
        cfg.camera_shape.clone(),
        cfg.camera_scale.to_bits(),
    );
    let placement_changed = LAST_PLACEMENT.lock().unwrap().as_ref() != Some(&placement_key);
    let was_visible = unsafe { IsWindowVisible(hwnd) != 0 };
    if placement_changed || !was_visible {
        if !was_visible {
            unsafe { SetWindowDisplayAffinity(hwnd, 0) };
        }
        placement::place_window(
            hwnd,
            placement::PreviewPlacement {
                position: &position,
                shape: &cfg.camera_shape,
                camera_scale: cfg.camera_scale,
                target,
            },
        );
        *LAST_PLACEMENT.lock().unwrap() = Some(placement_key);
    }
    apply_capture_exclusion(hwnd);
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
}

fn apply_capture_exclusion(hwnd: HWND) {
    // 正式录制始终排除桌面预览；仅独立演示模式允许显式关闭排除用于截图调试。
    if !super::view::DEMO.load(Ordering::SeqCst)
        || std::env::var("RECORDLY_NO_EXCLUDE_CAPTURE").is_err()
    {
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    }
}

/// 由悬浮条定时器驱动；device=None 表示当前状态不应显示或采集。
pub(super) fn sync(device: Option<String>) {
    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
    if hwnd.is_null() {
        return;
    }
    let Some(device) = device else {
        hide_preview(hwnd);
        return;
    };
    sync_capture(&device);
    show_preview(hwnd);
}

fn hide_preview(hwnd: HWND) {
    stop_capture();
    unsafe {
        if IsWindowVisible(hwnd) != 0 {
            ShowWindow(hwnd, SW_HIDE);
            SetWindowDisplayAffinity(hwnd, 0);
        }
    }
}

fn sync_capture(device: &str) {
    if !capture_needs_restart(device) {
        return;
    }
    stop_capture();
    if !should_attempt(device) {
        return;
    }
    *LAST_ATTEMPT.lock().unwrap() = Some((device.to_owned(), Instant::now()));
    if let Some(app) = APP_HANDLE.get() {
        let ffmpeg = app.state::<AppState>().ffmpeg.clone();
        match start_capture(&ffmpeg, device) {
            Ok(capture) => *CAPTURE.lock().unwrap() = Some(capture),
            Err(error) => crate::boot_log(&format!("camera preview start failed: {error}")),
        }
    }
}

fn capture_needs_restart(device: &str) -> bool {
    let capture = CAPTURE.lock().unwrap();
    capture
        .as_ref()
        .map(|capture| capture.device != device || !capture.running.load(Ordering::SeqCst))
        .unwrap_or(true)
}

fn should_attempt(device: &str) -> bool {
    let last = LAST_ATTEMPT.lock().unwrap();
    last.as_ref()
        .map(|(name, at)| name != device || at.elapsed() >= Duration::from_secs(2))
        .unwrap_or(true)
}

/// 录制进程启动前同步释放摄像头；pending 已设置，悬浮条不会立刻重启预览。
pub(crate) fn suspend() {
    stop_capture();
    let hwnd = PREVIEW_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe { SendMessageW(hwnd, WM_PREVIEW_HIDE, 0, 0) };
    }
}
