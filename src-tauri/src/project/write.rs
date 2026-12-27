use super::{camera_layout, recording_meta_path, rel, RecordingOutput};
use crate::process::boot_log;
use crate::recording::project_file_path;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub(super) fn write(output: RecordingOutput<'_>) -> Result<(), String> {
    let name = project_name(output.dir);
    let created = chrono::Local::now().to_rfc3339();
    let media = build_media(&output);
    let recording = build_recording(&output, &name, &created, &media);
    write_json(
        &recording_meta_path(output.screen),
        &recording,
        "录制元数据",
    )?;

    let duration = output.duration_ms as f64 / 1000.0;
    let project = build_project(&name, &created, duration, media);
    let target = project_file_path(output.screen);
    write_json(&target, &project, "项目文件")?;
    boot_log(&format!(
        "project written: {} (camera={}, audio={})",
        target.display(),
        output.camera.is_some(),
        output.audio.len()
    ));
    Ok(())
}

fn project_name(dir: &Path) -> String {
    dir.file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "录制项目".to_owned())
}

fn build_media(output: &RecordingOutput<'_>) -> Value {
    let cursor_path = crate::cursor::cursor_meta_path(output.screen);
    let cursor = if cursor_path.is_file() {
        Some(rel(output.dir, &cursor_path))
    } else {
        None
    };
    let audio = build_audio(output.dir, output.audio);
    let camera = build_camera(output);
    serde_json::json!({
        "screen": { "path": rel(output.dir, output.screen) },
        "camera": camera,
        "audio": audio,
        "cursor": cursor,
    })
}

fn build_audio(dir: &Path, audio: &[(String, PathBuf)]) -> Vec<Value> {
    let mut items = Vec::new();
    for (kind, path) in audio {
        if !path.is_file() {
            continue;
        }
        items.push(serde_json::json!({
            "kind": kind,
            "name": if kind == "mic" { "麦克风" } else { "系统声音" },
            "path": rel(dir, path),
        }));
    }
    items
}

fn build_camera(output: &RecordingOutput<'_>) -> Value {
    output
        .camera
        .filter(|path| path.is_file())
        .map(|path| {
            let (position, shape, scale) = camera_layout(output.screen);
            serde_json::json!({
                "path": rel(output.dir, path),
                "position": position,
                "shape": shape,
                "scale": scale,
            })
        })
        .unwrap_or(Value::Null)
}

fn build_recording(
    output: &RecordingOutput<'_>,
    name: &str,
    created: &str,
    media: &Value,
) -> Value {
    serde_json::json!({
        "version": 2,
        "name": name,
        "createdAt": created,
        "duration": output.duration_ms as f64 / 1000.0,
        "screen": { "path": rel(output.dir, output.screen) },
        "camera": media["camera"].clone(),
        "audio": media["audio"].clone(),
        "cursor": media["cursor"].clone(),
    })
}

fn build_project(name: &str, created: &str, duration: f64, media: Value) -> Value {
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

fn write_json(path: &Path, value: &Value, description: &str) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("序列化{description}失败：{error}"))?;
    std::fs::write(path, bytes).map_err(|error| format!("写入{description}失败：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_project_preserves_recording_duration() {
        let project = build_project("录制项目", "2026-12-27T00:00:00+08:00", 12.5, Value::Null);
        assert_eq!(project["duration"].as_f64(), Some(12.5));
    }
}
