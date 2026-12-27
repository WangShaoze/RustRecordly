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

mod list;
mod open;
mod write;

use crate::paths::{cache_dir, videos_dir};
use crate::recording::camera_meta_path;
use crate::state::AppState;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::State;

/// 采集元数据文件名
pub(crate) fn recording_meta_path(screen: &Path) -> PathBuf {
    screen
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("recording.json")
}

fn recording_metadata(dir: &Path) -> Option<Value> {
    std::fs::read_to_string(dir.join("recording.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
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

/// 一次录制完成后的全部磁盘产物，供初始工程构造使用。
pub(crate) struct RecordingOutput<'a> {
    pub(crate) dir: &'a Path,
    pub(crate) screen: &'a Path,
    pub(crate) camera: Option<&'a Path>,
    pub(crate) audio: &'a [(String, PathBuf)],
    pub(crate) duration_ms: u64,
}

/// 录制结束后写出 recording.json 与 project.recordly（初始工程骨架）。
pub(crate) fn write_recording_project(output: RecordingOutput<'_>) -> Result<(), String> {
    write::write(output)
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
    list::list(state)
}

/// 打开项目：返回 project.recordly 内容（不存在时按录制元数据即时生成）
#[tauri::command]
pub(crate) fn open_project(dir: String) -> Result<String, String> {
    open::open(dir)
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
