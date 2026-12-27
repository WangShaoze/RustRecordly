mod args;
mod process;
mod segments;
mod session;

pub(crate) use args::ffmpeg_args;
pub(crate) use session::RecordingSession;

use std::path::{Path, PathBuf};

// ---------- 录制配置 ----------
#[derive(Clone)]
pub(crate) enum RecordMode {
    /// 指定屏幕/区域（坐标为虚拟桌面中的物理像素）
    Screen { x: i32, y: i32, w: u32, h: u32 },
    /// 单个窗口（gdigrab hwnd）；w/h 为窗口客户区尺寸
    Window { hwnd: isize, w: u32, h: u32 },
}

/// 摄像头画中画：独立录制视频轨，预览和导出时再叠加到屏幕画面
#[derive(Clone)]
pub(crate) struct CameraOverlay {
    pub(crate) device: String,
    /// topLeft / topCenter / topRight / middleLeft / middleCenter / middleRight / bottomLeft / bottomCenter / bottomRight
    pub(crate) position: String,
    /// round / rect / circle
    pub(crate) shape: String,
    /// 相对默认画中画高度的缩放比例
    pub(crate) scale: f32,
}

#[derive(Clone)]
pub(crate) struct RecordConfig {
    pub(crate) mode: RecordMode,
    /// 捕获区域左上角在虚拟桌面中的物理像素坐标（用于把 GetCursorPos 归一化到画面 0..1）
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
    /// DXGI 输出索引（0 = 主显示器）；ddagrab 的 offset_x/y 相对该显示器左上角
    pub(crate) output_idx: usize,
    pub(crate) fps: u32,
    pub(crate) mic_device: Option<String>,
    /// 系统声音回环设备（立体声混音 / What U Hear 等 dshow 音频设备）
    pub(crate) system_audio_device: Option<String>,
    /// 摄像头画中画（可选）
    pub(crate) camera: Option<CameraOverlay>,
    pub(crate) crf: u32,
}

/// 摄像头轨最终文件：与屏幕轨同目录的 camera.mp4
pub(crate) fn camera_output_path(output: &Path) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("camera.mp4")
}

pub(crate) fn camera_meta_path(output: &Path) -> PathBuf {
    let mut path = output.as_os_str().to_os_string();
    path.push(".camera.json");
    PathBuf::from(path)
}

/// 独立音频轨最终文件：dir/mic.m4a、dir/system.m4a
pub(crate) fn audio_output_path(output: &Path, kind: &str) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{kind}.m4a"))
}

/// 项目工程文件：dir/project.recordly
pub(crate) fn project_file_path(output: &Path) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("project.recordly")
}
