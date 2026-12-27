use super::support::{
    decode_audio, decode_rgb_frame, export_settings, generate_lavfi, media_clip, screen_clip,
    test_dir,
};
use crate::cursor::ZoomItem;
use crate::exporter::{run_export_inner, BlurRegion, ExportControl, ExportSettings, MediaClip};
use crate::find_ffmpeg;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 隐私遮挡必须真正破坏区域像素，而不是叠加半透明色块
#[test]
fn export_blur_region_darkens_pixels() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let dir = test_dir("rl-blur-region");
    let screen = dir.join("screen.mp4");
    generate_lavfi(
        &ffmpeg,
        &screen,
        "color=c=blue:s=640x360:d=2:r=15",
        Some("yuv420p"),
    );
    let output = dir.join("blurred.mp4");
    let mut settings = export_settings(&output, 15);
    settings.blur_regions = vec![BlurRegion {
        x: 0.25,
        y: 0.25,
        w: 0.5,
        h: 0.5,
        start: 0.0,
        end: 2.0,
        style: "solid".into(),
        strength: 12.0,
    }];
    let clips = vec![screen_clip("screen", "screen", &screen, 2.0)];
    run_export_inner(
        &ffmpeg,
        &clips,
        &settings,
        &|_| {},
        &ExportControl::default(),
    )
    .expect("遮挡区域导出失败");

    let frame = decode_rgb_frame(&ffmpeg, &output, "1.0");
    let (width, height) = (640usize, 360usize);
    let center = ((height / 2) * width + width / 2) * 3;
    let outside = ((height / 4) * width + width / 8) * 3;
    assert!(
        frame[center..center + 3]
            .iter()
            .map(|v| *v as u32)
            .sum::<u32>()
            < 120,
        "遮挡区域没有被真正变暗：{:?}",
        &frame[center..center + 3]
    );
    assert!(
        frame[outside + 2] > 120,
        "遮挡区域以外不应被影响：{:?}",
        &frame[outside..outside + 3]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 取消导出：FFmpeg 被终止并删除半成品，前端能区分“取消”与“失败”
#[test]
fn cancel_export_stops_process_and_removes_output() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let dir = test_dir("rl-export-cancel");
    let screen = dir.join("screen.mp4");
    generate_lavfi(
        &ffmpeg,
        &screen,
        "color=c=blue:s=1280x720:d=20:r=30",
        Some("yuv420p"),
    );
    let output = dir.join("cancelled.mp4");
    let mut settings = export_settings(&output, 30);
    settings.width = 1280;
    settings.height = 720;
    settings.encoder = "quality".into();
    let clips = vec![screen_clip("screen", "screen", &screen, 20.0)];
    let control = ExportControl::default();
    let worker_control = control.clone();
    let worker_ffmpeg = ffmpeg.clone();
    let worker = std::thread::spawn(move || {
        run_export_inner(&worker_ffmpeg, &clips, &settings, &|_| {}, &worker_control)
    });
    std::thread::sleep(Duration::from_millis(700));
    control.request_cancel();
    let result = worker.join().expect("导出线程异常退出");
    assert!(
        result
            .as_ref()
            .is_err_and(|error| error.contains("导出已取消")),
        "取消导出应返回可识别错误：{result:?}"
    );
    assert!(!output.exists(), "取消后不应留下半成品文件");
    assert!(
        !output.with_file_name("cancelled.exporting.mp4").exists(),
        "取消后不应留下临时编码文件"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

struct CameraFixture {
    dir: PathBuf,
    screen: PathBuf,
    camera: PathBuf,
}

/// 摄像头轨在 zoom 之后叠加：开启录屏缩放前后，红色摄像头的像素边界必须保持一致。
#[test]
fn export_camera_size_is_not_changed_by_zoom() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let fixture = create_camera_fixture(&ffmpeg);
    let plain_output = export_camera_case(
        &ffmpeg,
        &fixture,
        &fixture.dir.join("plain.mp4"),
        Vec::new(),
    );
    let plain = red_bounds(&plain_output);
    let zoom_output = export_camera_case(
        &ffmpeg,
        &fixture,
        &fixture.dir.join("zoomed.mp4"),
        vec![ZoomItem {
            start: 0.0,
            end: 2.0,
            focus_x: 0.5,
            focus_y: 0.5,
            amount: 2.0,
        }],
    );
    let zoomed = red_bounds(&zoom_output);
    for (a, b) in [plain.0, plain.1, plain.2, plain.3]
        .into_iter()
        .zip([zoomed.0, zoomed.1, zoomed.2, zoomed.3])
    {
        assert!(
            (a - b).abs() <= 2,
            "zoom 改变了摄像头位置或尺寸：{plain:?} vs {zoomed:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

fn create_camera_fixture(ffmpeg: &Path) -> CameraFixture {
    let dir = test_dir("rl-camera-zoom");
    let screen = dir.join("screen.mp4");
    let camera = dir.join("camera.mp4");
    for (path, source) in [
        (&screen, "color=c=blue:s=640x360:d=2:r=15"),
        (&camera, "color=c=red:s=160x160:d=2:r=15"),
    ] {
        generate_lavfi(ffmpeg, path, source, Some("yuv420p"));
    }
    CameraFixture {
        dir,
        screen,
        camera,
    }
}

fn export_camera_case(
    ffmpeg: &Path,
    fixture: &CameraFixture,
    output: &Path,
    zooms: Vec<ZoomItem>,
) -> PathBuf {
    let mut camera = media_clip("camera-1", &fixture.camera, "camera");
    camera.trim_end = 2.0;
    camera.shape = "rect".into();
    camera.scale = 1.0;
    camera.muted = true;
    camera.volume = 1.0;
    let mut settings = export_settings(output, 15);
    settings.zooms = zooms;
    settings.media_clips = Some(vec![camera]);
    let clips = vec![screen_clip("screen", "screen", &fixture.screen, 2.0)];
    run_export_inner(
        ffmpeg,
        &clips,
        &settings,
        &|_| {},
        &ExportControl::default(),
    )
    .expect("摄像头导出失败");
    output.to_path_buf()
}

fn red_bounds(path: &Path) -> (i32, i32, i32, i32) {
    let ffmpeg = find_ffmpeg();
    let frame = decode_rgb_frame(&ffmpeg, path, "1.0");
    let mut bounds = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (index, pixel) in frame.as_chunks::<3>().0.iter().enumerate() {
        if pixel[0] < 180 || pixel[1] >= 80 || pixel[2] >= 80 {
            continue;
        }
        let x = (index % 640) as i32;
        let y = (index / 640) as i32;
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

struct MultiTrackFixture {
    dir: PathBuf,
    screen: PathBuf,
    red: PathBuf,
    green: PathBuf,
    audio1: PathBuf,
    audio2: PathBuf,
}

/// 两条摄像头轨和两条音频轨必须同时进入成片，并覆盖圆角/圆形蒙版。
#[test]
fn export_supports_multiple_camera_and_audio_tracks() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let fixture = create_multitrack_fixture(&ffmpeg);
    let output = export_multitrack(&ffmpeg, &fixture);
    let frame = decode_rgb_frame(&ffmpeg, &output, "0.5");
    assert_camera_pixels(&frame);
    assert_audio_samples(&ffmpeg, &output);
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

fn create_multitrack_fixture(ffmpeg: &Path) -> MultiTrackFixture {
    let dir = test_dir("rl-multitrack");
    let fixture = MultiTrackFixture {
        screen: dir.join("screen.mp4"),
        red: dir.join("red.mp4"),
        green: dir.join("green.mp4"),
        audio1: dir.join("a1.wav"),
        audio2: dir.join("a2.wav"),
        dir,
    };
    for (path, source) in [
        (&fixture.screen, "color=c=blue:s=640x360:d=1:r=15"),
        (&fixture.red, "color=c=red:s=128x128:d=1:r=15"),
        (&fixture.green, "color=c=green:s=128x128:d=1:r=15"),
        (&fixture.audio1, "sine=frequency=440:duration=1"),
        (&fixture.audio2, "sine=frequency=880:duration=1"),
    ] {
        generate_lavfi(ffmpeg, path, source, None);
    }
    fixture
}

fn export_multitrack(ffmpeg: &Path, fixture: &MultiTrackFixture) -> PathBuf {
    let output = fixture.dir.join("out.mp4");
    let settings = multitrack_settings(fixture, &output);
    let clips = vec![screen_clip("screen", "screen", &fixture.screen, 1.0)];
    run_export_inner(
        ffmpeg,
        &clips,
        &settings,
        &|_| {},
        &ExportControl::default(),
    )
    .expect("多轨导出失败");
    output
}

fn multitrack_settings(fixture: &MultiTrackFixture, output: &Path) -> ExportSettings {
    let mut settings = export_settings(output, 15);
    settings.media_clips = Some(vec![
        camera_media("c1", &fixture.red),
        second_camera_media(&fixture.green),
        media_clip("a1", &fixture.audio1, "audio"),
        media_clip("a2", &fixture.audio2, "audio"),
    ]);
    settings
}

fn camera_media(id: &str, path: &Path) -> MediaClip {
    media_clip(id, path, "camera")
}

fn second_camera_media(path: &Path) -> MediaClip {
    let mut media = camera_media("c2", path);
    media.position = "topLeft".into();
    media.shape = "circle".into();
    media
}

fn assert_camera_pixels(frame: &[u8]) {
    let red_pixels = frame
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 160 && pixel[1] < 100 && pixel[2] < 100)
        .count();
    let green_pixels = frame
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|pixel| pixel[1] > 100 && pixel[0] < 100 && pixel[2] < 100)
        .count();
    assert!(
        red_pixels > 100 && green_pixels > 100,
        "多摄像头画面缺失：red={red_pixels}, green={green_pixels}"
    );
}

fn assert_audio_samples(ffmpeg: &Path, output: &Path) {
    let audio = decode_audio(ffmpeg, output);
    assert!(audio.status.success(), "多轨成片缺少音频");
    assert!(audio
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .any(|sample| i16::from_le_bytes([sample[0], sample[1]]).abs() > 100));
}
