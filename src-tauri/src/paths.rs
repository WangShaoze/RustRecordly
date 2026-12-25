use std::path::PathBuf;
use std::sync::OnceLock;

// ---------- 基础路径 ----------
pub(crate) fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

// 数据根目录：安装到 Program Files 时 exe 同级目录不可写，
// 录制视频必须落在用户可写目录（%LOCALAPPDATA%\<identifier>）。
pub(crate) static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn data_root() -> PathBuf {
    DATA_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| base_dir().join("data"))
}

pub(crate) fn videos_dir() -> PathBuf {
    let d = data_root().join("videos");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub(crate) fn cache_dir() -> PathBuf {
    let d = data_root().join("cache");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// 查找 FFmpeg：安装态在 exe 旁的 tools/ 或 resources/ 下，开发态在仓库 tools/ 下。
pub fn find_ffmpeg() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("tools/ffmpeg.exe"));
            candidates.push(dir.join("ffmpeg.exe"));
            candidates.push(dir.join("resources/tools/ffmpeg.exe"));
            candidates.push(dir.join("resources/ffmpeg.exe"));
            candidates.push(dir.join("../tools/ffmpeg.exe"));
        }
    }
    // 开发态：cargo 运行时的 CWD 是仓库根目录
    candidates.push(PathBuf::from("tools/ffmpeg.exe"));
    candidates.push(PathBuf::from("../tools/ffmpeg.exe"));
    candidates.push(PathBuf::from("../../tools/ffmpeg.exe"));
    candidates.push(PathBuf::from("ffmpeg.exe"));
    candidates.push(PathBuf::from(
        r"E:\develop\recordly-windows\node_modules\ffmpeg-static\ffmpeg.exe",
    ));
    for path in candidates {
        if path.is_file() {
            return path;
        }
    }
    PathBuf::from("ffmpeg")
}
