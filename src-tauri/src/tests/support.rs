use crate::diagnostics::probe_dshow_devices;
use crate::exporter::{Clip, ExportSettings, MediaClip};
use crate::find_ffmpeg;
use crate::process::no_window;
use crate::recording::{RecordConfig, RecordMode};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub(super) fn test_cfg(mic: bool) -> RecordConfig {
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

pub(super) fn export_settings(output: &Path, fps: u32) -> ExportSettings {
    ExportSettings {
        width: 640,
        height: 360,
        fps,
        format: "mp4".into(),
        encoder: "balanced".into(),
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
        blur_regions: Vec::new(),
        cursor: None,
        media_clips: None,
    }
}

pub(super) fn screen_clip(id: &str, name: &str, path: &Path, duration: f64) -> Clip {
    Clip {
        id: id.into(),
        path: path.to_string_lossy().into_owned(),
        name: name.into(),
        duration,
        trim_start: 0.0,
        trim_end: duration,
        speed: 1.0,
        muted: true,
        volume: 1.0,
    }
}

pub(super) fn media_clip(id: &str, path: &Path, kind: &str) -> MediaClip {
    MediaClip {
        id: id.into(),
        path: path.to_string_lossy().into_owned(),
        kind: kind.into(),
        trim_start: 0.0,
        trim_end: 1.0,
        speed: 1.0,
        timeline_start: 0.0,
        position: "bottomRight".into(),
        shape: "round".into(),
        scale: 0.6,
        x: None,
        y: None,
        box_width: None,
        box_height: None,
        corner_radius: 0.14,
        margin: 0.04,
        frame_style: "standard".into(),
        shadow: 0.0,
        soft_blur: 0.5,
        mirror: false,
        follow_zoom: false,
        muted: false,
        volume: 0.8,
        visible: true,
    }
}

pub(super) fn test_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub(super) fn generate_lavfi(ffmpeg: &Path, path: &Path, source: &str, pixel_format: Option<&str>) {
    let mut command = Command::new(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
    ]);
    command.arg(source);
    if let Some(format) = pixel_format {
        command.args(["-pix_fmt", format]);
    }
    command
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut command);
    assert!(command.status().unwrap().success());
}

pub(super) fn decode_rgb_frame(ffmpeg: &Path, path: &Path, seek: &str) -> Vec<u8> {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-ss"])
        .arg(seek)
        .arg("-i")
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
    no_window(&mut command);
    let output = command.output().unwrap();
    assert!(output.status.success());
    output.stdout
}

pub(super) fn decode_audio(ffmpeg: &Path, path: &Path) -> Output {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    no_window(&mut command);
    command.output().unwrap()
}

pub(super) fn probe_audio_stream(ffmpeg: &Path, path: &Path) -> Output {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0:a")
        .arg("-f")
        .arg("null")
        .arg("-")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut command);
    command.output().expect("无法执行 ffmpeg")
}

pub(super) fn decode_video(ffmpeg: &Path, path: &Path) -> Output {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-hide_banner")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0:v")
        .arg("-f")
        .arg("null")
        .arg("-")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut command);
    command.output().expect("无法执行 ffmpeg")
}
