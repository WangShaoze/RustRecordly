use super::support::test_cfg;
use crate::cursor::{self, ZoomItem, ZoomPanRequest};
use crate::diagnostics::ffmpeg_version;
use crate::find_ffmpeg;
use crate::process::no_window;
use crate::recording::{ffmpeg_args, CameraOverlay};
use std::path::Path;
use std::process::{Command, Stdio};

#[test]
fn ffmpeg_is_available() {
    let ffmpeg = find_ffmpeg();
    assert!(ffmpeg.is_file(), "找不到 ffmpeg：{}", ffmpeg.display());
    let (ok, version) = ffmpeg_version(&ffmpeg);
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
        let last_input = args
            .iter()
            .rposition(|arg| arg == "-i")
            .expect("missing -i");
        let vf = args
            .iter()
            .position(|arg| arg == "-vf")
            .expect("missing -vf");
        assert!(
            vf > last_input,
            "-vf 必须在所有 -i 之后：{}",
            args.join(" ")
        );
        assert!(
            args.iter().any(|arg| arg.contains("draw_mouse=0")),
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
        !args.iter().any(|arg| arg == "video=dummy-camera"),
        "屏幕录制进程不应再接入摄像头：{}",
        args.join(" ")
    );
    assert!(
        !args.iter().any(|arg| arg.contains("overlay=")),
        "摄像头不应在录制阶段烧进屏幕画面：{}",
        args.join(" ")
    );
}

/// 导出的 zoompan 滤镜表达式必须能被真实 ffmpeg 接受（smoothstep 公式、逗号、引号）
#[test]
fn zoompan_filter_parses_in_real_ffmpeg() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let zoom = ZoomItem {
        start: 0.5,
        end: 2.5,
        focus_x: 0.15,
        focus_y: 0.85,
        amount: 2.0,
    };
    let zoompan = cursor::zoompan_filter(ZoomPanRequest {
        input: "[0:v]",
        output: "[z]",
        zoom: &zoom,
        fps: 30,
        width: 640,
        height: 360,
    });
    let graph = format!("{zoompan};[z]format=yuv420p[o]");
    let mut command = Command::new(&ffmpeg);
    command
        .arg("-hide_banner")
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
    no_window(&mut command);
    let output = command.output().expect("无法执行 ffmpeg");
    assert!(
        output.status.success(),
        "zoompan 滤镜解析失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
