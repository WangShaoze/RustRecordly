use super::support::{
    decode_rgb_frame, export_settings, generate_lavfi, media_clip, screen_clip, test_dir,
};
use crate::exporter::{run_export_inner, ExportControl};
use crate::find_ffmpeg;
use std::path::PathBuf;

struct CameraModeFixture {
    dir: PathBuf,
    screen: PathBuf,
    camera: PathBuf,
}

/// 隐藏模式不参与合成：成片里不应出现任何摄像头像素
#[test]
fn export_hidden_camera_is_not_composited() {
    let Some(fixture) = create_fixture("hidden") else {
        return;
    };
    let output = export_camera(&fixture, "hidden.mp4", "hidden", 0.0);
    let frame = decode_rgb_frame(&find_ffmpeg(), &output, "1.0");
    assert!(
        !frame
            .as_chunks::<3>()
            .0
            .iter()
            .any(|pixel| pixel[0] > 160 && pixel[1] < 90 && pixel[2] < 90),
        "隐藏模式下画面里不应出现摄像头"
    );
    let center = (180 * 640 + 320) * 3;
    assert!(frame[center + 2] > 150, "录屏内容应保持显示");
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

/// 柔和模糊只虚化画框四周，中心人像区域必须保持清晰
#[test]
fn export_soft_camera_blurs_edge_and_keeps_center_sharp() {
    let Some(fixture) = create_fixture("soft") else {
        return;
    };
    let standard = export_camera(&fixture, "standard.mp4", "standard", 0.0);
    let soft = export_camera(&fixture, "soft.mp4", "soft", 0.0);
    let ffmpeg = find_ffmpeg();
    let standard_frame = decode_rgb_frame(&ffmpeg, &standard, "1.0");
    let soft_frame = decode_rgb_frame(&ffmpeg, &soft, "1.0");
    // 摄像头画框：0.3×0.5 居中 → 192×180，左上角 (224, 90)
    let edge_standard = band_contrast(&standard_frame, 92, 98, 260, 420);
    let edge_soft = band_contrast(&soft_frame, 92, 98, 260, 420);
    assert!(
        edge_soft * 10 < edge_standard * 6,
        "柔和模糊没有虚化画框边缘：standard={edge_standard}, soft={edge_soft}"
    );
    let center_standard = band_contrast(&standard_frame, 170, 190, 300, 340);
    let center_soft = band_contrast(&soft_frame, 170, 190, 300, 340);
    assert!(
        center_soft * 10 > center_standard * 7,
        "柔和模糊把中心画面也糊掉了：standard={center_standard}, soft={center_soft}"
    );
    // 原版柔和模糊会让整层向内渐隐：最外几像素应接近背景，内侧画面亮度不受影响
    let outer_soft = mean_luma(&soft_frame, 90, 93, 280, 360);
    let outer_standard = mean_luma(&standard_frame, 90, 93, 280, 360);
    assert!(
        outer_soft < 40 && outer_standard > 120,
        "柔和模糊外缘没有渐隐到背景：soft={outer_soft}, standard={outer_standard}"
    );
    // 柔和模糊的模糊带本身就较宽，中心清晰区（画框正中间）亮度必须与标准模式一致
    let inner_soft = mean_luma(&soft_frame, 160, 180, 280, 360);
    let inner_standard = mean_luma(&standard_frame, 160, 180, 280, 360);
    assert!(
        (inner_soft as i64 - inner_standard as i64).abs() < 25,
        "画框中心也被羽化波及：soft={inner_soft}, standard={inner_standard}"
    );
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

/// 阴影是 0–1 强度而不是开关：强度 0 不画，强度 1 在画框下方压出可见暗部
#[test]
fn export_camera_shadow_follows_strength() {
    let Some(fixture) = create_fixture("shadow") else {
        return;
    };
    let ffmpeg = find_ffmpeg();
    let off = export_camera(&fixture, "shadow-off.mp4", "standard", 0.0);
    let on = export_camera(&fixture, "shadow-on.mp4", "standard", 1.0);
    let off_frame = decode_rgb_frame(&ffmpeg, &off, "1.0");
    let on_frame = decode_rgb_frame(&ffmpeg, &on, "1.0");
    // 摄像头画框（192×180 居中）下沿紧贴处：只有阴影会压暗这里的蓝色录屏
    let off_blue = mean_channel(&off_frame, 272, 288, 290, 350, 2);
    let on_blue = mean_channel(&on_frame, 272, 288, 290, 350, 2);
    assert!(
        on_blue + 20 < off_blue,
        "阴影强度 1 没有压暗画框下方：off={off_blue}, on={on_blue}"
    );
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

fn create_fixture(prefix: &str) -> Option<CameraModeFixture> {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return None;
    }
    let dir = test_dir(&format!("rl-camera-mode-{prefix}"));
    let screen = dir.join("screen.mp4");
    let camera = dir.join("camera.mp4");
    generate_lavfi(
        &ffmpeg,
        &screen,
        "color=c=blue:s=640x360:d=2:r=15",
        Some("yuv420p"),
    );
    generate_lavfi(
        &ffmpeg,
        &camera,
        "color=c=white:s=160x160:d=2:r=15,drawgrid=w=8:h=8:t=3:c=black",
        Some("yuv420p"),
    );
    Some(CameraModeFixture {
        dir,
        screen,
        camera,
    })
}

fn export_camera(fixture: &CameraModeFixture, name: &str, style: &str, shadow: f64) -> PathBuf {
    let ffmpeg = find_ffmpeg();
    let output = fixture.dir.join(name);
    let mut camera = media_clip("camera", &fixture.camera, "camera");
    camera.trim_end = 2.0;
    camera.shape = "rect".into();
    camera.x = Some(0.5);
    camera.y = Some(0.5);
    camera.box_width = Some(0.3);
    camera.box_height = Some(0.5);
    camera.frame_style = style.into();
    camera.shadow = shadow;
    camera.muted = true;
    let mut settings = export_settings(&output, 15);
    // 深色背景才能看出柔和模糊外缘是否真的渐隐
    settings.background = "#000000".into();
    settings.padding = 0;
    settings.media_clips = Some(vec![camera]);
    let clips = vec![screen_clip("screen", "screen", &fixture.screen, 2.0)];
    run_export_inner(
        &ffmpeg,
        &clips,
        &settings,
        &|_| {},
        &ExportControl::default(),
    )
    .expect("摄像头模式导出失败");
    output
}

/// 横向相邻像素差之和：模糊会显著降低这个值
fn band_contrast(frame: &[u8], y0: usize, y1: usize, x0: usize, x1: usize) -> u64 {
    let mut total = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let left = (y * 640 + x) * 3;
            let right = left + 3;
            total += (frame[left] as i64 - frame[right] as i64).unsigned_abs();
        }
    }
    total
}

/// 区域平均亮度：用来确认羽化外缘确实过渡到背景
fn mean_luma(frame: &[u8], y0: usize, y1: usize, x0: usize, x1: usize) -> u64 {
    mean_channel(frame, y0, y1, x0, x1, 0)
}

/// 区域单通道均值：蓝色录屏上量阴影要用蓝色通道
fn mean_channel(frame: &[u8], y0: usize, y1: usize, x0: usize, x1: usize, channel: usize) -> u64 {
    let mut total = 0u64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let index = (y * 640 + x) * 3 + channel;
            total += frame[index] as u64;
            count += 1;
        }
    }
    total / count.max(1)
}
