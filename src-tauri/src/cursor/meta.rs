// ---------------- 元数据结构 ----------------

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CursorPoint {
    pub t: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ClickEvent {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    /// 0=左键 1=右键 2=中键
    #[serde(default)]
    pub button: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorMeta {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub points: Vec<CursorPoint>,
    pub clicks: Vec<ClickEvent>,
}

pub fn cursor_meta_path(video: &Path) -> PathBuf {
    video.with_extension("cursor.json")
}

pub fn load_meta(video: &Path) -> Option<CursorMeta> {
    let data = std::fs::read(cursor_meta_path(video)).ok()?;
    serde_json::from_slice(&data).ok()
}

pub fn save_meta(video: &Path, meta: &CursorMeta) -> Result<(), String> {
    let bytes = serde_json::to_vec(meta).map_err(|e| format!("序列化鼠标轨迹失败：{e}"))?;
    std::fs::write(cursor_meta_path(video), bytes).map_err(|e| format!("写入鼠标轨迹失败：{e}"))
}
