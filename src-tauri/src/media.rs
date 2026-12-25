use crate::paths::cache_dir;
use crate::process::no_window;
use crate::state::AppState;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::State;

// ---------- 探测 ----------
// 生成缩略图：先尝试 seek 处取帧，失败（如短视频 0.5s 处无帧）时退回第 0 帧
pub(crate) fn gen_thumbnail(ffmpeg: &Path, src: &Path, out: &Path, seek: Option<&str>) -> bool {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error");
    if let Some(s) = seek {
        cmd.arg("-ss").arg(s);
    }
    cmd.arg("-i")
        .arg(src)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg("scale=360:-2")
        .arg(out)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut cmd);
    cmd.status().map(|s| s.success()).unwrap_or(false) && out.exists()
}

pub(crate) fn probe_has_audio(ffmpeg: &Path, path: &Path) -> bool {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    if let Ok(out) = cmd.output() {
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .any(|l| l.contains("Audio:"))
    } else {
        false
    }
}

pub(crate) fn parse_duration(text: &str) -> f64 {
    for line in text.lines() {
        if let Some(rest) = line.split("Duration:").nth(1) {
            let stamp = rest.trim().split(',').next().unwrap_or("");
            let parts: Vec<&str> = stamp.split(':').collect();
            if parts.len() == 3 {
                let h: f64 = parts[0].parse().unwrap_or(0.0);
                let m: f64 = parts[1].parse().unwrap_or(0.0);
                let s: f64 = parts[2].parse().unwrap_or(0.0);
                return h * 3600.0 + m * 60.0 + s;
            }
        }
    }
    0.0
}

fn probe_resolution(ffmpeg: &Path, path: &Path) -> (u32, u32) {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stderr);
        for line in text.lines() {
            if line.contains("Video:") {
                // ffmpeg 输出的分辨率 token 带尾随标点（如 "1280x720,"），
                // 必须先截掉非数字部分再解析，否则宽高永远是 0
                for tok in line.split_whitespace() {
                    let cleaned: String = tok
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == 'x')
                        .collect();
                    if let Some((w, h)) = cleaned.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                            if w >= 320 && h >= 240 {
                                return (w, h);
                            }
                        }
                    }
                }
            }
        }
    }
    (0, 0)
}

#[derive(Serialize, Clone)]
pub(crate) struct VideoMeta {
    pub(crate) duration: f64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) has_audio: bool,
}

#[tauri::command]
pub(crate) fn primary_resolution(state: State<AppState>) -> Vec<u32> {
    // 探测分辨率本身也要占用 gdigrab 屏幕采集设备。
    // 录制进行中再开一个抓屏进程会互相抢设备，甚至把正在录的那一个挤掉，
    // 所以录制期间直接用默认值，不做探测。
    if state.recorder.lock().unwrap().is_some() {
        return vec![1920, 1080];
    }
    let ffmpeg = state.ffmpeg.clone();
    let mut cmd = Command::new(&ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-init_hw_device")
        .arg("d3d11va=hw")
        .arg("-filter_hw_device")
        .arg("hw")
        .arg("-f")
        .arg("lavfi")
        .arg("-i")
        .arg("ddagrab=framerate=1:output_idx=0")
        .arg("-vf")
        .arg("hwdownload,format=bgra")
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("null")
        .arg("-");
    no_window(&mut cmd);
    cmd.stdout(Stdio::null()).stderr(Stdio::piped());
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stderr);
        for line in text.lines() {
            if line.contains("Video:") {
                for tok in line.split_whitespace() {
                    if let Some((w, h)) = tok.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                            if w >= 640 && h >= 360 {
                                return vec![w, h];
                            }
                        }
                    }
                }
            }
        }
    }
    vec![1920, 1080]
}

#[tauri::command]
pub(crate) fn probe_video(path: String, state: State<AppState>) -> Option<VideoMeta> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return None;
    }
    let ffmpeg = state.ffmpeg.clone();
    // 首次探测偶发失败（文件刚写入/被占用等）时重试一次
    let mut duration = 0.0f64;
    let mut has_audio = false;
    for attempt in 0..2 {
        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-hide_banner")
            .arg("-i")
            .arg(&p)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let out = cmd.output().ok()?;
        let text = String::from_utf8_lossy(&out.stderr);
        duration = parse_duration(&text);
        has_audio = text.lines().any(|l| l.contains("Audio:"));
        if duration > 0.0 || attempt == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let (w, h) = probe_resolution(&ffmpeg, &p);
    Some(VideoMeta {
        duration,
        width: w,
        height: h,
        has_audio,
    })
}

/// 不依赖 Tauri 状态的视频探测（供测试与内部复用）
#[allow(dead_code)]
pub(crate) fn probe_video_meta(ffmpeg: &Path, path: &Path) -> Option<VideoMeta> {
    if !path.exists() {
        return None;
    }
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let duration = parse_duration(&text);
    let has_audio = text.lines().any(|l| l.contains("Audio:"));
    let (w, h) = probe_resolution(ffmpeg, path);
    Some(VideoMeta {
        duration,
        width: w,
        height: h,
        has_audio,
    })
}

#[tauri::command]
pub(crate) fn make_thumbnail(path: String, id: String, state: State<AppState>) -> Option<String> {
    let out = cache_dir().join(format!("{id}.png"));
    let src = PathBuf::from(&path);
    if gen_thumbnail(&state.ffmpeg, &src, &out, Some("0.2"))
        || gen_thumbnail(&state.ffmpeg, &src, &out, None)
    {
        Some(out.to_string_lossy().into_owned())
    } else {
        None
    }
}
