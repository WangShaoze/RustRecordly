use crate::cursor::{self, ZoomItem};
use crate::diagnostics::{ffmpeg_version, find_loopback_device, probe_dshow_devices};
use crate::exporter::{run_export_inner, Clip, ExportSettings, MediaClip};
use crate::find_ffmpeg;
use crate::media::probe_video_meta;
use crate::process::no_window;
use crate::recording::{ffmpeg_args, CameraOverlay, RecordConfig, RecordMode, RecordingSession};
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
                probe_dshow_devices(&find_ffmpeg())
                    .microphones
                    .into_iter()
                    .next()
            } else {
                None
            },
            system_audio_device: None,
            camera: None,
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

    #[test]
    fn camera_is_not_burned_into_screen_video() {
        let mut cfg = test_cfg(false);
        cfg.camera = Some(CameraOverlay {
            device: "dummy-camera".to_owned(),
            position: "bottomRight".to_owned(),
            shape: "round".to_owned(),
            scale: 1.0,
        });
        let args = ffmpeg_args(&cfg, Path::new("out.mp4"));
        assert!(
            !args.iter().any(|a| a == "video=dummy-camera"),
            "屏幕录制进程不应再接入摄像头：{}",
            args.join(" ")
        );
        assert!(
            !args.iter().any(|a| a.contains("overlay=")),
            "摄像头不应在录制阶段烧进屏幕画面：{}",
            args.join(" ")
        );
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

        let session =
            RecordingSession::start(&ff, test_cfg(false), out.clone()).expect("录制会话启动失败");
        std::thread::sleep(Duration::from_millis(2500));
        let path = session.finish(&ff).expect("封装失败");
        assert!(path.exists(), "没有产出文件：{}", path.display());

        let meta = probe_video_meta(&ff, &path);
        assert!(meta.is_some(), "ffprobe 无法读取产出文件");
        let meta = meta.unwrap();
        assert!(meta.duration > 1.0, "视频时长异常：{}", meta.duration);
        assert_eq!(meta.width, 1280);
        assert_eq!(meta.height, 720);
        println!(
            "产出 OK: 时长 {}s, {}x{}",
            meta.duration, meta.width, meta.height
        );
        let _ = std::fs::remove_file(&path);
    }

    /// 暂停 → 恢复 → 停止：验证分段拼接后依然可播放，且总时长接近录制时长
    #[test]
    fn pause_resume_segments_concat() {
        let ff = find_ffmpeg();
        let out = std::env::temp_dir().join("recordly-test-pause.mp4");
        let _ = std::fs::remove_file(&out);

        let mut session =
            RecordingSession::start(&ff, test_cfg(false), out.clone()).expect("录制会话启动失败");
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
        gen.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("color=c=blue:s=640x360:d=2.5:r=30")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg(&src)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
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
            clicks: vec![cursor::ClickEvent {
                t: 0.2,
                x: 0.25,
                y: 0.5,
                button: 0,
            }],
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
            media_clips: None,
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
        dec.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-ss")
            .arg("1.2")
            .arg("-i")
            .arg(&out_mp4)
            .arg("-frames:v")
            .arg("1")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgb24")
            .arg("pipe:1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        no_window(&mut dec);
        let out = dec.output().unwrap();
        assert!(out.status.success());
        let red_px = out
            .stdout
            .chunks_exact(3)
            .filter(|p| p[0] > 200 && p[1] < 60 && p[2] < 60)
            .count();
        assert!(
            red_px > 100,
            "成片里应烧录了红色光标（红色像素数={red_px}）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 摄像头轨在 zoom 之后叠加：开启录屏缩放前后，红色摄像头的像素边界必须保持一致。
    #[test]
    fn export_camera_size_is_not_changed_by_zoom() {
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("rl-camera-zoom-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("screen.mp4");
        let camera = dir.join("camera.mp4");
        for (path, source) in [
            (&src, "color=c=blue:s=640x360:d=2:r=15"),
            (&camera, "color=c=red:s=160x160:d=2:r=15"),
        ] {
            let mut gen = Command::new(&ff);
            gen.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(source)
            .args(["-pix_fmt", "yuv420p"])
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            no_window(&mut gen);
            assert!(gen.status().unwrap().success());
        }

        let run_case = |zoomed: bool| {
            let output = dir.join(if zoomed { "zoomed.mp4" } else { "plain.mp4" });
            let settings = ExportSettings {
                width: 640,
                height: 360,
                fps: 15,
                format: "mp4".into(),
                background: "#dbe7ff".into(),
                padding: 0,
                blur: 0,
                shadow: false,
                shadow_depth: 0,
                corner_radius: 0,
                output_path: output.to_string_lossy().into_owned(),
                overlays: Vec::new(),
                zooms: if zoomed {
                    vec![ZoomItem {
                        start: 0.0,
                        end: 2.0,
                        focus_x: 0.5,
                        focus_y: 0.5,
                        amount: 2.0,
                    }]
                } else {
                    Vec::new()
                },
                background_image: None,
                cursor: None,
                media_clips: Some(vec![MediaClip {
                    id: "camera-1".into(),
                    path: camera.to_string_lossy().into_owned(),
                    kind: "camera".into(),
                    trim_start: 0.0,
                    trim_end: 2.0,
                    speed: 1.0,
                    timeline_start: 0.0,
                    position: "bottomRight".into(),
                    shape: "rect".into(),
                    scale: 1.0,
                    muted: true,
                    volume: 1.0,
                    visible: true,
                }]),
            };
            let clips = vec![Clip {
                id: "screen".into(),
                path: src.to_string_lossy().into_owned(),
                name: "screen".into(),
                duration: 2.0,
                trim_start: 0.0,
                trim_end: 2.0,
                speed: 1.0,
                muted: true,
                volume: 1.0,
            }];
            run_export_inner(&ff, &clips, &settings, &|_| {}).expect("摄像头导出失败");
            output
        };

        fn red_bounds(ff: &Path, path: &Path) -> (i32, i32, i32, i32) {
            let mut dec = Command::new(ff);
            dec.args(["-hide_banner", "-loglevel", "error", "-ss", "1.0", "-i"])
                .arg(path)
                .args([
                    "-frames:v",
                    "1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "pipe:1",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            no_window(&mut dec);
            let out = dec.output().unwrap();
            assert!(out.status.success());
            let mut bounds = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for (i, px) in out.stdout.chunks_exact(3).enumerate() {
                if px[0] < 180 || px[1] >= 80 || px[2] >= 80 {
                    continue;
                }
                let x = (i % 640) as i32;
                let y = (i / 640) as i32;
                bounds.0 = bounds.0.min(x);
                bounds.1 = bounds.1.min(y);
                bounds.2 = bounds.2.max(x);
                bounds.3 = bounds.3.max(y);
            }
            assert!(
                bounds.2 > bounds.0 && bounds.3 > bounds.1,
                "成片没有摄像头红色画面"
            );
            bounds
        }

        let plain = red_bounds(&ff, &run_case(false));
        let zoomed = red_bounds(&ff, &run_case(true));
        for (a, b) in [plain.0, plain.1, plain.2, plain.3]
            .into_iter()
            .zip([zoomed.0, zoomed.1, zoomed.2, zoomed.3])
        {
            assert!(
                (a - b).abs() <= 2,
                "zoom 改变了摄像头位置或尺寸：{plain:?} vs {zoomed:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 两条摄像头轨和两条音频轨必须同时进入成片，并覆盖圆角/圆形蒙版。
    #[test]
    fn export_supports_multiple_camera_and_audio_tracks() {
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("rl-multitrack-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let screen = dir.join("screen.mp4");
        let red = dir.join("red.mp4");
        let green = dir.join("green.mp4");
        let audio1 = dir.join("a1.wav");
        let audio2 = dir.join("a2.wav");
        for (path, source) in [
            (&screen, "color=c=blue:s=640x360:d=1:r=15"),
            (&red, "color=c=red:s=128x128:d=1:r=15"),
            (&green, "color=c=green:s=128x128:d=1:r=15"),
            (&audio1, "sine=frequency=440:duration=1"),
            (&audio2, "sine=frequency=880:duration=1"),
        ] {
            let mut gen = Command::new(&ff);
            gen.args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(source)
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            no_window(&mut gen);
            assert!(gen.status().unwrap().success());
        }
        let media = |id: &str, path: &Path, kind: &str, position: &str, shape: &str| MediaClip {
            id: id.into(),
            path: path.to_string_lossy().into_owned(),
            kind: kind.into(),
            trim_start: 0.0,
            trim_end: 1.0,
            speed: 1.0,
            timeline_start: 0.0,
            position: position.into(),
            shape: shape.into(),
            scale: 0.6,
            muted: false,
            volume: 0.8,
            visible: true,
        };
        let output = dir.join("out.mp4");
        let settings = ExportSettings {
            width: 640,
            height: 360,
            fps: 15,
            format: "mp4".into(),
            background: "#dbe7ff".into(),
            padding: 0,
            blur: 0,
            shadow: false,
            shadow_depth: 0,
            corner_radius: 0,
            output_path: output.to_string_lossy().into_owned(),
            overlays: Vec::new(),
            zooms: Vec::new(),
            background_image: None,
            cursor: None,
            media_clips: Some(vec![
                media("c1", &red, "camera", "bottomRight", "round"),
                media("c2", &green, "camera", "topLeft", "circle"),
                media("a1", &audio1, "audio", "bottomRight", "round"),
                media("a2", &audio2, "audio", "bottomRight", "round"),
            ]),
        };
        let clips = vec![Clip {
            id: "screen".into(),
            path: screen.to_string_lossy().into_owned(),
            name: "screen".into(),
            duration: 1.0,
            trim_start: 0.0,
            trim_end: 1.0,
            speed: 1.0,
            muted: true,
            volume: 1.0,
        }];
        run_export_inner(&ff, &clips, &settings, &|_| {}).expect("多轨导出失败");

        let mut dec = Command::new(&ff);
        dec.args(["-hide_banner", "-loglevel", "error", "-ss", "0.5", "-i"])
            .arg(&output)
            .args([
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        no_window(&mut dec);
        let frame = dec.output().unwrap();
        assert!(frame.status.success());
        let red_px = frame
            .stdout
            .chunks_exact(3)
            .filter(|p| p[0] > 160 && p[1] < 100 && p[2] < 100)
            .count();
        let green_px = frame
            .stdout
            .chunks_exact(3)
            .filter(|p| p[1] > 100 && p[0] < 100 && p[2] < 100)
            .count();
        assert!(
            red_px > 100 && green_px > 100,
            "多摄像头画面缺失：red={red_px}, green={green_px}"
        );

        let mut dec = Command::new(&ff);
        dec.args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(&output)
            .args(["-map", "0:a:0", "-f", "s16le", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        no_window(&mut dec);
        let audio = dec.output().unwrap();
        assert!(audio.status.success(), "多轨成片缺少音频");
        assert!(audio
            .stdout
            .chunks_exact(2)
            .any(|p| i16::from_le_bytes([p[0], p[1]]).abs() > 100));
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
        };
        let session = RecordingSession::start(&ff, cfg.clone(), out.clone()).expect("启动录制失败");
        let mut child = Command::new("python")
            .arg(&py)
            .spawn()
            .expect("启动鼠标模拟脚本失败");
        let _ = child.wait();
        let path = session.finish(&ff).expect("封装失败");
        assert!(path.exists());

        let meta = cursor::load_meta(&path).expect("应生成 .cursor.json sidecar");
        println!(
            "采样点数={} 点击数={} 点击详情={:?}",
            meta.points.len(),
            meta.clicks.len(),
            meta.clicks
                .iter()
                .map(|c| (c.t, c.x, c.y))
                .collect::<Vec<_>>()
        );
        assert!(meta.points.len() > 50, "轨迹点过少");
        assert!(meta.clicks.len() >= 3, "应至少捕获到 3 次真实鼠标左键点击");
        // 预期三次点击的归一化坐标：(0.25,0.333)、(0.656,0.667)、(0.469,0.5)
        let expected = [(0.25, 0.3333), (0.6563, 0.6667), (0.4688, 0.5)];
        let mut matched = 0;
        for (ex, ey) in expected {
            if meta
                .clicks
                .iter()
                .any(|c| (c.x - ex).abs() < 0.01 && (c.y - ey).abs() < 0.01)
            {
                matched += 1;
            }
        }
        assert_eq!(
            matched, 3,
            "3 个预期位置点击都应被精确捕获（±0.01），实际匹配 {matched}"
        );
        assert!(meta.clicks.iter().all(|c| c.t > 0.2 && c.t < 8.0));
        // 原始画面 draw_mouse=0（不烧死系统光标）
        let args = ffmpeg_args(&cfg, &out);
        assert!(args.iter().any(|a| a.contains("draw_mouse=0")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 系统声音 + 摄像头：走「旁路音频进程 + 摄像头叠加」，收尾应得到带音轨的成片。
    /// 本机没有回环设备 / 摄像头时自动跳过。
    #[test]
    fn records_with_camera_and_system_audio() {
        let ff = find_ffmpeg();
        if !ff.is_file() {
            return;
        }
        let devices = probe_dshow_devices(&ff);
        let loop_dev = find_loopback_device(&devices.microphones);
        let cam = devices.cameras.first().cloned();
        let (Some(loop_dev), Some(cam)) = (loop_dev, cam) else {
            println!("跳过：本机没有系统声音回环设备或摄像头");
            return;
        };
        let dir = std::env::temp_dir().join("recordly-test-cam-audio");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("screen.mp4");
        let cfg = RecordConfig {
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
            system_audio_device: Some(loop_dev),
            camera: Some(CameraOverlay {
                device: cam,
                position: "bottomRight".to_owned(),
                shape: "round".to_owned(),
                scale: 1.0,
            }),
            crf: 30,
        };
        let session = RecordingSession::start(&ff, cfg, out.clone()).expect("启动录制失败");
        std::thread::sleep(Duration::from_secs(3));
        let path = session.finish(&ff).expect("封装失败");
        assert!(path.exists());
        assert_eq!(path.file_name().unwrap(), "screen.mp4");

        // 屏幕轨只保留画面：音频必须独立成轨，而不是混进 MP4
        let mut cmd = Command::new(&ff);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-i")
            .arg(&path)
            .arg("-map")
            .arg("0:a")
            .arg("-f")
            .arg("null")
            .arg("-")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let probe = cmd.output().expect("无法执行 ffmpeg");
        assert!(
            !probe.status.success(),
            "屏幕轨不应再混入音频：{}",
            String::from_utf8_lossy(&probe.stderr)
        );

        // 系统声音独立成 system.m4a，并且确实有音轨
        let system_track = crate::recording::audio_output_path(&path, "system");
        assert!(system_track.is_file(), "缺少独立系统音频轨");
        let mut cmd = Command::new(&ff);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-i")
            .arg(&system_track)
            .arg("-map")
            .arg("0:a")
            .arg("-f")
            .arg("null")
            .arg("-")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let probe = cmd.output().expect("无法执行 ffmpeg");
        assert!(
            probe.status.success(),
            "系统音频轨没有声音：{}",
            String::from_utf8_lossy(&probe.stderr)
        );

        // 摄像头独立成 camera.mp4
        assert!(
            crate::recording::camera_output_path(&path).is_file(),
            "缺少独立摄像头轨"
        );
        // 工程文件必须列出独立素材
        let project_file = crate::recording::project_file_path(&path);
        assert!(project_file.is_file(), "缺少 project.recordly");
        let project = std::fs::read_to_string(&project_file).unwrap();
        assert!(project.contains("recordly-project"));
        assert!(project.contains("system.m4a"));
        assert!(project.contains("camera.mp4"));

        // 帧数必须接近 30fps×3s：防止多路采集把画面拖到 1~4fps 的回归
        let mut cmd = Command::new(&ff);
        cmd.arg("-hide_banner")
            .arg("-i")
            .arg(&path)
            .arg("-map")
            .arg("0:v")
            .arg("-f")
            .arg("null")
            .arg("-")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let decoded = cmd.output().expect("无法执行 ffmpeg");
        let text = String::from_utf8_lossy(&decoded.stderr);
        let frames = text
            .rsplit("frame=")
            .next()
            .and_then(|s| s.split_whitespace().next())
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        assert!(frames >= 60, "3 秒录制只产出了 {frames} 帧，采集被严重拖慢");

        // 分段等中间文件都应清理干净，只保留工程素材
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                !matches!(
                    n.as_str(),
                    "screen.mp4"
                        | "camera.mp4"
                        | "mic.m4a"
                        | "system.m4a"
                        | "project.recordly"
                        | "recording.json"
                        | "screen.mp4.camera.json"
                ) && !n.ends_with(".cursor.json")
            })
            .collect();
        assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
