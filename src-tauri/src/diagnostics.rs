use crate::capture::primary_monitor_rect;
use crate::cursor;
use crate::paths::{cache_dir, data_root, videos_dir};
use crate::process::{boot_log, first_line_of, no_window};
use crate::recording::{ffmpeg_args, RecordConfig, RecordMode, RecordingSession};
use crate::state::AppState;
use serde::Serialize;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

/// FFmpeg / 数据目录健康状态：标题栏的「FFmpeg 就绪」必须是真实探测结果，不能写死
#[derive(Serialize, Clone)]
pub(crate) struct FfmpegStatus {
    found: bool,
    path: String,
    version: String,
    data_dir: String,
    writable: bool,
    error: String,
}

/// 读取 ffmpeg 版本信息。
/// 外部进程偶发「起不来」，所以重试几次；
/// 成功的标志是「退出码为 0 且有版本横幅」，横幅走 stdout 或 stderr 都要接住。
pub(crate) fn ffmpeg_version(ffmpeg: &Path) -> (bool, String) {
    let mut last = String::new();
    for attempt in 1..=3u32 {
        let mut cmd = Command::new(ffmpeg);
        cmd.arg("-version");
        no_window(&mut cmd);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        match cmd.output() {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                let err = String::from_utf8_lossy(&out.stderr);
                let first = first_line_of(&text, &err);
                if out.status.success() && !first.is_empty() {
                    return (true, first);
                }
                last = if first.is_empty() {
                    format!(
                        "ffmpeg -version 未返回任何内容（退出码 {:?}）",
                        out.status.code()
                    )
                } else {
                    first
                };
            }
            Err(e) => last = format!("无法执行 FFmpeg：{e}"),
        }
        std::thread::sleep(Duration::from_millis(300 * attempt as u64));
    }
    (false, last)
}

#[tauri::command]
pub(crate) fn ffmpeg_status(state: State<AppState>) -> FfmpegStatus {
    let (ok, version) = ffmpeg_version(&state.ffmpeg);
    let dir = videos_dir();
    // 真正写入一个探针文件，确认目录可写（Program Files 下会失败）
    let probe = dir.join(".write-probe");
    let writable = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    let error = if !ok {
        format!(
            "未找到可用的 FFmpeg（查找路径：{}）",
            state.ffmpeg.display()
        )
    } else if !writable {
        format!("录制目录不可写：{}", dir.display())
    } else {
        String::new()
    };
    FfmpegStatus {
        found: ok && writable,
        path: state.ffmpeg.to_string_lossy().into_owned(),
        version,
        data_dir: data_root().to_string_lossy().into_owned(),
        writable,
        error,
    }
}

/// 录制自检：**完全走真实录制的那条代码路径**（同参数、同子进程管理、同封装流程），
/// 只是录一小段就结束。这样自检结果才有代表性，
/// 不会出现「自检通过、实际录制失败」这种两套逻辑对不上的情况。
#[derive(Serialize, Clone)]
pub(crate) struct RecordDiag {
    ok: bool,
    exit_code: Option<i32>,
    stderr: String,
    bytes: u64,
    elapsed_ms: u64,
    command: String,
    message: String,
}

struct DiagRun {
    session: RecordingSession,
    output: std::path::PathBuf,
    command: String,
    started: Instant,
}

fn diag_failure(message: String, command: String) -> RecordDiag {
    RecordDiag {
        ok: false,
        exit_code: None,
        stderr: String::new(),
        bytes: 0,
        elapsed_ms: 0,
        command,
        message,
    }
}

/// 自检会占用屏幕采集设备，开始前排挤掉待启动请求并拒绝并发录制。
fn ensure_diag_available(state: &State<AppState>) -> Option<RecordDiag> {
    if state.recorder.lock().unwrap().is_some() {
        return Some(diag_failure(
            "当前正在录制，请先停止后再自检".to_owned(),
            String::new(),
        ));
    }
    let mut pending = state.pending.lock().unwrap();
    if let Some(request) = pending.as_mut() {
        request.cancelled = true;
    }
    *pending = None;
    None
}

fn diag_config(app: &AppHandle, width: Option<u32>, height: Option<u32>) -> RecordConfig {
    let (origin_x, origin_y, monitor_width, monitor_height) = primary_monitor_rect(app);
    RecordConfig {
        mode: RecordMode::Screen {
            x: 0,
            y: 0,
            w: width.unwrap_or(monitor_width).clamp(320, 7680),
            h: height.unwrap_or(monitor_height).clamp(240, 4320),
        },
        origin_x,
        origin_y,
        output_idx: 0,
        fps: 30,
        mic_device: None,
        system_audio_device: None,
        camera: None,
        crf: 28,
    }
}

fn start_diag(
    ffmpeg: &Path,
    cfg: RecordConfig,
    output: std::path::PathBuf,
    command: String,
) -> Result<DiagRun, RecordDiag> {
    let started = Instant::now();
    match RecordingSession::start(ffmpeg, cfg, output.clone()) {
        Ok(session) => Ok(DiagRun {
            session,
            output,
            command,
            started,
        }),
        Err(error) => {
            boot_log(&format!("diag failed to start: {error}"));
            let mut diag = diag_failure(
                format!(
                    "自检未通过：录制进程没能启动。{error}\n\
                     常见原因：屏幕采集设备被其他录屏程序占用，或系统策略暂时阻止启动外部进程。"
                ),
                command,
            );
            diag.stderr = error;
            diag.elapsed_ms = started.elapsed().as_millis() as u64;
            Err(diag)
        }
    }
}

fn finish_diag(run: DiagRun, ffmpeg: &Path) -> RecordDiag {
    let elapsed_ms = run.started.elapsed().as_millis() as u64;
    match run.session.finish(ffmpeg) {
        Ok(path) => {
            // 先量大小再删文件，避免把成功录制误报为零字节。
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(cursor::cursor_meta_path(&path));
            let ok = bytes > 0;
            RecordDiag {
                ok,
                exit_code: None,
                stderr: String::new(),
                bytes,
                elapsed_ms,
                command: run.command,
                message: if ok {
                    format!(
                        "自检通过：{elapsed_ms}ms 内完成抓屏与封装，产出 {bytes} 字节可播放视频，录制链路正常。"
                    )
                } else {
                    format!("自检未通过：录制跑完了但没有产出任何画面数据（{elapsed_ms}ms）。")
                },
            }
        }
        Err(error) => {
            boot_log(&format!("diag finish failed: {error}"));
            let _ = std::fs::remove_file(&run.output);
            RecordDiag {
                ok: false,
                exit_code: None,
                stderr: error.clone(),
                bytes: 0,
                elapsed_ms,
                command: run.command,
                message: format!("自检未通过：{error}"),
            }
        }
    }
}

#[tauri::command(async)]
pub(crate) fn diagnose_recording(
    app: AppHandle,
    state: State<AppState>,
    width: Option<u32>,
    height: Option<u32>,
    seconds: Option<u64>,
) -> RecordDiag {
    if let Some(diag) = ensure_diag_available(&state) {
        return diag;
    }
    let ffmpeg = state.ffmpeg.clone();
    let cfg = diag_config(&app, width, height);
    let output = cache_dir().join(format!(
        "recordly-diag-{}.mp4",
        chrono::Local::now().timestamp_millis()
    ));
    let command = format!(
        "{} {}",
        ffmpeg.display(),
        ffmpeg_args(&cfg, &output).join(" ")
    );
    let run = match start_diag(&ffmpeg, cfg, output, command) {
        Ok(run) => run,
        Err(diag) => return diag,
    };

    // 录一小段就收尾，验证「抓屏 → 编码 → 封装」整条链路。
    std::thread::sleep(Duration::from_secs(seconds.unwrap_or(3).clamp(1, 10)));
    finish_diag(run, &ffmpeg)
}

/// 启动自检：设置环境变量 `RECORDLY_SELFTEST=1` 后，进程起来即跑一次录制自检。
///
/// 用途：不依赖前端页面 / CDP，直接在**真实的 Tauri 进程**里验证「拉起 ffmpeg → 抓屏 →
/// 编码 → 封装」整条链路，并把结果写进启动日志，避免只能靠 UI 点按钮来发现问题。
pub(crate) fn run_startup_selftest(app: AppHandle) {
    std::thread::spawn(move || {
        // 允许用环境变量推迟自检，用来二分「是否与运行时刻/窗口状态有关」
        let delay = std::env::var("RECORDLY_SELFTEST_DELAY")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(3);
        std::thread::sleep(Duration::from_secs(delay));
        let state = app.state::<AppState>();
        let diag = diagnose_recording(app.clone(), state, None, None, Some(2));
        boot_log(&format!(
            "SELFTEST ok={} bytes={} ms={}",
            diag.ok, diag.bytes, diag.elapsed_ms
        ));
        boot_log(&format!("SELFTEST command={}", diag.command));
        boot_log(&format!("SELFTEST stderr={}", diag.stderr));
        boot_log(&format!("SELFTEST message={}", diag.message));
    });
}

/// 说明：`primary_resolution` 命令里已内联了同样的抓帧探测逻辑，
/// 这里不再保留一份重复实现，避免两处逻辑漂移。

#[derive(Serialize, Clone)]
pub(crate) struct AudioDevices {
    pub(crate) microphones: Vec<String>,
    pub(crate) cameras: Vec<String>,
}

/// 系统声音回环设备的常见命名（不同声卡/驱动差异很大）
const LOOPBACK_HINTS: [&str; 6] = [
    "立体声混音",
    "stereo mix",
    "what u hear",
    "wave out mix",
    "混音",
    "loopback",
];

/// 判断某个 dshow 音频设备是否是「系统声音回环」输入
pub(crate) fn is_loopback_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    LOOPBACK_HINTS.iter().any(|hint| lower.contains(hint))
}

/// 从 dshow 音频设备里挑出系统声音回环设备
pub(crate) fn find_loopback_device(devices: &[String]) -> Option<String> {
    devices.iter().find(|name| is_loopback_name(name)).cloned()
}

/// 按用户选择的输出端点优先匹配同一声卡的 dshow 回环输入。
/// dshow 本身不能指定 WASAPI 渲染端点，因此找不到同名/同声卡设备时退回第一个回环。
pub(crate) fn find_loopback_device_for_output(
    devices: &[String],
    output: Option<&str>,
) -> Option<String> {
    let loopbacks: Vec<&String> = devices
        .iter()
        .filter(|name| is_loopback_name(name))
        .collect();
    output
        .and_then(|selected| {
            loopbacks
                .iter()
                .find(|name| crate::wasapi::device_names_match(name, selected))
                .map(|name| (*name).clone())
        })
        .or_else(|| find_loopback_device(devices))
}

pub(crate) fn probe_dshow_devices(ffmpeg: &Path) -> AudioDevices {
    let mut last = AudioDevices {
        microphones: Vec::new(),
        cameras: Vec::new(),
    };
    // 同样要防「子进程偶发起不来」：拿不到设备就重试，
    // 否则录制会静默地丢掉麦克风，用户只看到「没声音」
    for attempt in 1..=3u32 {
        let mut cmd = Command::new(ffmpeg);
        cmd.arg("-hide_banner")
            .arg("-list_devices")
            .arg("true")
            .arg("-f")
            .arg("dshow")
            .arg("-i")
            .arg("dummy");
        no_window(&mut cmd);
        cmd.stdout(Stdio::null()).stderr(Stdio::piped());
        let mut devices = AudioDevices {
            microphones: Vec::new(),
            cameras: Vec::new(),
        };
        if let Ok(out) = cmd.output() {
            let text = String::from_utf8_lossy(&out.stderr);
            for line in text.lines() {
                let is_audio = line.contains("(audio)");
                let is_video = line.contains("(video)");
                if !is_audio && !is_video {
                    continue;
                }
                if let Some(idx) = line.find('"') {
                    let rest = &line[idx + 1..];
                    if let Some(end) = rest.find('"') {
                        let name = rest[..end].to_owned();
                        if is_audio {
                            devices.microphones.push(name);
                        } else {
                            devices.cameras.push(name);
                        }
                    }
                }
            }
        }
        if !devices.microphones.is_empty() || !devices.cameras.is_empty() {
            return devices;
        }
        last = devices;
        std::thread::sleep(Duration::from_millis(300 * attempt as u64));
    }
    last
}

#[tauri::command]
pub(crate) fn list_audio_devices(state: State<AppState>) -> AudioDevices {
    probe_dshow_devices(&state.ffmpeg)
}
