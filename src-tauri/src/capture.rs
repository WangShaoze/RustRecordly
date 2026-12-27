use crate::diagnostics::{
    find_loopback_device_for_output, is_loopback_name, probe_dshow_devices, AudioDevices,
};
use crate::paths::videos_dir;
use crate::process::{boot_log, no_window};
use crate::recording::{CameraOverlay, RecordConfig, RecordMode, RecordingSession};
use crate::state::{AppState, PendingStart};
use serde::Serialize;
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
    if ok == 0 || rc.width() <= 0 || rc.height() <= 0 {
        None
    } else {
        Some(rc)
    }
}

/// 预检：gdigrab 能否从该窗口拿到帧。
/// 少数 GPU 合成窗口（例如部分 Electron/Chromium 外壳）hwnd 采集会永远没有帧，
/// 这时回退到「桌面裁剪窗口区域」，保证一定能录到画面。
fn probe_window_frames(ffmpeg: &std::path::Path, hwnd: isize) -> bool {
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

/// 按「虚拟桌面坐标区域」生成采集模式（自动定位所在显示器与 ddagrab 偏移）
fn region_mode(
    app: &AppHandle,
    rx: i32,
    ry: i32,
    rw: u32,
    rh: u32,
) -> (RecordMode, i32, i32, usize) {
    let (mut idx, mut ox, mut oy) = (0usize, rx, ry);
    if let Ok(monitors) = app.available_monitors() {
        let cx = rx + rw as i32 / 2;
        let cy = ry + rh as i32 / 2;
        for (i, m) in monitors.iter().enumerate() {
            let p = m.position();
            let s = m.size();
            if cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32 {
                // 主显示器统一映射为 DXGI output 0，其余按枚举顺序近似映射
                let primary = primary_monitor_rect(app);
                idx = if p.x == primary.0 && p.y == primary.1 {
                    0
                } else {
                    i
                };
                ox = rx - p.x;
                oy = ry - p.y;
                break;
            }
        }
    }
    (
        RecordMode::Screen {
            x: ox,
            y: oy,
            w: rw,
            h: rh,
        },
        rx,
        ry,
        idx,
    )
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
    fps: u32,
    region_enabled: bool,
    region: Option<Vec<i32>>,
    mic: bool,
    mic_device: Option<String>,
    system_audio: bool,
    system_audio_device: Option<String>,
    camera: bool,
    camera_device: Option<String>,
    camera_position: Option<String>,
    camera_shape: Option<String>,
    camera_scale: Option<f32>,
    quality: Option<String>,
    countdown: u32,
    display: Option<usize>,
    window: Option<isize>,
    app: AppHandle,
    state: State<AppState>,
) -> Result<String, String> {
    begin_recording(
        &app,
        state.inner(),
        StartParams {
            fps,
            region_enabled,
            region,
            mic,
            mic_device,
            system_audio,
            system_audio_device,
            camera,
            camera_device,
            camera_position,
            camera_shape,
            camera_scale,
            quality,
            countdown,
            display,
            window,
        },
    )
}

/// 真正启动录制的实现：原生悬浮条（待机态红色录制钮）也直接调用这里
pub(crate) fn begin_recording(
    app: &AppHandle,
    state: &AppState,
    params: StartParams,
) -> Result<String, String> {
    let StartParams {
        fps,
        region_enabled,
        region,
        mic,
        mic_device,
        system_audio,
        system_audio_device,
        camera,
        camera_device,
        camera_position,
        camera_shape,
        camera_scale,
        quality,
        countdown,
        display,
        window,
    } = params;
    // 按窗口录制：优先 gdigrab hwnd（真正只录该窗口，不被遮挡影响）；
    // 个别 GPU 合成窗口 gdigrab 抓不到帧，则回退为「桌面裁剪窗口区域」。
    let (mode, origin_x, origin_y, output_idx) = if let Some(hwnd) = window {
        let rc = window_frame(hwnd)
            .ok_or_else(|| "找不到要录制的窗口（可能已关闭或最小化）".to_owned())?;
        let (w, h) = (rc.width().max(2) as u32, rc.height().max(2) as u32);
        if probe_window_frames(&state.ffmpeg, hwnd) {
            boot_log(&format!(
                "window capture (gdigrab): hwnd=0x{hwnd:x} {w}x{h} at ({},{})",
                rc.left, rc.top
            ));
            (RecordMode::Window { hwnd, w, h }, rc.left, rc.top, 0)
        } else {
            boot_log(&format!(
                "window capture fallback to desktop crop: hwnd=0x{hwnd:x} {w}x{h}"
            ));
            region_mode(app, rc.left, rc.top, w, h)
        }
    } else if region_enabled {
        let r = region.unwrap_or_else(|| vec![0, 0, 1280, 720]);
        let (rx, ry) = (r[0], r[1]);
        let (rw, rh) = (r[2].max(2) as u32, r[3].max(2) as u32);
        region_mode(app, rx, ry, rw, rh)
    } else {
        // 指定显示器；缺省用主显示器
        let (mx, my, w, h) = match display {
            Some(idx) => match app
                .available_monitors()
                .ok()
                .and_then(|m| m.get(idx).cloned())
            {
                Some(m) => {
                    let p = m.position();
                    let s = m.size();
                    (p.x, p.y, s.width, s.height)
                }
                None => primary_monitor_rect(app),
            },
            None => primary_monitor_rect(app),
        };
        let primary = primary_monitor_rect(app);
        let idx = if mx == primary.0 && my == primary.1 {
            0
        } else {
            display.unwrap_or(0)
        };
        boot_log(&format!(
            "capture rect: {mx},{my} {w}x{h} (ddagrab output {idx})"
        ));
        (RecordMode::Screen { x: 0, y: 0, w, h }, mx, my, idx)
    };
    // 设备探测：麦克风 / 系统声音回环 / 摄像头都来自 dshow。
    // 回环设备名字因声卡而异，必须按常见命名嗅探，否则用户只会得到「没声音」。
    let devices = if mic || system_audio || camera {
        probe_dshow_devices(&state.ffmpeg)
    } else {
        AudioDevices {
            microphones: Vec::new(),
            cameras: Vec::new(),
        }
    };
    let mic_device = if mic {
        mic_device.filter(|d| !d.trim().is_empty()).or_else(|| {
            devices
                .microphones
                .iter()
                .find(|d| !is_loopback_name(d))
                .cloned()
        })
    } else {
        None
    };
    let system_audio_device = if system_audio {
        match find_loopback_device_for_output(&devices.microphones, system_audio_device.as_deref()) {
            Some(d) => {
                boot_log(&format!(
                    "system audio loopback: {d} (selected output: {:?})",
                    system_audio_device
                ));
                Some(d)
            }
            None => {
                return Err(
                    "未检测到系统声音回环设备：请在「声音设置 → 录制」中启用「立体声混音 / Stereo Mix」，或安装虚拟音频设备后再试"
                        .to_owned(),
                )
            }
        }
    } else {
        None
    };
    let camera = if camera {
        // 优先用户指定的摄像头，否则取第一个可用设备
        let picked = camera_device
            .filter(|d| !d.trim().is_empty())
            .and_then(|d| devices.cameras.iter().find(|c| **c == d).cloned())
            .or_else(|| devices.cameras.first().cloned());
        match picked {
            Some(d) => {
                let position = camera_position
                    .filter(|p| !p.trim().is_empty())
                    .unwrap_or_else(|| "bottomRight".to_owned());
                let shape = camera_shape
                    .filter(|s| ["round", "rect", "circle"].contains(&s.as_str()))
                    .unwrap_or_else(|| "round".to_owned());
                let scale = camera_scale
                    .filter(|s| s.is_finite())
                    .unwrap_or(1.0)
                    .clamp(0.6, 1.8);
                boot_log(&format!(
                    "camera overlay: {d} at {position}, shape={shape}, scale={scale}"
                ));
                Some(CameraOverlay {
                    device: d,
                    position,
                    shape,
                    scale,
                })
            }
            None => return Err("未检测到摄像头设备".to_owned()),
        }
    } else {
        None
    };
    let crf = match quality.as_deref().unwrap_or("standard") {
        "high" => 18,
        "draft" => 28,
        _ => 23,
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    // 每次录制 = 一个项目文件夹（screen / camera / mic / system / cursor + project.recordly）
    let project_dir = videos_dir().join(format!("recording-{stamp}"));
    std::fs::create_dir_all(&project_dir)
        .map_err(|e| format!("创建项目目录失败：{e}"))?;
    let out = project_dir.join("screen.mp4");
    let cfg = RecordConfig {
        mode,
        origin_x,
        origin_y,
        output_idx,
        fps: fps.clamp(1, 120),
        mic_device,
        system_audio_device,
        camera,
        crf,
    };

    // ---------- 后端倒计时 ----------
    let total_ms = (countdown as u64).saturating_mul(1000);
    {
        let mut p = state.pending.lock().unwrap();
        *p = Some(PendingStart {
            countdown_ms: total_ms,
            cancelled: false,
        });
    }
    if total_ms > 0 {
        let mut remain = total_ms;
        while remain > 0 {
            std::thread::sleep(Duration::from_millis(50));
            remain = remain.saturating_sub(50);
            let mut p = state.pending.lock().unwrap();
            match p.as_mut() {
                Some(ps) => {
                    if ps.cancelled {
                        *p = None;
                        return Err("录制已取消".to_owned());
                    }
                    ps.countdown_ms = remain;
                }
                None => return Err("录制已取消".to_owned()),
            }
        }
    }

    // 注意：这里不能把 pending 提前清空！
    // RecordingSession::start 拉起 FFmpeg 实测需要 1 秒左右，若先清 pending 而 recorder 尚未写入，
    // get_recording_state 会在这一段窗口期报告 recording=false，主窗口轮询误判「录制结束」并隐藏悬浮条、
    // 恢复主窗口（随后又把悬浮条显示回来，造成主窗口一闪且悬浮条显隐循环）。
    // 保持 pending 非空（countdown_ms=0 表示倒计时已结束、正在启动采集），直到 recorder 写入后再清除。
    // dshow 摄像头通常独占：即使是 0 秒倒计时，也要先同步停掉预览进程。
    crate::bar::suspend_camera_preview();
    let session = match RecordingSession::start(&state.ffmpeg, cfg, out.clone()) {
        Ok(s) => s,
        Err(e) => {
            state.pending.lock().unwrap().take();
            eprintln!("[record] start failed: {e}");
            boot_log(&format!("start failed: {e}"));
            // 启动失败不留下空项目目录
            let _ = std::fs::remove_dir_all(&project_dir);
            return Err(e);
        }
    };
    // 若 FFmpeg 启动期间用户取消了录制，立即丢弃刚启动的采集，不写入 recorder
    let cancelled = {
        let p = state.pending.lock().unwrap();
        p.as_ref().map(|ps| ps.cancelled).unwrap_or(true)
    };
    if cancelled {
        state.pending.lock().unwrap().take();
        let _ = session.discard();
        return Err("录制已取消".to_owned());
    }
    {
        let mut guard = state.recorder.lock().unwrap();
        // 若已有录制在进行，先优雅收尾旧会话，避免泄漏孤儿 ffmpeg 和损坏文件
        if let Some(old) = guard.take() {
            let _ = old.finish(&state.ffmpeg);
        }
        *guard = Some(session);
    }
    state.pending.lock().unwrap().take();
    boot_log(&format!("recording started: {}", out.display()));
    // 返回项目目录：前端据此打开工程（内含独立的屏幕/摄像头/音轨素材）
    Ok(project_dir.to_string_lossy().into_owned())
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
