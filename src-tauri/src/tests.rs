use crate::cursor::{self, ZoomItem};
use crate::diagnostics::{ffmpeg_version, probe_dshow_devices};
use crate::exporter::{run_export_inner, Clip, ExportSettings};
use crate::find_ffmpeg;
use crate::media::probe_video_meta;
use crate::process::no_window;
use crate::recording::{ffmpeg_args, RecordConfig, RecordMode, RecordingSession};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

// ---------- 后端录制管线自测 ----------
// 这些用例不依赖 Tauri 运行时，直接验证「启动 → 暂停 → 恢复 → 停止 → 拼接」
// 这条链路能否真的产出可播放的视频文件（历史上界面显示在录、实际零帧）。
#[cfg(test)]
mod recording_tests {
    use super::*;

    fn test_cfg(mic: bool) -> RecordConfig {
        RecordConfig {
            mode: RecordMode::Screen {
                x: 0,
                y: 0,
                w: 1280,
                h: 720,
            },
            origin_x: 0,
            origin_y: 0,
            output_idx: 0,
            fps: 30,
            mic_device: if mic {
                probe_dshow_devices(&find_ffmpeg()).microphones.into_iter().next()
            } else {
                None
            },
            crf: 30,
        }
    }

    #[test]
    fn ffmpeg_is_available() {
        let ff = find_ffmpeg();
        assert!(ff.is_file(), "找不到 ffmpeg：{}", ff.display());
        let (ok, version) = ffmpeg_version(&ff);
        assert!(ok, "ffmpeg 无法执行：{version}");
        println!("ffmpeg: {version}");
    }

    /// 回归测试：`-vf` 是输出选项，必须位于所有 `-i` 之后。
    /// 曾因把它放在 dshow 麦克风输入前导致「Error opening input files: Invalid argument」。
    #[test]
    fn vf_filter_is_after_all_inputs() {
        for mic in [None, Some("dummy-mic".to_owned())] {
            let mut cfg = test_cfg(false);
            cfg.mic_device = mic;
            let args = ffmpeg_args(&cfg, Path::new("out.mp4"));
            let last_input = args.iter().rposition(|a| a == "-i").expect("missing -i");
            let vf = args.iter().position(|a| a == "-vf").expect("missing -vf");
            assert!(
                vf > last_input,
                "-vf 必须在所有 -i 之后：{}",
                args.join(" ")
            );
            assert!(
                args.iter().any(|a| a.contains("draw_mouse=0")),
                "默认关闭系统光标烧录，改由遥测重建光标：{}",
                args.join(" ")
            );
        }
    }

    /// 导出的 zoompan 滤镜表达式必须能被真实 ffmpeg 接受（smoothstep 公式、逗号、引号）
    #[test]
    fn zoompan_filter_parses_in_real_ffmpeg() {
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let z = ZoomItem {
            start: 0.5,
            end: 2.5,
            focus_x: 0.15,
            focus_y: 0.85,
            amount: 2.0,
        };
        let zp = cursor::zoompan_filter("[0:v]", "[z]", &z, 30, 640, 360);
        let graph = format!("{zp};[z]format=yuv420p[o]");
        let mut cmd = Command::new(&ff);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("color=c=blue:s=640x360:d=3:r=30")
            .arg("-filter_complex")
            .arg(&graph)
            .arg("-map")
            .arg("[o]")
            .arg("-f")
            .arg("null")
            .arg("-")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let out = cmd.output().expect("无法执行 ffmpeg");
        assert!(
            out.status.success(),
            "zoompan 滤镜解析失败：{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// 无麦克风的最小录制：必须产出可被 ffprobe 读出时长的文件
    #[test]
    fn records_and_produces_playable_file() {
        let ff = find_ffmpeg();
        let out = std::env::temp_dir().join("recordly-test-basic.mp4");
        let _ = std::fs::remove_file(&out);

        let session = RecordingSession::start(&ff, test_cfg(false), out.clone())
            .expect("录制会话启动失败");
        std::thread::sleep(Duration::from_millis(2500));
        let path = session.finish(&ff).expect("封装失败");
        assert!(path.exists(), "没有产出文件：{}", path.display());

        let meta = probe_video_meta(&ff, &path);
        assert!(meta.is_some(), "ffprobe 无法读取产出文件");
        let meta = meta.unwrap();
        assert!(meta.duration > 1.0, "视频时长异常：{}", meta.duration);
        assert_eq!(meta.width, 1280);
        assert_eq!(meta.height, 720);
        println!("产出 OK: 时长 {}s, {}x{}", meta.duration, meta.width, meta.height);
        let _ = std::fs::remove_file(&path);
    }

    /// 暂停 → 恢复 → 停止：验证分段拼接后依然可播放，且总时长接近录制时长
    #[test]
    fn pause_resume_segments_concat() {
        let ff = find_ffmpeg();
        let out = std::env::temp_dir().join("recordly-test-pause.mp4");
        let _ = std::fs::remove_file(&out);

        let mut session = RecordingSession::start(&ff, test_cfg(false), out.clone())
            .expect("录制会话启动失败");
        std::thread::sleep(Duration::from_millis(2000));
        session.pause().expect("暂停失败");
        std::thread::sleep(Duration::from_millis(800));
        session.resume(&ff).expect("恢复失败");
        std::thread::sleep(Duration::from_millis(2000));
        let path = session.finish(&ff).expect("封装失败");

        let meta = probe_video_meta(&ff, &path).expect("ffprobe 无法读取拼接结果");
        // 两段各约 2s，拼接后应 ≥ 3s
        assert!(
            meta.duration > 3.0,
            "拼接后时长偏短（暂停时间不应计入）：{}",
            meta.duration
        );
        println!("拼接 OK: 时长 {}s", meta.duration);
        let _ = std::fs::remove_file(&path);
    }

    /// 端到端导出集成：测试画面 + 鼠标轨迹 sidecar → 自动缩放 zoompan + 光标/点击透明轨道 → MP4，
    /// 验证完整 filter_complex 真实可跑且成片里确实烧录了红色光标像素。
    #[test]
    fn export_burns_zoom_and_cursor_into_mp4() {
        use base64::Engine as _;
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("rl-exp-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("src.mp4");
        // 生成 2.5s 640x360 纯蓝背景测试视频（无光标）
        let mut gen = Command::new(&ff);
        gen.arg("-hide_banner").arg("-loglevel").arg("error").arg("-y")
            .arg("-f").arg("lavfi").arg("-i").arg("color=c=blue:s=640x360:d=2.5:r=30")
            .arg("-pix_fmt").arg("yuv420p").arg(&src)
            .stdout(Stdio::null()).stderr(Stdio::null());
        no_window(&mut gen);
        assert!(gen.status().unwrap().success());

        let meta = cursor::CursorMeta {
            version: 1,
            width: 640,
            height: 360,
            points: (0..100)
                .map(|i| {
                    let t = i as f64 * 0.025;
                    cursor::CursorPoint { t, x: 0.25, y: 0.5 }
                })
                .collect(),
            clicks: vec![cursor::ClickEvent { t: 0.2, x: 0.25, y: 0.5, button: 0 }],
        };
        cursor::save_meta(&src, &meta).unwrap();

        // 12x12 纯红实心光标精灵
        let mut rgba = Vec::new();
        for _ in 0..144 {
            rgba.extend_from_slice(&[255, 0, 0, 255]);
        }
        let ccfg = cursor::CursorRenderConfig {
            enabled: true,
            show_cursor: true,
            size: 60.0,
            click_play: false,
            click_effect: 0,
            idle_hide: false,
            click_zoom: false,
            sprite_w: 12,
            sprite_h: 12,
            hotspot_x: 0.5,
            hotspot_y: 0.5,
            sprite_b64: base64::engine::general_purpose::STANDARD.encode(&rgba),
            ..Default::default()
        };
        let out_mp4 = dir.join("out.mp4");
        let settings = ExportSettings {
            width: 640,
            height: 360,
            fps: 30,
            format: "mp4".into(),
            background: "#dbe7ff".into(),
            padding: 0,
            blur: 0,
            shadow: false,
            shadow_depth: 0,
            corner_radius: 0,
            output_path: out_mp4.to_string_lossy().into_owned(),
            overlays: Vec::new(),
            zooms: vec![ZoomItem {
                start: 0.0,
                end: 2.4,
                focus_x: 0.25,
                focus_y: 0.5,
                amount: 2.0,
            }],
            background_image: None,
            cursor: Some(ccfg),
        };
        let clips = vec![Clip {
            id: "c1".into(),
            path: src.to_string_lossy().into_owned(),
            name: "src".into(),
            duration: 2.5,
            trim_start: 0.0,
            trim_end: 2.5,
            speed: 1.0,
            muted: true,
            volume: 1.0,
        }];
        let res = run_export_inner(&ff, &clips, &settings, &|_| {});
        assert!(res.is_ok(), "导出失败：{:?}", res.err());

        // 抽 t=1.2s 帧验证红色光标像素存在（且随缩放移动）
        let mut dec = Command::new(&ff);
        dec.arg("-hide_banner").arg("-loglevel").arg("error")
            .arg("-ss").arg("1.2").arg("-i").arg(&out_mp4)
            .arg("-frames:v").arg("1").arg("-f").arg("rawvideo").arg("-pix_fmt").arg("rgb24").arg("pipe:1")
            .stdout(Stdio::piped()).stderr(Stdio::null());
        no_window(&mut dec);
        let out = dec.output().unwrap();
        assert!(out.status.success());
        let red_px = out.stdout.chunks_exact(3).filter(|p| p[0] > 200 && p[1] < 60 && p[2] < 60).count();
        assert!(red_px > 100, "成片里应烧录了红色光标（红色像素数={red_px}）");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真实 Win32 鼠标遥测集成：录制期间由 Python ctypes 移动真实光标并点击已知像素坐标，
    /// 验证 GetCursorPos / GetAsyncKeyState 采样、归一化坐标、时间戳范围与 .cursor.json 落盘。
    #[test]
    fn records_real_mouse_clicks_into_sidecar() {
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("rl-mtest-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let py = dir.join("click_mouse.py");
        let script = r#"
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
        std::fs::write(&py, script).unwrap();

        let out = dir.join("mouse-cap.mp4");
        let cfg = RecordConfig {
            mode: RecordMode::Screen { x: 0, y: 0, w: 640, h: 360 },
            origin_x: 0,
            origin_y: 0,
            output_idx: 0,
            fps: 30,
            mic_device: None,
            crf: 28,
        };
        let session = RecordingSession::start(&ff, cfg.clone(), out.clone()).expect("启动录制失败");
        let mut child = Command::new("python").arg(&py).spawn().expect("启动鼠标模拟脚本失败");
        let _ = child.wait();
        let path = session.finish(&ff).expect("封装失败");
        assert!(path.exists());

        let meta = cursor::load_meta(&path).expect("应生成 .cursor.json sidecar");
        println!(
            "采样点数={} 点击数={} 点击详情={:?}",
            meta.points.len(),
            meta.clicks.len(),
            meta.clicks.iter().map(|c| (c.t, c.x, c.y)).collect::<Vec<_>>()
        );
        assert!(meta.points.len() > 50, "轨迹点过少");
        assert!(meta.clicks.len() >= 3, "应至少捕获到 3 次真实鼠标左键点击");
        // 预期三次点击的归一化坐标：(0.25,0.333)、(0.656,0.667)、(0.469,0.5)
        let expected = [(0.25, 0.3333), (0.6563, 0.6667), (0.4688, 0.5)];
        let mut matched = 0;
        for (ex, ey) in expected {
            if meta.clicks.iter().any(|c| (c.x - ex).abs() < 0.01 && (c.y - ey).abs() < 0.01) {
                matched += 1;
            }
        }
        assert_eq!(matched, 3, "3 个预期位置点击都应被精确捕获（±0.01），实际匹配 {matched}");
        assert!(meta.clicks.iter().all(|c| c.t > 0.2 && c.t < 8.0));
        // 原始画面 draw_mouse=0（不烧死系统光标）
        let args = ffmpeg_args(&cfg, &out);
        assert!(args.iter().any(|a| a.contains("draw_mouse=0")));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
