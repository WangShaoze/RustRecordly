use crate::cursor;
use crate::media::{gen_thumbnail, parse_duration};
use crate::paths::{cache_dir, videos_dir};
use crate::process::{boot_log, no_window};
use crate::recording::{camera_meta_path, camera_output_path};
use crate::state::AppState;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::State;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Serialize, Clone)]
pub(crate) struct RecordingCameraMeta {
    path: String,
    position: String,
    shape: String,
    scale: f64,
}

#[derive(Serialize, Clone)]
pub(crate) struct RecordingMeta {
    path: String,
    name: String,
    duration: f64,
    thumb: String,
    modified: String,
    created: String,
    has_audio: bool,
    media_kind: String,
    camera: Option<RecordingCameraMeta>,
}

#[tauri::command]
pub(crate) fn list_recordings(state: State<AppState>) -> Vec<RecordingMeta> {
    boot_log("list_recordings called");
    let dir = videos_dir();
    let mut list = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            // 项目文件夹（含 screen/camera/音轨/工程文件）由 list_projects 展示，
            // 素材库只扫描散落的旧媒体文件，避免同一段录制出现两次。
            if p.is_dir() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let media_kind =
                if matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac") {
                    "audio"
                } else if matches!(ext.as_str(), "mp4" | "mkv" | "webm") {
                    "video"
                } else {
                    continue;
                };
            let meta = entry.metadata().ok();
            let modified = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).to_rfc3339())
                .unwrap_or_default();
            // 摄像头文件是主录屏的关联轨，不作为另一条独立素材重复展示。
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("v")
                .to_owned();
            if media_kind == "video" && stem.ends_with("-camera") {
                continue;
            }
            // 缩略图缓存（按文件名）；音频没有画面，不生成空缩略图。
            let thumb_path = cache_dir().join(format!("rec_{stem}.png"));
            if media_kind == "video" && !thumb_path.exists() {
                if !gen_thumbnail(&state.ffmpeg, &p, &thumb_path, Some("0.5")) {
                    let _ = std::fs::remove_file(&thumb_path);
                    gen_thumbnail(&state.ffmpeg, &p, &thumb_path, None);
                }
            }
            // 一次 ffmpeg 调用同时解析时长与是否有音轨；失败时短暂重试一次
            let (duration, has_audio) = {
                let mut result = (0.0, false);
                for attempt in 0..2 {
                    let mut cmd = Command::new(&state.ffmpeg);
                    cmd.arg("-hide_banner")
                        .arg("-i")
                        .arg(&p)
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped());
                    no_window(&mut cmd);
                    result = cmd
                        .output()
                        .map(|o| {
                            let err = String::from_utf8_lossy(&o.stderr);
                            (parse_duration(&err), err.contains("Audio:"))
                        })
                        .unwrap_or((0.0, false));
                    if result.0 > 0.0 || attempt == 1 {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
                result
            };
            let created = meta
                .as_ref()
                .and_then(|m| m.created().ok())
                .map(|t| chrono::DateTime::<chrono::Local>::from(t).to_rfc3339())
                .unwrap_or_default();
            let camera_path = camera_output_path(&p);
            let camera = if media_kind == "video" && camera_path.is_file() {
                let value = std::fs::read_to_string(camera_meta_path(&p))
                    .ok()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                Some(RecordingCameraMeta {
                    path: camera_path.to_string_lossy().into_owned(),
                    position: value
                        .as_ref()
                        .and_then(|v| v["position"].as_str())
                        .unwrap_or("bottomRight")
                        .to_owned(),
                    shape: value
                        .as_ref()
                        .and_then(|v| v["shape"].as_str())
                        .unwrap_or("round")
                        .to_owned(),
                    scale: value
                        .as_ref()
                        .and_then(|v| v["scale"].as_f64())
                        .unwrap_or(1.0),
                })
            } else {
                None
            };
            list.push(RecordingMeta {
                path: p.to_string_lossy().into_owned(),
                name: p
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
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
            });
        }
    }
    list
}

#[tauri::command]
pub(crate) fn pick_video() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter(
            "媒体文件",
            &[
                "mp4", "mkv", "webm", "avi", "mov", "mp3", "wav", "m4a", "aac", "ogg", "flac",
            ],
        )
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

/// 从磁盘选择视频并复制到 recordings 目录：
/// 让导入素材与录制产物走同一套扫描/归档/删除链路（list_recordings / delete_recording）
#[tauri::command]
pub(crate) fn import_video() -> Option<String> {
    let src = rfd::FileDialog::new()
        .add_filter(
            "媒体文件",
            &[
                "mp4", "mkv", "webm", "mp3", "wav", "m4a", "aac", "ogg", "flac",
            ],
        )
        .pick_file()?;
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "mp4" | "mkv" | "webm" | "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac"
    ) {
        return None;
    }
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("import");
    let dir = videos_dir();
    let mut dest = dir.join(format!("{stem}.{ext}"));
    let mut i = 1;
    while dest.exists() {
        dest = dir.join(format!("{stem}_{i}.{ext}"));
        i += 1;
    }
    std::fs::copy(&src, &dest).ok()?;
    Some(dest.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn pick_save_mp4() -> Option<String> {
    rfd::FileDialog::new()
        .set_file_name("export.mp4")
        .add_filter("MP4 视频", &["mp4"])
        .save_file()
        .map(|p| p.to_string_lossy().into_owned())
}

/// 保存前端 Canvas 渲染的透明 PNG（字幕/标注/箭头），供导出时 overlay 合成
#[tauri::command]
pub(crate) fn save_overlay_png(path: String, data_url: String) -> Result<String, String> {
    use base64::Engine;
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| "不是合法的 PNG data URL".to_owned())?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("PNG 解码失败：{e}"))?;
    let safe_name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let out = cache_dir().join(format!("overlay_{safe_name}.png"));
    std::fs::write(&out, &bytes).map_err(|e| format!("保存叠加图失败：{e}"))?;
    Ok(out.to_string_lossy().into_owned())
}

/// 保存标注图片（data URL）到缓存目录，返回可供 Canvas/导出使用的路径
#[tauri::command]
pub(crate) fn save_annotation_image(name: String, data_url: String) -> Result<String, String> {
    use base64::Engine;
    let comma = data_url
        .find(',')
        .ok_or_else(|| "非法图片 data URL".to_owned())?;
    let mime = &data_url[..comma];
    let ext = if mime.contains("jpeg") {
        "jpg"
    } else if mime.contains("gif") {
        "gif"
    } else if mime.contains("webp") {
        "webp"
    } else {
        "png"
    };
    let b64 = &data_url[comma + 1..];
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("图片解码失败：{e}"))?;
    let safe_name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let out = cache_dir().join(format!("ann_{safe_name}.{ext}"));
    std::fs::write(&out, &bytes).map_err(|e| format!("保存标注图片失败：{e}"))?;
    Ok(out.to_string_lossy().into_owned())
}

/// 原子化保存 .recordly 项目文件：先写临时文件，再替换目标，避免中途失败留下半截项目。
#[tauri::command]
pub(crate) fn save_project_file(path: String, content: String) -> Result<String, String> {
    let mut out = PathBuf::from(&path);
    let ext = out
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "recordly" | "json") {
        out.set_extension("recordly");
    }
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = out.with_extension("recordly.tmp");
    std::fs::write(&tmp, content).map_err(|e| format!("写入项目文件失败：{e}"))?;
    if out.exists() {
        let _ = std::fs::remove_file(&out);
    }
    std::fs::rename(&tmp, &out).map_err(|e| format!("替换项目文件失败：{e}"))?;
    Ok(out.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn read_project_file(path: String) -> Result<String, String> {
    let p = PathBuf::from(&path);
    std::fs::read_to_string(&p).map_err(|e| format!("读取项目文件失败：{e}"))
}

#[tauri::command]
pub(crate) fn pick_project_file() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Recordly 项目", &["recordly", "json"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn pick_project_save(default_name: Option<String>) -> Option<String> {
    let name = default_name
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Untitled".to_owned());
    rfd::FileDialog::new()
        .set_directory(videos_dir().join("Projects"))
        .set_file_name(&format!("{name}.recordly"))
        .add_filter("Recordly 项目", &["recordly"])
        .save_file()
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn reveal_path(path: String) {
    let p = PathBuf::from(&path);
    // 文件 → 打开所在文件夹并选中该文件；目录/URL → 直接打开
    if p.is_file() {
        let _ = Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else {
        let _ = Command::new("explorer.exe")
            .arg(&path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[tauri::command]
pub(crate) fn delete_recording(path: String) -> bool {
    let p = std::path::PathBuf::from(&path);
    // 安全检查：只允许删除 recordings 目录内的视频文件
    if !p.starts_with(videos_dir()) {
        return false;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "mp4" | "mkv" | "webm" | "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac"
    ) {
        return false;
    }
    if std::fs::remove_file(&p).is_err() {
        return false;
    }
    // 同步清理缩略图缓存与鼠标轨迹 sidecar，避免残留孤儿文件
    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
        let _ = std::fs::remove_file(cache_dir().join(format!("rec_{stem}.png")));
    }
    let _ = std::fs::remove_file(cursor::cursor_meta_path(&p));
    let _ = std::fs::remove_file(camera_output_path(&p));
    let _ = std::fs::remove_file(camera_meta_path(&p));
    true
}

/// 读取录制时保存的鼠标轨迹与点击元数据（sidecar: <video>.cursor.json）
#[tauri::command]
pub(crate) fn get_cursor_meta(path: String) -> Option<cursor::CursorMeta> {
    cursor::load_meta(Path::new(&path))
}

#[tauri::command]
pub(crate) fn rename_recording(path: String, new_name: String) -> Option<String> {
    let p = std::path::PathBuf::from(&path);
    if !p.starts_with(videos_dir()) || !p.is_file() {
        return None;
    }
    // 清理非法文件名字符
    let safe: String = new_name
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let safe = safe.trim().to_string();
    if safe.is_empty() {
        return None;
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let target = videos_dir().join(format!("{safe}{ext}"));
    if target.exists() && target != p {
        return None;
    }
    let old_camera = camera_output_path(&p);
    let old_camera_meta = camera_meta_path(&p);
    std::fs::rename(&p, &target).ok()?;
    if old_camera.exists() {
        let _ = std::fs::rename(&old_camera, camera_output_path(&target));
    }
    if old_camera_meta.exists() {
        let _ = std::fs::rename(&old_camera_meta, camera_meta_path(&target));
    }
    // 同步重命名鼠标轨迹 sidecar
    let old_sidecar = cursor::cursor_meta_path(&p);
    if old_sidecar.exists() {
        let _ = std::fs::rename(&old_sidecar, cursor::cursor_meta_path(&target));
    }
    // 同步更新缩略图缓存名
    let old_stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let new_stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let old_thumb = cache_dir().join(format!("rec_{old_stem}.png"));
    if old_thumb.exists() {
        let _ = std::fs::rename(&old_thumb, cache_dir().join(format!("rec_{new_stem}.png")));
    }
    Some(target.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn get_storage_folders() -> Vec<String> {
    vec![
        videos_dir().to_string_lossy().into_owned(),
        videos_dir().join("Projects").to_string_lossy().into_owned(),
    ]
}

#[tauri::command]
pub(crate) fn open_storage_folder(kind: String) -> bool {
    let dir = if kind == "projects" {
        videos_dir().join("Projects")
    } else {
        videos_dir()
    };
    if !dir.exists() {
        let _ = std::fs::create_dir_all(&dir);
    }
    Command::new("explorer.exe")
        .arg(dir.to_string_lossy().into_owned())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[tauri::command]
pub(crate) fn choose_storage_folder(kind: String) -> Option<String> {
    // 录制/项目目录当前固定为应用数据目录，仅展示选择器供确认
    let _ = kind;
    rfd::FileDialog::new()
        .set_directory(videos_dir())
        .pick_folder()
        .map(|p| p.to_string_lossy().into_owned())
}
