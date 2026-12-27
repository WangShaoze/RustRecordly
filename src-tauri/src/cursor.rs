//! 鼠标轨迹采集、自动缩放焦点计算与光标/点击特效透明轨道合成。
//!
//! 对标原版 Recordly 的核心能力：
//! - 录制时用 `GetCursorPos` + `GetAsyncKeyState` 采样鼠标轨迹与按键边沿，
//!   时间戳使用 `SessionClock`（排除暂停时长，对应源视频时间轴秒），坐标归一化到 0..1。
//! - 点击事件的 `(t, x, y)` 原样记录，绝不参与轨迹平滑，保证特效与真实点击位置/时刻严格一致。
//! - 原始画面关闭系统光标（`draw_mouse=0`），由轨迹重建光标样式/大小/回弹与点击特效，
//!   预览（前端 Canvas）与导出（本模块 RGBA 软件绘制 → qtrle alpha 中间片 → overlay）使用同一套数学模型。

mod clock;
mod effects;
mod meta;
mod motion;
mod pixels;
mod render;
mod sampler;
mod track;
mod zoom;

#[cfg(test)]
mod tests;

pub use clock::SessionClock;
#[allow(unused_imports)]
pub use effects::{draw_click_effect_progress, ClickEffectStyle};
pub use meta::{cursor_meta_path, load_meta, save_meta, ClickEvent, CursorMeta, CursorPoint};
#[allow(unused_imports)]
pub use motion::{cursor_pose_at, sample_pos, CursorMotionCfg, CursorPose};
#[allow(unused_imports)]
pub use pixels::{blit_sprite, CursorFrame, SpriteCanvas};
pub use render::CursorRenderConfig;
pub use sampler::{CaptureRegion, SamplerHandle};
pub use track::{
    render_cursor_track, temp_cursor_track_path, CleanupOnDrop, CursorRenderRequest, ExportClipSpan,
};
#[allow(unused_imports)]
pub use zoom::{
    normalize_zooms, zoom_state_at, zoompan_filter, ZoomItem, ZoomPanRequest, ZoomState,
    NEUTRAL_ZOOM,
};
