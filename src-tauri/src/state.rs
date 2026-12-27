use crate::exporter::ExportControl;
use crate::recording::RecordingSession;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Mutex};

// ---------- Tauri 命令状态 ----------
pub(crate) struct AppState {
    pub(crate) recorder: Mutex<Option<RecordingSession>>,
    pub(crate) ffmpeg: PathBuf,
    /// 正在进行倒计时的启动请求：倒计时由后端驱动，
    /// 避免主窗口隐藏后 WebView2 节流 setTimeout 导致录制永远启动不了
    pub(crate) pending: Mutex<Option<PendingStart>>,
    /// 正在停止/丢弃录制：ffmpeg 真正退出前，get_recording_state 必须继续报告
    /// recording=true，防止主窗口轮询误判为已结束而提前弹出「录制中心」，
    /// 把主窗口恢复的画面录进视频尾巴。
    pub(crate) stopping: AtomicBool,
    /// 当前 FFmpeg 导出进程的取消标记与 PID
    pub(crate) export: ExportControl,
}

/// 待启动的录制：倒计时剩余毫秒 + 取消标记
pub(crate) struct PendingStart {
    pub(crate) countdown_ms: u64,
    pub(crate) cancelled: bool,
}

#[derive(Serialize, Clone)]
pub(crate) struct RecordingState {
    pub(crate) recording: bool,
    pub(crate) paused: bool,
    pub(crate) elapsed_ms: u64,
    /// 倒计时剩余毫秒（>0 表示还在倒计时阶段）
    pub(crate) countdown_ms: u64,
}
