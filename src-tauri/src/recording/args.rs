use super::{CameraOverlay, RecordConfig, RecordMode};
use std::path::Path;

struct CaptureSpec {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    window_hwnd: Option<isize>,
}

impl CaptureSpec {
    fn new(cfg: &RecordConfig) -> Self {
        match &cfg.mode {
            RecordMode::Screen { x, y, w, h } => Self {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                window_hwnd: None,
            },
            RecordMode::Window { hwnd, w, h } => Self {
                x: 0,
                y: 0,
                w: *w,
                h: *h,
                window_hwnd: Some(*hwnd),
            },
        }
    }
}

/// 拼出 ffmpeg 的完整参数列表。
/// 单独抽出来是为了让「录制自检」和真实录制走完全同一条命令路径，
/// 避免自检通过、实际录制失败这种两套逻辑对不上的情况。
pub(crate) fn ffmpeg_args(cfg: &RecordConfig, output: &Path) -> Vec<String> {
    let capture = CaptureSpec::new(cfg);
    let mut args = base_args();
    append_capture_input(&mut args, cfg, &capture);
    append_screen_filter(&mut args, &capture);
    append_video_encoding(&mut args, cfg.crf, output);
    args
}

fn base_args() -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        // warning 级别：能拿到真正的告警/错误上下文，又不会刷屏逐帧统计
        "-loglevel".into(),
        "warning".into(),
        "-init_hw_device".into(),
        "d3d11va=hw".into(),
        "-filter_hw_device".into(),
        "hw".into(),
    ]
}

fn append_capture_input(args: &mut Vec<String>, cfg: &RecordConfig, capture: &CaptureSpec) {
    // 屏幕采集走 Desktop Duplication (ddagrab)：gdigrab 走 GDI BitBlt，被
    // SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除的悬浮录制条会在画面里
    // 留下纯黑矩形；ddagrab 能真正把该窗口从画面中剔除。
    // 单窗口采集只能用 gdigrab（ddagrab 无法按窗口裁切）。
    match capture.window_hwnd {
        Some(hwnd) => append_window_input(args, cfg.fps, hwnd),
        None => append_screen_input(args, cfg, capture),
    }
}

fn append_window_input(args: &mut Vec<String>, fps: u32, hwnd: isize) {
    args.push("-thread_queue_size".into());
    args.push("512".into());
    args.push("-f".into());
    args.push("gdigrab".into());
    args.push("-framerate".into());
    args.push(fps.to_string());
    args.push("-draw_mouse".into());
    args.push("0".into());
    args.push("-i".into());
    args.push(format!("hwnd=0x{:x}", hwnd as usize));
}

fn append_screen_input(args: &mut Vec<String>, cfg: &RecordConfig, capture: &CaptureSpec) {
    args.push("-f".into());
    args.push("lavfi".into());
    args.push("-i".into());
    // draw_mouse=0：不把系统光标烧死在原始画面里。
    // 光标大小/样式/颜色、点击回弹与点击特效统一由鼠标遥测在预览与导出时逐帧重建。
    args.push(format!(
        "ddagrab=framerate={}:draw_mouse=0:output_idx={}:offset_x={}:offset_y={}:video_size={}x{}",
        cfg.fps, cfg.output_idx, capture.x, capture.y, capture.w, capture.h
    ));
}

fn append_screen_filter(args: &mut Vec<String>, capture: &CaptureSpec) {
    // 摄像头由独立进程录制，屏幕轨只包含纯屏幕画面，后续 zoom 不会放大摄像头。
    // 屏幕是硬件帧需要 hwdownload；窗口是软件帧直接转 bgra。
    if capture.window_hwnd.is_none() {
        args.push("-vf".into());
        args.push("hwdownload,format=bgra".into());
    }
}

fn append_video_encoding(args: &mut Vec<String>, crf: u32, output: &Path) {
    // 屏幕轨只包含画面：麦克风与系统声音各自独立录制（mic.m4a / system.m4a），
    // 编辑器里分轨调节，导出时再混音。这样项目里每条记录都是独立、可再编辑的素材。
    args.push("-an".into());
    args.push("-c:v".into());
    args.push("libx264".into());
    args.push("-preset".into());
    args.push("veryfast".into());
    args.push("-crf".into());
    args.push(crf.to_string());
    args.push("-pix_fmt".into());
    args.push("yuv420p".into());
    // faststart：把 moov 索引放到文件头，写完即可直接播放/预览（与原版一致）
    args.push("-movflags".into());
    args.push("+faststart".into());
    // 不要加 -shortest：麦克风瞬时中断不应让屏幕录制提前收尾。
    // 录制时长由我们自己控制（停止时给 ffmpeg 写 q 优雅封装）。
    args.push(output.to_string_lossy().to_string());
}

/// 独立摄像头轨只保存原始画面，不在这里缩放、裁形或叠加。
/// 第二个输出把同一路摄像头画面缩成预览尺寸，经 stdout 交给悬浮预览窗，
/// 这样录制过程中也能看到摄像头（摄像头设备只被打开一次）。
pub(super) fn camera_args(camera: &CameraOverlay, crf: u32, output: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-thread_queue_size".into(),
        "512".into(),
        "-f".into(),
        "dshow".into(),
        "-i".into(),
        format!("video={}", camera.device),
        "-an".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-crf".into(),
        crf.to_string(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().to_string(),
        "-map".into(),
        "0:v".into(),
        "-vf".into(),
        crate::bar::camera_preview_filter(),
        "-pix_fmt".into(),
        "bgra".into(),
        "-f".into(),
        "rawvideo".into(),
        "pipe:1".into(),
    ]
}

/// 单设备音频录制参数（m4a / aac）
pub(super) fn audio_args(device: &str, output: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-thread_queue_size".into(),
        "512".into(),
        "-f".into(),
        "dshow".into(),
        "-i".into(),
        format!("audio={device}"),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-ar".into(),
        "48000".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().to_string(),
    ]
}
