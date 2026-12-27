use super::support::{decode_video, probe_audio_stream, test_cfg};
use crate::diagnostics::{find_loopback_device, probe_dshow_devices};
use crate::find_ffmpeg;
use crate::media::probe_video_meta;
use crate::recording::{CameraOverlay, RecordConfig, RecordMode, RecordingSession};
use std::path::Path;
use std::time::Duration;

// 这些用例不依赖 Tauri 运行时，直接验证「启动 → 暂停 → 恢复 → 停止 → 拼接」。
/// 无麦克风的最小录制：必须产出可被 ffprobe 读出时长的文件
#[test]
fn records_and_produces_playable_file() {
    let ffmpeg = find_ffmpeg();
    let output = std::env::temp_dir().join("recordly-test-basic.mp4");
    let _ = std::fs::remove_file(&output);
    let session = RecordingSession::start(&ffmpeg, test_cfg(false), output.clone())
        .expect("录制会话启动失败");
    std::thread::sleep(Duration::from_millis(2500));
    let path = session.finish(&ffmpeg).expect("封装失败");
    assert!(path.exists(), "没有产出文件：{}", path.display());

    let meta = probe_video_meta(&ffmpeg, &path);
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
    let ffmpeg = find_ffmpeg();
    let output = std::env::temp_dir().join("recordly-test-pause.mp4");
    let _ = std::fs::remove_file(&output);
    let mut session = RecordingSession::start(&ffmpeg, test_cfg(false), output.clone())
        .expect("录制会话启动失败");
    std::thread::sleep(Duration::from_millis(2000));
    session.pause().expect("暂停失败");
    std::thread::sleep(Duration::from_millis(800));
    session.resume(&ffmpeg).expect("恢复失败");
    std::thread::sleep(Duration::from_millis(2000));
    let path = session.finish(&ffmpeg).expect("封装失败");

    let meta = probe_video_meta(&ffmpeg, &path).expect("ffprobe 无法读取拼接结果");
    // 两段各约 2s，拼接后应 ≥ 3s
    assert!(
        meta.duration > 3.0,
        "拼接后时长偏短（暂停时间不应计入）：{}",
        meta.duration
    );
    println!("拼接 OK: 时长 {}s", meta.duration);
    let _ = std::fs::remove_file(&path);
}

/// 系统声音 + 摄像头：走「旁路音频进程 + 摄像头叠加」，收尾应得到独立素材。
/// 本机没有回环设备 / 摄像头时自动跳过。
#[test]
fn records_with_camera_and_system_audio() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let devices = probe_dshow_devices(&ffmpeg);
    let loopback = find_loopback_device(&devices.microphones);
    let camera = devices.cameras.first().cloned();
    let (Some(loopback), Some(camera)) = (loopback, camera) else {
        println!("跳过：本机没有系统声音回环设备或摄像头");
        return;
    };
    let dir = std::env::temp_dir().join("recordly-test-cam-audio");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("screen.mp4");
    let cfg = camera_audio_config(loopback, camera);
    let session = RecordingSession::start(&ffmpeg, cfg, output.clone()).expect("启动录制失败");
    std::thread::sleep(Duration::from_secs(3));
    let path = session.finish(&ffmpeg).expect("封装失败");
    assert!(path.exists());
    assert_eq!(path.file_name().unwrap(), "screen.mp4");

    assert_screen_has_no_audio(&ffmpeg, &path);
    assert_system_audio(&ffmpeg, &path);
    assert_project_files(&path);
    assert_decoded_frame_count(&ffmpeg, &path);
    assert_no_leftovers(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

fn camera_audio_config(loopback: String, camera: String) -> RecordConfig {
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
        system_audio_device: Some(loopback),
        camera: Some(CameraOverlay {
            device: camera,
            position: "bottomRight".to_owned(),
            shape: "round".to_owned(),
            scale: 1.0,
        }),
        crf: 30,
    }
}

fn assert_screen_has_no_audio(ffmpeg: &Path, path: &Path) {
    // 屏幕轨只保留画面：音频必须独立成轨，而不是混进 MP4
    let probe = probe_audio_stream(ffmpeg, path);
    assert!(
        !probe.status.success(),
        "屏幕轨不应再混入音频：{}",
        String::from_utf8_lossy(&probe.stderr)
    );
}

fn assert_system_audio(ffmpeg: &Path, path: &Path) {
    // 系统声音独立成 system.m4a，并且确实有音轨
    let system_track = crate::recording::audio_output_path(path, "system");
    assert!(system_track.is_file(), "缺少独立系统音频轨");
    let probe = probe_audio_stream(ffmpeg, &system_track);
    assert!(
        probe.status.success(),
        "系统音频轨没有声音：{}",
        String::from_utf8_lossy(&probe.stderr)
    );
}

fn assert_project_files(path: &Path) {
    assert!(
        crate::recording::camera_output_path(path).is_file(),
        "缺少独立摄像头轨"
    );
    let project_file = crate::recording::project_file_path(path);
    assert!(project_file.is_file(), "缺少 project.recordly");
    let project = std::fs::read_to_string(&project_file).unwrap();
    assert!(project.contains("recordly-project"));
    assert!(project.contains("system.m4a"));
    assert!(project.contains("camera.mp4"));
}

fn assert_decoded_frame_count(ffmpeg: &Path, path: &Path) {
    // 帧数必须接近 30fps×3s：防止多路采集把画面拖到 1~4fps 的回归
    let decoded = decode_video(ffmpeg, path);
    let text = String::from_utf8_lossy(&decoded.stderr);
    let frames = text
        .rsplit("frame=")
        .next()
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    assert!(frames >= 60, "3 秒录制只产出了 {frames} 帧，采集被严重拖慢");
}

fn assert_no_leftovers(dir: &Path) {
    // 分段等中间文件都应清理干净，只保留工程素材
    let leftovers: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !is_project_file(name))
        .collect();
    assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
}

fn is_project_file(name: &str) -> bool {
    matches!(
        name,
        "screen.mp4"
            | "camera.mp4"
            | "mic.m4a"
            | "system.m4a"
            | "project.recordly"
            | "recording.json"
            | "screen.mp4.camera.json"
    ) || name.ends_with(".cursor.json")
}
