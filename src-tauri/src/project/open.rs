use super::{camera_layout, recording_metadata, rel};
use crate::recording::{audio_output_path, camera_output_path};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) fn open(dir: String) -> Result<String, String> {
    let dir = PathBuf::from(dir);
    let file = dir.join("project.recordly");
    if file.is_file() {
        return open_existing(&dir, &file);
    }
    create_missing_project(&dir, &file)
}

fn open_existing(dir: &Path, file: &Path) -> Result<String, String> {
    let text =
        std::fs::read_to_string(file).map_err(|error| format!("读取项目文件失败：{error}"))?;
    normalize_existing(dir, file, text)
}

/// 早期工程缺少 duration 时，用录制元数据补齐并回写，避免编辑器把屏幕片段截短。
fn normalize_existing(dir: &Path, file: &Path, text: String) -> Result<String, String> {
    let Ok(mut value) = serde_json::from_str::<Value>(&text) else {
        return Ok(text);
    };
    if has_positive_duration(&value) {
        return Ok(text);
    }
    let duration = recording_duration(dir);
    if duration <= 0.0 {
        return Ok(text);
    }
    value["duration"] = serde_json::json!(duration);
    let patched =
        serde_json::to_string_pretty(&value).map_err(|error| format!("序列化项目失败：{error}"))?;
    let _ = std::fs::write(file, &patched);
    Ok(patched)
}

fn has_positive_duration(project: &Value) -> bool {
    project
        .get("duration")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        > 0.0
}

fn recording_duration(dir: &Path) -> f64 {
    recording_metadata(dir)
        .and_then(|value| value["duration"].as_f64())
        .unwrap_or(0.0)
}

fn create_missing_project(dir: &Path, file: &Path) -> Result<String, String> {
    let screen = dir.join("screen.mp4");
    if !screen.is_file() {
        return Err("项目目录里没有 screen.mp4".to_owned());
    }
    let metadata = recording_metadata(dir);
    let project = recovered_project(dir, &screen, metadata.as_ref());
    let content = serde_json::to_string_pretty(&project)
        .map_err(|error| format!("序列化项目失败：{error}"))?;
    let _ = std::fs::write(file, &content);
    Ok(content)
}

fn recovered_project(dir: &Path, screen: &Path, metadata: Option<&Value>) -> Value {
    let media = recovered_media(dir, screen);
    let name = recovered_name(dir, metadata);
    let created = recovered_created(metadata);
    let duration = metadata
        .and_then(|value| value["duration"].as_f64())
        .unwrap_or(0.0);
    serde_json::json!({
        "format": "recordly-project",
        "version": 2,
        "project": { "name": name, "ratio": "16:9", "createdAt": created },
        "duration": duration,
        "media": media,
        "timeline": [],
        "mediaTimeline": Value::Null,
        "overlays": [],
        "cursor": Value::Null,
        "publish": Value::Null,
    })
}

fn recovered_media(dir: &Path, screen: &Path) -> Value {
    serde_json::json!({
        "screen": { "path": "screen.mp4" },
        "camera": recovered_camera(dir, screen),
        "audio": recovered_audio(dir, screen),
        "cursor": recovered_cursor(dir, screen),
    })
}

fn recovered_camera(dir: &Path, screen: &Path) -> Value {
    let camera = camera_output_path(screen);
    if !camera.is_file() {
        return Value::Null;
    }
    let (position, shape, scale) = camera_layout(screen);
    serde_json::json!({
        "path": rel(dir, &camera),
        "position": position,
        "shape": shape,
        "scale": scale,
    })
}

fn recovered_audio(dir: &Path, screen: &Path) -> Vec<Value> {
    let mut items = Vec::new();
    for kind in ["mic", "system"] {
        let path = audio_output_path(screen, kind);
        if path.is_file() {
            items.push(serde_json::json!({
                "kind": kind,
                "name": if kind == "mic" { "麦克风" } else { "系统声音" },
                "path": rel(dir, &path),
            }));
        }
    }
    items
}

fn recovered_cursor(dir: &Path, screen: &Path) -> Value {
    let path = crate::cursor::cursor_meta_path(screen);
    if path.is_file() {
        serde_json::json!(rel(dir, &path))
    } else {
        Value::Null
    }
}

fn recovered_name(dir: &Path, metadata: Option<&Value>) -> String {
    metadata
        .and_then(|value| value["name"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            dir.file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_else(|| "录制项目".to_owned())
        })
}

fn recovered_created(metadata: Option<&Value>) -> String {
    metadata
        .and_then(|value| value["createdAt"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| chrono::Local::now().to_rfc3339())
}
