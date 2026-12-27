// ---------------- 项目工程（.recordly） ----------------
//
// 项目不是「一个 MP4」，而是一组独立记录的集合：
//   <videos>/recording-20261227-153000/
//     project.recordly     工程文件（相对路径引用素材 + 时间轴/覆盖层编辑状态）
//     recording.json       本次采集的元数据（尺寸/时长/设备/摄像头布局）
//     screen.mp4           屏幕轨（纯画面，不含音频）
//     camera.mp4           摄像头轨（可选）
//     mic.m4a              麦克风轨（可选）
//     system.m4a           系统声音轨（可选）
//     screen.mp4.cursor.json  鼠标轨迹与点击
//
// 录制结束由后端写入初始工程；编辑器保存时整体回写 project.recordly。

use crate::media::gen_thumbnail;
use crate::paths::{cache_dir, videos_dir};
use crate::process::boot_log;
use crate::recording::{camera_meta_path, camera_output_path, project_file_path};
use crate::state::AppState;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

/// 采集元数据文件名
pub(crate) fn recording_meta_path(screen: &Path) -> PathBuf {
    screen
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("recording.json")
}

/// 目录内的相对路径（统一用 /，便于工程文件跨平台搬运）
fn rel(dir: &Path, path: &Path) -> String {
    path.strip_prefix(dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 摄像头布局：录制过程中用户拖动/缩放过的最终位置
fn camera_layout(screen: &Path) -> (String, String, f64) {
    let value = std::fs::read_to_string(camera_meta_path(screen))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let position = value
        .as_ref()
        .and_then(|v| v["position"].as_str())
        .unwrap_or("bottomRight")
        .to_owned();
    let shape = value
        .as_ref()
        .and_then(|v| v["shape"].as_str())
        .unwrap_or("round")
        .to_owned();
    let scale = value
        .as_ref()
        .and_then(|v| v["scale"].as_f64())
        .unwrap_or(1.0);
    (position, shape, scale)
}

/// 录制结束后写出 recording.json 与 project.recordly（初始工程骨架）。
pub(crate) fn write_recording_project(
    dir: &Path,
    screen: &Path,
    camera: Option<&Path>,
    audio: &[(String, PathBuf)],
    duration_ms: u64,
) -> Result<(), String> {
    let name = dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "录制项目".to_owned());
    let created = chrono::Local::now().to_rfc3339();
    let cursor_path = crate::cursor::cursor_meta_path(screen);
    let cursor_rel = if cursor_path.is_file() {
        Some(rel(dir, &cursor_path))
    } else {
        None
    };
    let duration = duration_ms as f64 / 1000.0;

    let mut audio_items = Vec::new();
    for (kind, path) in audio {
        if !path.is_file() {
            continue;
        }
        audio_items.push(serde_json::json!({
            "kind": kind,
            "name": if kind == "mic" { "麦克风" } else { "系统声音" },
            "path": rel(dir, path),
        }));
    }

    let camera_item = camera.filter(|p| p.is_file()).map(|p| {
        let (position, shape, scale) = camera_layout(screen);
        serde_json::json!({
            "path": rel(dir, p),
            "position": position,
            "shape": shape,
            "scale": scale,
        })
    });

    let media = serde_json::json!({
        "screen": { "path": rel(dir, screen) },
        "camera": camera_item,
        "audio": audio_items,
        "cursor": cursor_rel,
    });

    let recording = serde_json::json!({
        "version": 2,
        "name": name,
        "createdAt": created,
        "duration": duration,
        "screen": { "path": rel(dir, screen) },
        "camera": media["camera"].clone(),
        "audio": media["audio"].clone(),
        "cursor": media["cursor"].clone(),
    });
    std::fs::write(
        recording_meta_path(screen),
        serde_json::to_vec_pretty(&recording).map_err(|e| format!("序列化录制元数据失败：{e}"))?,
    )
    .map_err(|e| format!("写入录制元数据失败：{e}"))?;

    let project = serde_json::json!({
        "format": "recordly-project",
        "version": 2,
        "project": { "name": name, "ratio": "16:9", "createdAt": created },
        "duration": duration,
        "media": media,
        "timeline": [],
        "mediaTimeline": serde_json::Value::Null,
        "overlays": [],
        "cursor": serde_json::Value::Null,
        "publish": serde_json::Value::Null,
    });
    let target = project_file_path(screen);
    std::fs::write(
        &target,
        serde_json::to_vec_pretty(&project).map_err(|e| format!("序列化项目文件失败：{e}"))?,
    )
    .map_err(|e| format!("写入项目文件失败：{e}"))?;
    boot_log(&format!(
        "project written: {} (camera={}, audio={})",
        target.display(),
        camera.is_some(),
        audio.len()
    ));
    Ok(())
}

// ---------------- 项目列表 / 打开 / 删除 / 重命名 ----------------

#[derive(Serialize, Clone)]
pub(crate) struct ProjectMeta {
    dir: String,
    file: String,
    name: String,
    created: String,
    duration: f64,
    thumb: String,
    screen: String,
    has_camera: bool,
    /// ["mic", "system"]
    audio: Vec<String>,
    width: u32,
    height: u32,
}

/// 扫描录像目录下的项目文件夹（含 project.recordly 或 screen.mp4）
#[tauri::command]
pub(crate) fn list_projects(state: State<AppState>) -> Vec<ProjectMeta> {
    let root = videos_dir();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return out;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let screen = dir.join("screen.mp4");
        let file = dir.join("project.recordly");
        if !screen.is_file() && !file.is_file() {
            continue;
        }
        let meta_value = std::fs::read_to_string(dir.join("recording.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let name = meta_value
            .as_ref()
            .and_then(|v| v["name"].as_str())
            .map(str::to_owned)
            .or_else(|| {
                dir.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "录制项目".to_owned());
        let created = meta_value
            .as_ref()
            .and_then(|v| v["createdAt"].as_str())
            .map(str::to_owned)
            .or_else(|| {
                entry
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| chrono::DateTime::<chrono::Local>::from(t).to_rfc3339())
            })
            .unwrap_or_default();
        let duration = meta_value
            .as_ref()
            .and_then(|v| v["duration"].as_f64())
            .unwrap_or(0.0);
        let audio: Vec<String> = meta_value
            .as_ref()
            .and_then(|v| v["audio"].as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a["kind"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        // 缩略图：缓存名按项目目录名，不重复生成
        let dir_name = dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".to_owned());
        let thumb = cache_dir().join(format!("proj_{dir_name}.png"));
        if screen.is_file() && !thumb.exists() {
            if !gen_thumbnail(&state.ffmpeg, &screen, &thumb, Some("0.5")) {
                let _ = std::fs::remove_file(&thumb);
                gen_thumbnail(&state.ffmpeg, &screen, &thumb, None);
            }
        }
        out.push(ProjectMeta {
            dir: dir.to_string_lossy().into_owned(),
            file: file.to_string_lossy().into_owned(),
            name,
            created,
            duration,
            thumb: thumb.to_string_lossy().into_owned(),
            screen: screen.to_string_lossy().into_owned(),
            has_camera: camera_output_path(&screen).is_file(),
            audio,
            width: 0,
            height: 0,
        });
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    out
}

/// 打开项目：返回 project.recordly 内容（不存在时按录制元数据即时生成）
#[tauri::command]
pub(crate) fn open_project(dir: String) -> Result<String, String> {
    let dir_path = PathBuf::from(&dir);
    let file = dir_path.join("project.recordly");
    if file.is_file() {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("读取项目文件失败：{e}"))?;
        // 早期工程文件缺 duration 字段：前端会把它当成 0，导致编辑器里屏幕片段只剩一小段。
        // 这里从 recording.json 补齐后再返回，旧项目也能自动修好。
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) {
            let has_duration = value
                .get("duration")
                .and_then(|d| d.as_f64())
                .unwrap_or(0.0)
                > 0.0;
            if !has_duration {
                let meta_duration = std::fs::read_to_string(dir_path.join("recording.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v["duration"].as_f64())
                    .unwrap_or(0.0);
                if meta_duration > 0.0 {
                    value["duration"] = serde_json::json!(meta_duration);
                    let patched = serde_json::to_string_pretty(&value)
                        .map_err(|e| format!("序列化项目失败：{e}"))?;
                    let _ = std::fs::write(&file, &patched);
                    return Ok(patched);
                }
            }
        }
        return Ok(text);
    }
    let screen = dir_path.join("screen.mp4");
    if !screen.is_file() {
        return Err("项目目录里没有 screen.mp4".to_owned());
    }
    let meta = std::fs::read_to_string(dir_path.join("recording.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    let camera = camera_output_path(&screen);
    let camera_item = if camera.is_file() {
        let (position, shape, scale) = camera_layout(&screen);
        serde_json::json!({
            "path": rel(&dir_path, &camera),
            "position": position,
            "shape": shape,
            "scale": scale,
        })
    } else {
        serde_json::Value::Null
    };
    let mut audio_items = Vec::new();
    for kind in ["mic", "system"] {
        let p = crate::recording::audio_output_path(&screen, kind);
        if p.is_file() {
            audio_items.push(serde_json::json!({
                "kind": kind,
                "name": if kind == "mic" { "麦克风" } else { "系统声音" },
                "path": rel(&dir_path, &p),
            }));
        }
    }
    let cursor_path = crate::cursor::cursor_meta_path(&screen);
    let cursor_rel = if cursor_path.is_file() {
        serde_json::json!(rel(&dir_path, &cursor_path))
    } else {
        serde_json::Value::Null
    };
    let name = meta
        .as_ref()
        .and_then(|v| v["name"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            dir_path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "录制项目".to_owned())
        });
    let created = meta
        .as_ref()
        .and_then(|v| v["createdAt"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| chrono::Local::now().to_rfc3339());
    let duration = meta
        .as_ref()
        .and_then(|v| v["duration"].as_f64())
        .unwrap_or(0.0);
    let project = serde_json::json!({
        "format": "recordly-project",
        "version": 2,
        "project": { "name": name, "ratio": "16:9", "createdAt": created },
        "duration": duration,
        "media": {
            "screen": { "path": "screen.mp4" },
            "camera": camera_item,
            "audio": audio_items,
            "cursor": cursor_rel,
        },
        "timeline": [],
        "mediaTimeline": serde_json::Value::Null,
        "overlays": [],
        "cursor": serde_json::Value::Null,
        "publish": serde_json::Value::Null,
    });
    let content = serde_json::to_string_pretty(&project)
        .map_err(|e| format!("序列化项目失败：{e}"))?;
    let _ = std::fs::write(&file, &content);
    Ok(content)
}

/// 删除项目目录（仅允许录像目录下的直接子目录）
#[tauri::command]
pub(crate) fn delete_project(dir: String) -> bool {
    let p = PathBuf::from(&dir);
    let root = videos_dir();
    if p.parent() != Some(root.as_path()) {
        return false;
    }
    if !p.join("project.recordly").is_file() && !p.join("screen.mp4").is_file() {
        return false;
    }
    if std::fs::remove_dir_all(&p).is_err() {
        return false;
    }
    if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
        let _ = std::fs::remove_file(cache_dir().join(format!("proj_{name}.png")));
    }
    true
}

/// 重命名项目：改目录名并同步工程文件里的项目名
#[tauri::command]
pub(crate) fn rename_project(dir: String, new_name: String) -> Option<String> {
    let p = PathBuf::from(&dir);
    let root = videos_dir();
    if p.parent() != Some(root.as_path()) || !p.is_dir() {
        return None;
    }
    let safe: String = new_name
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let safe = safe.trim();
    if safe.is_empty() {
        return None;
    }
    let target = root.join(safe);
    if target.exists() && target != p {
        return None;
    }
    std::fs::rename(&p, &target).ok()?;
    let file = target.join("project.recordly");
    if let Ok(text) = std::fs::read_to_string(&file) {
        if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) {
            value["project"]["name"] = serde_json::json!(safe);
            if let Ok(out) = serde_json::to_string_pretty(&value) {
                let _ = std::fs::write(&file, out);
            }
        }
    }
    Some(target.to_string_lossy().into_owned())
}
