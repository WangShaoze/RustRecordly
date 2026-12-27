#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! RustRecordly 后端：FFmpeg 录制 / 探测 / 缩略图 / 导出（复用 legacy 逻辑，通过 Tauri 命令暴露）

mod bar;
mod capture;
mod control;
mod cursor;
mod diagnostics;
mod exporter;
mod file_store;
mod library;
mod media;
mod paths;
mod process;
mod project;
mod recording;
mod state;
#[cfg(test)]
mod tests;
mod wasapi;
mod window;

pub(crate) use control::{discard_session, stop_session};
pub use paths::find_ffmpeg;
pub(crate) use process::boot_log;
pub(crate) use state::AppState;
pub(crate) use window::hide_bar_and_show_main;

fn main() {
    window::run();
}
