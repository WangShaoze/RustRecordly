use super::{recording_metadata, ProjectMeta};
use crate::media::gen_thumbnail;
use crate::paths::{cache_dir, videos_dir};
use crate::recording::camera_output_path;
use crate::state::AppState;
use serde_json::Value;
use std::fs::DirEntry;
use std::path::{Path, PathBuf};
use tauri::State;

pub(super) fn list(state: State<AppState>) -> Vec<ProjectMeta> {
    let mut projects = Vec::new();
    let Ok(entries) = std::fs::read_dir(videos_dir()) else {
        return projects;
    };
    for entry in entries.flatten() {
        if let Some(project) = read_project(&state, &entry) {
            projects.push(project);
        }
    }
    projects.sort_by(|left, right| right.created.cmp(&left.created));
    projects
}

fn read_project(state: &State<AppState>, entry: &DirEntry) -> Option<ProjectMeta> {
    let dir = entry.path();
    if !dir.is_dir() {
        return None;
    }
    let screen = dir.join("screen.mp4");
    let file = dir.join("project.recordly");
    if !screen.is_file() && !file.is_file() {
        return None;
    }
    let metadata = recording_metadata(&dir);
    let name = project_name(&dir, &metadata);
    let created = project_created(entry, &metadata);
    let duration = metadata
        .as_ref()
        .and_then(|value| value["duration"].as_f64())
        .unwrap_or(0.0);
    let audio = project_audio(&metadata);
    let dir_name = dir
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".to_owned());
    let thumb = prepare_thumbnail(&state.ffmpeg, &screen, &dir_name);
    Some(ProjectMeta {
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
    })
}

fn project_name(dir: &Path, metadata: &Option<Value>) -> String {
    metadata
        .as_ref()
        .and_then(|value| value["name"].as_str())
        .map(str::to_owned)
        .or_else(|| {
            dir.file_name()
                .map(|value| value.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "录制项目".to_owned())
}

fn project_created(entry: &DirEntry, metadata: &Option<Value>) -> String {
    metadata
        .as_ref()
        .and_then(|value| value["createdAt"].as_str())
        .map(str::to_owned)
        .or_else(|| {
            entry
                .metadata()
                .ok()
                .and_then(|value| value.modified().ok())
                .map(|time| chrono::DateTime::<chrono::Local>::from(time).to_rfc3339())
        })
        .unwrap_or_default()
}

fn project_audio(metadata: &Option<Value>) -> Vec<String> {
    metadata
        .as_ref()
        .and_then(|value| value["audio"].as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["kind"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// 缩略图缓存名按项目目录名生成，已有缓存时不重复生成。
fn prepare_thumbnail(ffmpeg: &Path, screen: &Path, dir_name: &str) -> PathBuf {
    let thumb = cache_dir().join(format!("proj_{dir_name}.png"));
    if screen.is_file() && !thumb.exists() && !gen_thumbnail(ffmpeg, screen, &thumb, Some("0.5")) {
        let _ = std::fs::remove_file(&thumb);
        gen_thumbnail(ffmpeg, screen, &thumb, None);
    }
    thumb
}
