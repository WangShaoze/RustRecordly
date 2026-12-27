use super::{RecordingCameraMeta, RecordingMeta};
use crate::media::{gen_thumbnail, parse_duration};
use crate::paths::{cache_dir, videos_dir};
use crate::process::no_window;
use crate::recording::{camera_meta_path, camera_output_path};
use crate::state::AppState;
use std::fs::{DirEntry, Metadata};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::State;

pub(super) fn list(state: State<AppState>) -> Vec<RecordingMeta> {
    let mut list = Vec::new();
    let Ok(entries) = std::fs::read_dir(videos_dir()) else {
        return list;
    };
    for entry in entries.flatten() {
        if let Some(meta) = read_recording(&state, &entry) {
            list.push(meta);
        }
    }
    list
}

fn read_recording(state: &State<AppState>, entry: &DirEntry) -> Option<RecordingMeta> {
    let path = entry.path();
    // 项目文件夹由 list_projects 展示，素材库只扫描散落的旧媒体文件。
    if path.is_dir() {
        return None;
    }
    let media_kind = media_kind(&path)?;
    let metadata = entry.metadata().ok();
    let modified = modified_time(&metadata);
    let stem = file_stem(&path);
    // 摄像头文件是主录屏的关联轨，不作为另一条独立素材重复展示。
    if media_kind == "video" && stem.ends_with("-camera") {
        return None;
    }
    let thumb_path = prepare_thumbnail(&state.ffmpeg, &path, &stem, media_kind);
    let (duration, has_audio) = probe_media(&state.ffmpeg, &path);
    let created = created_time(&metadata);
    let camera = read_camera(&path, media_kind);
    Some(RecordingMeta {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        duration,
        thumb: if media_kind == "video" {
            thumb_path.to_string_lossy().into_owned()
        } else {
            String::new()
        },
        modified,
        created,
        has_audio,
        media_kind: media_kind.to_owned(),
        camera,
    })
}

fn media_kind(path: &Path) -> Option<&'static str> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        extension.as_str(),
        "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac"
    ) {
        Some("audio")
    } else if matches!(extension.as_str(), "mp4" | "mkv" | "webm") {
        Some("video")
    } else {
        None
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("v")
        .to_owned()
}

/// 缩略图缓存按文件名命名；音频没有画面，不生成空缩略图。
fn prepare_thumbnail(ffmpeg: &Path, path: &Path, stem: &str, media_kind: &str) -> PathBuf {
    let thumb_path = cache_dir().join(format!("rec_{stem}.png"));
    if media_kind == "video"
        && !thumb_path.exists()
        && !gen_thumbnail(ffmpeg, path, &thumb_path, Some("0.5"))
    {
        let _ = std::fs::remove_file(&thumb_path);
        gen_thumbnail(ffmpeg, path, &thumb_path, None);
    }
    thumb_path
}

/// 一次 ffmpeg 调用同时解析时长与音轨，失败时短暂重试一次。
fn probe_media(ffmpeg: &Path, path: &Path) -> (f64, bool) {
    let mut result = (0.0, false);
    for attempt in 0..2 {
        result = probe_once(ffmpeg, path);
        if result.0 > 0.0 || attempt == 1 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    result
}

fn probe_once(ffmpeg: &Path, path: &Path) -> (f64, bool) {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut command);
    command
        .output()
        .map(|output| {
            let error = String::from_utf8_lossy(&output.stderr);
            (parse_duration(&error), error.contains("Audio:"))
        })
        .unwrap_or((0.0, false))
}

fn modified_time(metadata: &Option<Metadata>) -> String {
    metadata
        .as_ref()
        .and_then(|value| value.modified().ok())
        .map(|time| chrono::DateTime::<chrono::Local>::from(time).to_rfc3339())
        .unwrap_or_default()
}

fn created_time(metadata: &Option<Metadata>) -> String {
    metadata
        .as_ref()
        .and_then(|value| value.created().ok())
        .map(|time| chrono::DateTime::<chrono::Local>::from(time).to_rfc3339())
        .unwrap_or_default()
}

fn read_camera(path: &Path, media_kind: &str) -> Option<RecordingCameraMeta> {
    let camera_path = camera_output_path(path);
    if media_kind != "video" || !camera_path.is_file() {
        return None;
    }
    let value = std::fs::read_to_string(camera_meta_path(path))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    Some(RecordingCameraMeta {
        path: camera_path.to_string_lossy().into_owned(),
        position: value
            .as_ref()
            .and_then(|value| value["position"].as_str())
            .unwrap_or("bottomRight")
            .to_owned(),
        shape: value
            .as_ref()
            .and_then(|value| value["shape"].as_str())
            .unwrap_or("round")
            .to_owned(),
        scale: value
            .as_ref()
            .and_then(|value| value["scale"].as_f64())
            .unwrap_or(1.0),
    })
}
