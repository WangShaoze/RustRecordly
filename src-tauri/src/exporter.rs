mod cursor;
mod filters;
mod pipeline;
mod plan;
mod process;

use crate::state::AppState;
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, Emitter, State};

// ---------- 导出配置 ----------
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct Clip {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) duration: f64,
    pub(crate) trim_start: f64,
    pub(crate) trim_end: f64,
    pub(crate) speed: f64,
    pub(crate) muted: bool,
    #[serde(default = "default_volume")]
    pub(crate) volume: f64,
}

fn default_volume() -> f64 {
    1.0
}

fn default_camera_position() -> String {
    "bottomRight".to_owned()
}

fn default_camera_shape() -> String {
    "round".to_owned()
}

fn default_camera_scale() -> f64 {
    1.0
}

fn default_visible() -> bool {
    true
}

/// 独立摄像头/音频轨片段。timeline_start 是相对整条录屏时间轴的输出秒数。
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct MediaClip {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) kind: String,
    pub(crate) trim_start: f64,
    pub(crate) trim_end: f64,
    pub(crate) speed: f64,
    pub(crate) timeline_start: f64,
    #[serde(default = "default_camera_position")]
    pub(crate) position: String,
    #[serde(default = "default_camera_shape")]
    pub(crate) shape: String,
    #[serde(default = "default_camera_scale")]
    pub(crate) scale: f64,
    #[serde(default)]
    pub(crate) muted: bool,
    #[serde(default = "default_volume")]
    pub(crate) volume: f64,
    #[serde(default = "default_visible")]
    pub(crate) visible: bool,
}

impl MediaClip {
    fn output_duration(&self) -> f64 {
        (self.trim_end - self.trim_start).max(0.0) / self.speed.max(0.01)
    }
}

/// 字幕/标注叠加项：前端把内容渲染成透明 PNG，后端按输出时间区间 overlay
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct OverlayItem {
    path: String,
    start: f64,
    end: f64,
    #[serde(default)]
    blur_region: Option<Vec<f64>>, // [x, y, w, h] 相对 0-1；有值则对该区域做局部模糊
}

impl Clip {
    fn selected_duration(&self) -> f64 {
        (self.trim_end - self.trim_start).max(0.0)
    }

    fn output_duration(&self) -> f64 {
        self.selected_duration() / self.speed.max(0.01)
    }
}

#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct ExportSettings {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) format: String,
    pub(crate) background: String,
    pub(crate) padding: u32,
    pub(crate) blur: u32,
    pub(crate) shadow: bool,
    pub(crate) shadow_depth: u32,
    pub(crate) corner_radius: u32,
    pub(crate) output_path: String,
    #[serde(default)]
    pub(crate) overlays: Vec<OverlayItem>,
    #[serde(default)]
    pub(crate) zooms: Vec<crate::cursor::ZoomItem>,
    #[serde(default)]
    pub(crate) background_image: Option<String>,
    #[serde(default)]
    pub(crate) cursor: Option<crate::cursor::CursorRenderConfig>,
    /// None 兼容旧项目；Some 表示屏幕原声已拆到独立音频轨，避免重复混音。
    #[serde(default)]
    pub(crate) media_clips: Option<Vec<MediaClip>>,
}

#[tauri::command]
pub(crate) async fn export_video(
    app: AppHandle,
    clips: Vec<Clip>,
    settings: ExportSettings,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let ffmpeg = state.ffmpeg.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run_export(&ffmpeg, &clips, &settings, &handle)
    })
    .await
    .map_err(|e| format!("导出线程失败：{e}"))?;
    match result {
        Ok(path) => Ok(serde_json::json!({ "ok": true, "path": path })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e })),
    }
}

fn run_export(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    app: &AppHandle,
) -> Result<String, String> {
    run_export_inner(ffmpeg, clips, settings, &|progress| {
        let _ = app.emit("export-progress", progress);
    })
}

pub(crate) fn run_export_inner(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    progress_cb: &dyn Fn(f32),
) -> Result<String, String> {
    pipeline::run(ffmpeg, clips, settings, progress_cb)
}
