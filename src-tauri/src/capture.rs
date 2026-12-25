use crate::diagnostics::probe_dshow_devices;
use crate::paths::videos_dir;
use crate::process::boot_log;
use crate::recording::{RecordConfig, RecordMode, RecordingSession};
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
    quality: Option<String>,
    countdown: u32,
    display: Option<usize>,
    app: AppHandle,
    state: State<AppState>,
) -> Result<String, String> {
    // ddagrab 的 offset 是「相对目标显示器左上角」的坐标；主显示器固定为 output_idx=0
    let (mode, origin_x, origin_y, output_idx) = if region_enabled {
        let r = region.unwrap_or_else(|| vec![0, 0, 1280, 720]);
        let (rx, ry) = (r[0], r[1]);
        let (rw, rh) = (r[2].max(2) as u32, r[3].max(2) as u32);
        let (mut idx, mut ox, mut oy) = (0usize, rx, ry);
        if let Ok(monitors) = app.available_monitors() {
            let cx = rx + rw as i32 / 2;
            let cy = ry + rh as i32 / 2;
            for (i, m) in monitors.iter().enumerate() {
                let p = m.position();
                let s = m.size();
                if cx >= p.x && cx < p.x + s.width as i32 && cy >= p.y && cy < p.y + s.height as i32 {
                    // 主显示器统一映射为 DXGI output 0，其余按枚举顺序近似映射
                    let primary = primary_monitor_rect(&app);
                    idx = if p.x == primary.0 && p.y == primary.1 { 0 } else { i };
                    ox = rx - p.x;
                    oy = ry - p.y;
                    break;
                }
            }
        }
        (
            RecordMode::Screen { x: ox, y: oy, w: rw, h: rh },
            rx,
            ry,
            idx,
        )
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
                None => primary_monitor_rect(&app),
            },
            None => primary_monitor_rect(&app),
        };
        let primary = primary_monitor_rect(&app);
        let idx = if mx == primary.0 && my == primary.1 {
            0
        } else {
            display.unwrap_or(0)
        };
        boot_log(&format!("capture rect: {mx},{my} {w}x{h} (ddagrab output {idx})"));
        (RecordMode::Screen { x: 0, y: 0, w, h }, mx, my, idx)
    };
    let mic_device = if mic {
        mic_device
            .filter(|d| !d.trim().is_empty())
            .or_else(|| probe_dshow_devices(&state.ffmpeg).microphones.into_iter().next())
    } else {
        None
    };
    let crf = match quality.as_deref().unwrap_or("standard") {
        "high" => 18,
        "draft" => 28,
        _ => 23,
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let out = videos_dir().join(format!("recording-{stamp}.mp4"));
    let cfg = RecordConfig {
        mode,
        origin_x,
        origin_y,
        output_idx,
        fps: fps.clamp(1, 120),
        mic_device,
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
    let session = match RecordingSession::start(&state.ffmpeg, cfg, out.clone()) {
        Ok(s) => s,
        Err(e) => {
            state.pending.lock().unwrap().take();
            eprintln!("[record] start failed: {e}");
            boot_log(&format!("start failed: {e}"));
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
    Ok(out.to_string_lossy().into_owned())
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
