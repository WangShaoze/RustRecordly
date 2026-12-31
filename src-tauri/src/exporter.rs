mod camera;
mod camera_soft_blur;
mod cursor;
mod filters;
mod pipeline;
mod plan;
mod process;
mod scene;

use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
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

fn default_camera_radius() -> f64 {
    0.14
}

fn default_camera_margin() -> f64 {
    0.04
}

fn default_camera_frame_style() -> String {
    "standard".to_owned()
}

fn default_soft_blur() -> f64 {
    0.5
}

/// 阴影从布尔开关改成 0–1 强度后，旧工程里的 true/false 仍需能读入：
/// true 视作原版默认强度，false 即关闭。
fn deserialize_shadow<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ShadowValue {
        Switch(bool),
        Level(f64),
    }

    Ok(match ShadowValue::deserialize(deserializer)? {
        ShadowValue::Switch(enabled) => {
            if enabled {
                0.5
            } else {
                0.0
            }
        }
        ShadowValue::Level(level) => level.clamp(0.0, 1.0),
    })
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
    /// 自由定位中心点，按整幅画布归一化；缺省时沿用 position 九宫格锚点。
    #[serde(default)]
    pub(crate) x: Option<f64>,
    #[serde(default)]
    pub(crate) y: Option<f64>,
    /// 画框占画布宽高的比例；缺省时按 scale 推导高度并保持源比例。
    #[serde(default)]
    pub(crate) box_width: Option<f64>,
    #[serde(default)]
    pub(crate) box_height: Option<f64>,
    /// 圆角半径占画框短边的比例；圆形忽略该值。
    #[serde(default = "default_camera_radius")]
    pub(crate) corner_radius: f64,
    /// 九宫格锚点到画布边缘的间距（占短边比例）。
    #[serde(default = "default_camera_margin")]
    pub(crate) margin: f64,
    /// 摄像头画面样式：standard（原始）/ soft（玻璃边框）/ hidden（不显示）
    #[serde(default = "default_camera_frame_style")]
    pub(crate) frame_style: String,
    /// 摄像头阴影强度 0–1，0 表示不画阴影；旧工程存的是布尔开关
    #[serde(default, deserialize_with = "deserialize_shadow")]
    pub(crate) shadow: f64,
    /// 柔和模糊（frame_style = soft）的强度 0–1，控制羽化带宽度与模糊量
    #[serde(default = "default_soft_blur")]
    pub(crate) soft_blur: f64,
    #[serde(default)]
    pub(crate) mirror: bool,
    /// 开启后摄像头随录屏一起缩放，合成顺序在 zoom 之前。
    #[serde(default)]
    pub(crate) follow_zoom: bool,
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

/// 隐私遮挡区域：坐标为全画幅归一化左上角，导出时对区域做真实模糊/像素化/纯色覆盖
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct BlurRegion {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) start: f64,
    pub(crate) end: f64,
    #[serde(default = "default_mask_style")]
    pub(crate) style: String,
    #[serde(default = "default_blur_strength")]
    pub(crate) strength: f64,
}

fn default_mask_style() -> String {
    "blur".to_owned()
}

fn default_blur_strength() -> f64 {
    12.0
}

impl Clip {
    fn selected_duration(&self) -> f64 {
        (self.trim_end - self.trim_start).max(0.0)
    }

    fn output_duration(&self) -> f64 {
        self.selected_duration() / self.speed.max(0.01)
    }
}

/// 导出取消控制：命令线程写取消标记并强杀 PID，导出线程负责清理半成品
#[derive(Clone, Default)]
pub(crate) struct ExportControl {
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) pid: Arc<AtomicU32>,
    /// 同一时间只允许一个导出任务，避免两个 FFmpeg 写同一目标文件
    pub(crate) running: Arc<AtomicBool>,
}

impl ExportControl {
    pub(crate) fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        let pid = self.pid.load(Ordering::SeqCst);
        if pid > 0 {
            crate::process::kill_process(pid);
        }
    }
}

pub(crate) fn default_encoder() -> String {
    "balanced".to_owned()
}

/// 把界面上的编码档位映射到真实的 x264 参数，避免“三档无效”的假选项
pub(crate) fn encoding_profile(encoder: &str) -> (&'static str, u32) {
    match encoder {
        // 优先保证导出速度：软件编码器在 1080p 上 ultrafast 比 medium 快约 8-10 倍
        "fast" => ("ultrafast", 23),
        "quality" => ("medium", 18),
        _ => ("veryfast", 21),
    }
}

#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct ExportSettings {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) format: String,
    /// 导出编码档位：fast / balanced / quality；旧工程缺省按 balanced 处理
    #[serde(default = "default_encoder")]
    pub(crate) encoder: String,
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
    pub(crate) blur_regions: Vec<BlurRegion>,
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
    if state.export.running.swap(true, Ordering::SeqCst) {
        return Err("已有导出任务进行中".to_owned());
    }
    let ffmpeg = state.ffmpeg.clone();
    let handle = app.clone();
    // 新一轮导出开始前清掉上一轮可能残留的取消标记
    state.export.cancel.store(false, Ordering::SeqCst);
    state.export.pid.store(0, Ordering::SeqCst);
    let control = state.export.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run_export(&ffmpeg, &clips, &settings, &handle, &control)
    })
    .await;
    state.export.running.store(false, Ordering::SeqCst);
    let result = result.map_err(|e| format!("导出线程失败：{e}"))?;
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
    control: &ExportControl,
) -> Result<String, String> {
    run_export_inner(
        ffmpeg,
        clips,
        settings,
        &|progress| {
            let _ = app.emit("export-progress", progress);
        },
        control,
    )
}

pub(crate) fn run_export_inner(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    progress_cb: &dyn Fn(f32),
    control: &ExportControl,
) -> Result<String, String> {
    pipeline::run(ffmpeg, clips, settings, progress_cb, control)
}

/// 取消正在进行的导出：写取消标记并结束 FFmpeg 子进程
#[tauri::command]
pub(crate) fn cancel_export(state: State<'_, AppState>) -> bool {
    state.export.request_cancel();
    true
}
