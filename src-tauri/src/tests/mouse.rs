use crate::cursor::{self, CursorMeta};
use crate::find_ffmpeg;
use crate::recording::{ffmpeg_args, RecordConfig, RecordMode, RecordingSession};
use std::path::{Path, PathBuf};
use std::process::Command;

const MOUSE_SCRIPT: &str = r#"
import ctypes, time
from ctypes import wintypes
u = ctypes.windll.user32
try:
    u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
except Exception:
    u.SetProcessDPIAware()
u.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
u.SendInput.argtypes = [wintypes.UINT, ctypes.c_void_p, ctypes.c_int]

class MI(ctypes.Structure):
    _fields_ = [('dx', wintypes.LONG), ('dy', wintypes.LONG), ('mouseData', wintypes.DWORD),
                ('dwFlags', wintypes.DWORD), ('time', wintypes.DWORD), ('dwExtraInfo', ctypes.c_size_t)]
class INP(ctypes.Structure):
    _fields_ = [('type', wintypes.DWORD), ('mi', MI)]

def btn(flags):
    arr = (INP * 1)()
    arr[0].type = 0
    arr[0].mi.dwFlags = flags
    u.SendInput(1, arr, ctypes.sizeof(INP))

time.sleep(1.2)
for (x, y) in [(160, 120), (420, 240), (300, 180)]:
    u.SetCursorPos(x, y)
    time.sleep(0.3)
    btn(0x0002)
    time.sleep(0.12)
    btn(0x0004)
    time.sleep(0.88)
"#;

/// 真实 Win32 鼠标遥测集成：录制期间由 Python ctypes 移动真实光标并点击已知像素坐标，
/// 验证 GetCursorPos / GetAsyncKeyState 采样、归一化坐标、时间戳范围与 .cursor.json 落盘。
#[test]
fn records_real_mouse_clicks_into_sidecar() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("rl-mtest-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let script = write_mouse_script(&dir);
    let output = dir.join("mouse-cap.mp4");
    let cfg = mouse_config();
    let path = capture_mouse(&ffmpeg, &script, &output, &cfg);
    assert!(path.exists());

    let meta = cursor::load_meta(&path).expect("应生成 .cursor.json sidecar");
    assert_mouse_metadata(&meta);
    // 原始画面 draw_mouse=0（不烧死系统光标）
    let args = ffmpeg_args(&cfg, &output);
    assert!(args.iter().any(|arg| arg.contains("draw_mouse=0")));
    let _ = std::fs::remove_dir_all(&dir);
}

fn write_mouse_script(dir: &Path) -> PathBuf {
    let script = dir.join("click_mouse.py");
    std::fs::write(&script, MOUSE_SCRIPT).unwrap();
    script
}

fn mouse_config() -> RecordConfig {
    RecordConfig {
        mode: RecordMode::Screen {
            x: 0,
            y: 0,
            w: 640,
            h: 360,
        },
        origin_x: 0,
        origin_y: 0,
        output_idx: 0,
        fps: 30,
        mic_device: None,
        system_audio_device: None,
        camera: None,
        crf: 28,
    }
}

fn capture_mouse(ffmpeg: &Path, script: &Path, output: &Path, cfg: &RecordConfig) -> PathBuf {
    let session =
        RecordingSession::start(ffmpeg, cfg.clone(), output.to_path_buf()).expect("启动录制失败");
    let mut child = Command::new("python")
        .arg(script)
        .spawn()
        .expect("启动鼠标模拟脚本失败");
    let _ = child.wait();
    session.finish(ffmpeg).expect("封装失败")
}

fn assert_mouse_metadata(meta: &CursorMeta) {
    println!(
        "采样点数={} 点击数={} 点击详情={:?}",
        meta.points.len(),
        meta.clicks.len(),
        meta.clicks
            .iter()
            .map(|click| (click.t, click.x, click.y))
            .collect::<Vec<_>>()
    );
    assert!(meta.points.len() > 50, "轨迹点过少");
    assert!(meta.clicks.len() >= 3, "应至少捕获到 3 次真实鼠标左键点击");
    // 预期三次点击的归一化坐标：(0.25,0.333)、(0.656,0.667)、(0.469,0.5)
    let expected = [(0.25, 0.3333), (0.6563, 0.6667), (0.4688, 0.5)];
    let mut matched = 0;
    for (expected_x, expected_y) in expected {
        if meta
            .clicks
            .iter()
            .any(|click| (click.x - expected_x).abs() < 0.01 && (click.y - expected_y).abs() < 0.01)
        {
            matched += 1;
        }
    }
    assert_eq!(
        matched, 3,
        "3 个预期位置点击都应被精确捕获（±0.01），实际匹配 {matched}"
    );
    assert!(meta
        .clicks
        .iter()
        .all(|click| click.t > 0.2 && click.t < 8.0));
}
