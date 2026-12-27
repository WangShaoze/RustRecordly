use crate::diagnostics::{
    find_loopback_device_for_output, is_loopback_name, probe_dshow_devices, AudioDevices,
};
use crate::paths::videos_dir;
use crate::process::{boot_log, no_window};
use crate::recording::{CameraOverlay, RecordConfig, RecordMode, RecordingSession};
use crate::state::{AppState, PendingStart};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, State};

/// 主显示器在虚拟桌面中的物理像素矩形（多屏时默认只录主屏，
/// 录整个虚拟桌面既慢又会带进第二块屏）
pub(crate) fn primary_monitor_rect(app: &AppHandle) -> (i32, i32, u32, u32) {
    match app.primary_monitor().ok().flatten() {
        Some(m) => {
            let p = m.position();
            let s = m.size();
            (p.x, p.y, s.width, s.height)
        }
        None => (0, 0, 1920, 1080),
    }
}

/// 窗口在屏幕上的矩形（物理像素），窗口已关闭/最小化时返回 None
fn window_frame(hwnd: isize) -> Option<crate::bar::ffi::RECT> {
    let mut rc = crate::bar::ffi::RECT::new(0, 0, 0, 0);
    let ok = unsafe { crate::bar::ffi::GetWindowRect(hwnd as crate::bar::ffi::HWND, &mut rc) };
    (ok != 0 && rc.width() > 0 && rc.height() > 0).then_some(rc)
}

/// 预检：gdigrab 能否从该窗口拿到帧。
/// 少数 GPU 合成窗口（例如部分 Electron/Chromium 外壳）hwnd 采集会永远没有帧，
/// 这时回退到「桌面裁剪窗口区域」，保证一定能录到画面。
fn probe_window_frames(ffmpeg: &Path, hwnd: isize) -> bool {
    let mut cmd = std::process::Command::new(ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("gdigrab")
        .arg("-framerate")
        .arg("10")
        .arg("-draw_mouse")
        .arg("0")
        .arg("-i")
        .arg(format!("hwnd=0x{:x}", hwnd as usize))
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("null")
        .arg("-")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    no_window(&mut cmd);
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    for _ in 0..30 {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// 虚拟桌面区域：(x, y, width, height)，均为物理像素
type DesktopRegion = (i32, i32, u32, u32);

/// 采集模式及桌面坐标、ddagrab 输出之间的对应关系
struct CapturePlacement {
    mode: RecordMode,
    origin: (i32, i32),
    output_idx: usize,
}

/// 按「虚拟桌面坐标区域」生成采集模式（自动定位所在显示器与 ddagrab 偏移）
fn region_mode(app: &AppHandle, region: DesktopRegion) -> CapturePlacement {
    let (x, y, w, h) = region;
    let (mut idx, mut ox, mut oy) = (0usize, x, y);
    if let Ok(monitors) = app.available_monitors() {
        let center_x = x + w as i32 / 2;
        let center_y = y + h as i32 / 2;
        for (index, monitor) in monitors.iter().enumerate() {
            let position = monitor.position();
            let size = monitor.size();
            let contains_center = center_x >= position.x
                && center_x < position.x + size.width as i32
                && center_y >= position.y
                && center_y < position.y + size.height as i32;
            if contains_center {
                // 主显示器统一映射为 DXGI output 0，其余按枚举顺序近似映射
                let primary = primary_monitor_rect(app);
                idx = if position.x == primary.0 && position.y == primary.1 {
                    0
                } else {
                    index
                };
                ox = x - position.x;
                oy = y - position.y;
                break;
            }
        }
    }
    CapturePlacement {
        mode: RecordMode::Screen { x: ox, y: oy, w, h },
        origin: (x, y),
        output_idx: idx,
    }
}

/// 可选显示器列表（供录制源选择使用）
#[derive(Serialize, Clone)]
pub(crate) struct DisplayInfo {
    index: usize,
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    primary: bool,
}

#[tauri::command]
pub(crate) fn list_displays(app: AppHandle) -> Vec<DisplayInfo> {
    let primary = app.primary_monitor().ok().flatten();
    let mut out = Vec::new();
    if let Ok(monitors) = app.available_monitors() {
        for (i, m) in monitors.iter().enumerate() {
            let p = m.position();
            let s = m.size();
            let is_primary = primary
                .as_ref()
                .map(|pm| pm.name() == m.name() && pm.size() == m.size())
                .unwrap_or(false);
            out.push(DisplayInfo {
                index: i,
                name: m
                    .name()
                    .map(|s| s.to_owned())
                    .unwrap_or_else(|| format!("显示器 {}", i + 1)),
                x: p.x,
                y: p.y,
                width: s.width,
                height: s.height,
                primary: is_primary,
            });
        }
    }
    out
}

/// 录制启动参数：Tauri 命令与原生悬浮条共用
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartParams {
    pub(crate) fps: u32,
    pub(crate) region_enabled: bool,
    pub(crate) region: Option<Vec<i32>>,
    pub(crate) mic: bool,
    pub(crate) mic_device: Option<String>,
    /// 是否采集系统声音（走 dshow 回环设备，如「立体声混音 / What U Hear」）
    pub(crate) system_audio: bool,
    /// 用户选择的 WASAPI 输出端点友好名（用于匹配同一声卡的回环输入）
    pub(crate) system_audio_device: Option<String>,
    /// 是否叠加摄像头画中画
    pub(crate) camera: bool,
    /// 指定摄像头设备（None = 第一个可用）
    pub(crate) camera_device: Option<String>,
    pub(crate) camera_position: Option<String>,
    pub(crate) camera_shape: Option<String>,
    pub(crate) camera_scale: Option<f32>,
    pub(crate) quality: Option<String>,
    pub(crate) countdown: u32,
    pub(crate) display: Option<usize>,
    /// 按窗口录制（窗口句柄）
    pub(crate) window: Option<isize>,
}

/// 开始录制：先在后端完成倒计时，再拉起 ffmpeg。
/// 倒计时必须由后端驱动——倒计时期间主窗口是隐藏的，WebView2 会节流隐藏页面的
/// setTimeout，前端计时器一旦被冻住，录制就永远启动不了。
#[tauri::command(async)]
pub(crate) fn start_recording(
    params: StartParams,
    app: AppHandle,
    state: State<AppState>,
) -> Result<String, String> {
    begin_recording(&app, state.inner(), params)
}

/// 真正启动录制的实现：原生悬浮条（待机态红色录制钮）也直接调用这里
pub(crate) fn begin_recording(
    app: &AppHandle,
    state: &AppState,
    params: StartParams,
) -> Result<String, String> {
    let placement = select_capture(app, &state.ffmpeg, &params)?;
    let devices = resolve_devices(&state.ffmpeg, &params)?;
    let project = prepare_project(placement, devices, &params)?;
    run_countdown(state, params.countdown)?;
    start_session(state, project)
}

/// 窗口优先于区域，区域优先于显示器，保持录制源选择的既有优先级
fn select_capture(
    app: &AppHandle,
    ffmpeg: &Path,
    params: &StartParams,
) -> Result<CapturePlacement, String> {
    if let Some(hwnd) = params.window {
        return select_window_capture(app, ffmpeg, hwnd);
    }
    if params.region_enabled {
        return Ok(select_region_capture(app, params.region.as_deref()));
    }
    Ok(select_display_capture(app, params.display))
}

/// 优先 gdigrab 窗口采集；抓不到 GPU 合成窗口时回退为桌面裁剪
fn select_window_capture(
    app: &AppHandle,
    ffmpeg: &Path,
    hwnd: isize,
) -> Result<CapturePlacement, String> {
    let frame =
        window_frame(hwnd).ok_or_else(|| "找不到要录制的窗口（可能已关闭或最小化）".to_owned())?;
    let (w, h) = (frame.width().max(2) as u32, frame.height().max(2) as u32);
    if probe_window_frames(ffmpeg, hwnd) {
        boot_log(&format!(
            "window capture (gdigrab): hwnd=0x{hwnd:x} {w}x{h} at ({},{})",
            frame.left, frame.top
        ));
        return Ok(CapturePlacement {
            mode: RecordMode::Window { hwnd, w, h },
            origin: (frame.left, frame.top),
            output_idx: 0,
        });
    }
    boot_log(&format!(
        "window capture fallback to desktop crop: hwnd=0x{hwnd:x} {w}x{h}"
    ));
    Ok(region_mode(app, (frame.left, frame.top, w, h)))
}

fn select_region_capture(app: &AppHandle, region: Option<&[i32]>) -> CapturePlacement {
    let region = region.unwrap_or(&[0, 0, 1280, 720]);
    region_mode(
        app,
        (
            region[0],
            region[1],
            region[2].max(2) as u32,
            region[3].max(2) as u32,
        ),
    )
}

fn select_display_capture(app: &AppHandle, display: Option<usize>) -> CapturePlacement {
    // 指定显示器；缺省或索引失效时使用主显示器
    let monitor = display.and_then(|index| app.available_monitors().ok()?.get(index).cloned());
    let (x, y, w, h) = match monitor {
        Some(monitor) => {
            let position = monitor.position();
            let size = monitor.size();
            (position.x, position.y, size.width, size.height)
        }
        None => primary_monitor_rect(app),
    };
    let primary = primary_monitor_rect(app);
    let output_idx = if x == primary.0 && y == primary.1 {
        0
    } else {
        display.unwrap_or(0)
    };
    boot_log(&format!(
        "capture rect: {x},{y} {w}x{h} (ddagrab output {output_idx})"
    ));
    CapturePlacement {
        mode: RecordMode::Screen { x: 0, y: 0, w, h },
        origin: (x, y),
        output_idx,
    }
}

struct ResolvedDevices {
    mic_device: Option<String>,
    system_audio_device: Option<String>,
    camera: Option<CameraOverlay>,
}

/// 三类设备共享一次 dshow 探测，避免重复拉起 FFmpeg
fn resolve_devices(ffmpeg: &Path, params: &StartParams) -> Result<ResolvedDevices, String> {
    let devices = if params.mic || params.system_audio || params.camera {
        probe_dshow_devices(ffmpeg)
    } else {
        AudioDevices {
            microphones: Vec::new(),
            cameras: Vec::new(),
        }
    };
    let mic_device = if params.mic {
        select_microphone(params.mic_device.as_deref(), &devices.microphones)
    } else {
        None
    };
    let system_audio_device = params
        .system_audio
        .then(|| select_loopback(params.system_audio_device.as_deref(), &devices.microphones))
        .transpose()?;
    let camera = params
        .camera
        .then(|| select_camera(params, &devices.cameras))
        .transpose()?;
    Ok(ResolvedDevices {
        mic_device,
        system_audio_device,
        camera,
    })
}

fn select_microphone(requested: Option<&str>, microphones: &[String]) -> Option<String> {
    requested
        .filter(|device| !device.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            microphones
                .iter()
                .find(|device| !is_loopback_name(device))
                .cloned()
        })
}

/// 回环设备名字因声卡而异，必须按常见命名嗅探，否则用户只会得到「没声音」
fn select_loopback(output: Option<&str>, microphones: &[String]) -> Result<String, String> {
    let device = find_loopback_device_for_output(microphones, output).ok_or_else(|| {
        "未检测到系统声音回环设备：请在「声音设置 → 录制」中启用「立体声混音 / Stereo Mix」，或安装虚拟音频设备后再试".to_owned()
    })?;
    boot_log(&format!(
        "system audio loopback: {device} (selected output: {output:?})"
    ));
    Ok(device)
}

fn select_camera(params: &StartParams, cameras: &[String]) -> Result<CameraOverlay, String> {
    // 优先用户指定的摄像头，否则取第一个可用设备
    let device = params
        .camera_device
        .as_deref()
        .filter(|device| !device.trim().is_empty())
        .and_then(|requested| cameras.iter().find(|camera| camera.as_str() == requested))
        .cloned()
        .or_else(|| cameras.first().cloned())
        .ok_or_else(|| "未检测到摄像头设备".to_owned())?;
    let position = params
        .camera_position
        .as_deref()
        .filter(|position| !position.trim().is_empty())
        .unwrap_or("bottomRight")
        .to_owned();
    let shape = params
        .camera_shape
        .as_deref()
        .filter(|shape| ["round", "rect", "circle"].contains(shape))
        .unwrap_or("round")
        .to_owned();
    let scale = params
        .camera_scale
        .filter(|scale| scale.is_finite())
        .unwrap_or(1.0)
        .clamp(0.6, 1.8);
    boot_log(&format!(
        "camera overlay: {device} at {position}, shape={shape}, scale={scale}"
    ));
    Ok(CameraOverlay {
        device,
        position,
        shape,
        scale,
    })
}

struct RecordingProject {
    config: RecordConfig,
    project_dir: PathBuf,
}

/// 每次录制对应一个项目文件夹（screen / camera / mic / system / cursor + project.recordly）
fn prepare_project(
    placement: CapturePlacement,
    devices: ResolvedDevices,
    params: &StartParams,
) -> Result<RecordingProject, String> {
    let crf = match params.quality.as_deref().unwrap_or("standard") {
        "high" => 18,
        "draft" => 28,
        _ => 23,
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let project_dir = videos_dir().join(format!("recording-{stamp}"));
    std::fs::create_dir_all(&project_dir).map_err(|error| format!("创建项目目录失败：{error}"))?;
    let config = RecordConfig {
        mode: placement.mode,
        origin_x: placement.origin.0,
        origin_y: placement.origin.1,
        output_idx: placement.output_idx,
        fps: params.fps.clamp(1, 120),
        mic_device: devices.mic_device,
        system_audio_device: devices.system_audio_device,
        camera: devices.camera,
        crf,
    };
    Ok(RecordingProject {
        config,
        project_dir,
    })
}

/// 后端倒计时期间 pending 同时承担进度上报与取消信号
fn run_countdown(state: &AppState, countdown: u32) -> Result<(), String> {
    let total_ms = (countdown as u64).saturating_mul(1000);
    *state.pending.lock().unwrap() = Some(PendingStart {
        countdown_ms: total_ms,
        cancelled: false,
    });
    let mut remaining = total_ms;
    while remaining > 0 {
        std::thread::sleep(Duration::from_millis(50));
        remaining = remaining.saturating_sub(50);
        let mut pending = state.pending.lock().unwrap();
        match pending.as_mut() {
            Some(start) if start.cancelled => {
                *pending = None;
                return Err("录制已取消".to_owned());
            }
            Some(start) => start.countdown_ms = remaining,
            None => return Err("录制已取消".to_owned()),
        }
    }
    Ok(())
}

fn start_session(state: &AppState, project: RecordingProject) -> Result<String, String> {
    // pending 必须保留到 recorder 安装完成，否则状态轮询会把 FFmpeg 启动窗口误判为录制结束
    // dshow 摄像头通常独占：即使是 0 秒倒计时，也要先同步停掉预览进程
    crate::bar::suspend_camera_preview();
    let output = project.project_dir.join("screen.mp4");
    let session = RecordingSession::start(&state.ffmpeg, project.config, output.clone()).map_err(
        |error| {
            state.pending.lock().unwrap().take();
            boot_log(&format!("start failed: {error}"));
            // 启动失败不留下空项目目录
            let _ = std::fs::remove_dir_all(&project.project_dir);
            error
        },
    )?;
    // FFmpeg 启动期间取消时，丢弃刚启动的采集且不写入 recorder
    let cancelled = state
        .pending
        .lock()
        .unwrap()
        .as_ref()
        .is_none_or(|start| start.cancelled);
    if cancelled {
        state.pending.lock().unwrap().take();
        let _ = session.discard();
        return Err("录制已取消".to_owned());
    }
    {
        let mut recorder = state.recorder.lock().unwrap();
        // 先优雅收尾旧会话，避免泄漏孤儿 FFmpeg 和损坏文件
        if let Some(old) = recorder.take() {
            let _ = old.finish(&state.ffmpeg);
        }
        *recorder = Some(session);
    }
    state.pending.lock().unwrap().take();
    boot_log(&format!("recording started: {}", output.display()));
    // 返回项目目录：前端据此打开工程（内含独立的屏幕/摄像头/音轨素材）
    Ok(project.project_dir.to_string_lossy().into_owned())
}

/// 取消倒计时（用户点悬浮条上的取消 / 按 Esc）
#[tauri::command]
pub(crate) fn cancel_recording_start(state: State<AppState>) -> bool {
    let mut p = state.pending.lock().unwrap();
    match p.as_mut() {
        Some(ps) => {
            ps.cancelled = true;
            true
        }
        None => false,
    }
}
