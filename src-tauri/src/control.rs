use crate::process::boot_log;
use crate::state::{AppState, RecordingState};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

/// 停止标记 RAII 守卫：无论成功、失败还是提前返回，都保证恢复 stopping=false
struct StoppingGuard<'a>(&'a AtomicBool);
impl Drop for StoppingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// 停止并封装当前录制。悬浮条原生窗口与 Tauri 命令共用这一条实现。
/// 整个收尾期间持有 `stopping` 标记：`get_recording_state` 会继续报告 recording=true，
/// 避免主窗口轮询在 ffmpeg 真正退出前恢复「录制中心」并把它录进视频尾部。
pub(crate) fn stop_session(state: &AppState) -> Result<PathBuf, String> {
    if state.stopping.swap(true, Ordering::SeqCst) {
        return Err("录制正在停止中".to_owned());
    }
    let _guard = StoppingGuard(&state.stopping);
    let session = state
        .recorder
        .lock()
        .unwrap()
        .take()
        .ok_or_else(|| "当前没有进行中的录制".to_owned())?;
    let path = session.finish(&state.ffmpeg)?;
    // 返回项目目录：一次录制 = 一个包含屏幕/摄像头/独立音轨/工程文件的工程文件夹
    let project_dir = path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| path.clone());
    boot_log(&format!("recording finished: {}", path.display()));
    Ok(project_dir)
}

#[tauri::command(async)]
pub(crate) fn stop_recording(state: State<AppState>) -> Result<String, String> {
    let path = stop_session(&state)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn pause_recording(state: State<AppState>) -> bool {
    if let Some(session) = state.recorder.lock().unwrap().as_mut() {
        return session.pause().is_ok();
    }
    false
}

#[tauri::command]
pub(crate) fn resume_recording(state: State<AppState>) -> bool {
    let ffmpeg = state.ffmpeg.clone();
    if let Some(session) = state.recorder.lock().unwrap().as_mut() {
        return session.resume(&ffmpeg).is_ok();
    }
    false
}

#[tauri::command]
pub(crate) fn get_recording_state(state: State<AppState>) -> RecordingState {
    // 倒计时阶段：后端还没拉起 ffmpeg，但前端需要知道「正在准备」
    if let Some(p) = state.pending.lock().unwrap().as_ref() {
        return RecordingState {
            recording: true,
            paused: false,
            elapsed_ms: 0,
            countdown_ms: p.countdown_ms,
        };
    }
    // 停止/丢弃期间 ffmpeg 可能还在写最后几帧：此时绝不能对前端报告 idle，
    // 否则主窗口轮询会立刻恢复「录制中心」并把它录进视频尾部。
    if state.stopping.load(Ordering::SeqCst) {
        return RecordingState {
            recording: true,
            paused: false,
            elapsed_ms: 0,
            countdown_ms: 0,
        };
    }
    let guard = state.recorder.lock().unwrap();
    match guard.as_ref() {
        Some(s) => RecordingState {
            recording: true,
            paused: s.is_paused(),
            elapsed_ms: s.elapsed_ms(),
            countdown_ms: 0,
        },
        None => RecordingState {
            recording: false,
            paused: false,
            elapsed_ms: 0,
            countdown_ms: 0,
        },
    }
}

pub(crate) fn discard_session(state: &AppState) -> bool {
    if state.stopping.swap(true, Ordering::SeqCst) {
        return false;
    }
    let _guard = StoppingGuard(&state.stopping);
    // 倒计时阶段丢弃：直接取消待启动的录制
    {
        let mut p = state.pending.lock().unwrap();
        if let Some(ps) = p.as_mut() {
            ps.cancelled = true;
        }
    }
    let session = state.recorder.lock().unwrap().take();
    match session {
        Some(session) => session.discard().is_ok(),
        None => false,
    }
}

#[tauri::command(async)]
pub(crate) fn discard_recording(state: State<AppState>) -> bool {
    discard_session(&state)
}
