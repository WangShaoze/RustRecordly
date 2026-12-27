//! 独立悬浮录制条（原生 Win32 GDI 实现，不依赖 WebView2）。
//!
//! 为什么不用 WebView2 窗口：
//! * 实测（Windows 10 19045 + WebView2）：给顶层窗口设置
//!   `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` 后，普通 Win32 窗口会被
//!   DXGI Desktop Duplication / gdigrab 真正「抠掉」（露出后面的桌面），
//!   但 WebView2 的子 DirectComposition 合成表面不被系统剔除，录像里在悬浮条
//!   位置留下一个与窗口形状完全一致的纯黑矩形（即使窗口是不透明的也不行）。
//! * 改用纯 Win32 GDI 窗口后，`WDA_EXCLUDEFROMCAPTURE` 能正常生效，
//!   悬浮条在显示器上正常显示、录像里完全不出现。
//!
//! 该窗口自带 GDI+ 抗锯齿的胶囊 HUD 外观（跟随应用浅色/深色/午夜蓝主题）、
//! 柔和投影、矢量图标、拖拽与位置记忆，以及倒计时/录制/暂停/封装状态展示，
//! 所有操作直接读写进程内的 `AppState`，无需前端参与。

mod camera_preview;
mod draw;
pub(crate) mod ffi;
mod region;
mod view;
mod window;

pub(crate) use camera_preview::preview_filter as camera_preview_filter;
pub(crate) use camera_preview::spawn_pipe_reader as spawn_camera_pipe;
pub(crate) use camera_preview::suspend as suspend_camera_preview;
pub(crate) use view::BarSettings;
pub use window::{hide, run_demo, set_settings, set_theme, show};
