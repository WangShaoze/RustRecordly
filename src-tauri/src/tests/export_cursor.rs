use super::support::{decode_rgb_frame, export_settings, generate_lavfi, screen_clip, test_dir};
use crate::cursor::{self, CursorRenderConfig, ZoomItem};
use crate::exporter::{run_export_inner, ExportControl};
use crate::find_ffmpeg;
use std::path::{Path, PathBuf};

struct CursorFixture {
    dir: PathBuf,
    source: PathBuf,
    output: PathBuf,
}

/// 端到端导出集成：测试画面 + 鼠标轨迹 sidecar → 自动缩放 zoompan + 光标/点击透明轨道 → MP4，
/// 验证完整 filter_complex 真实可跑且成片里确实烧录了红色光标像素。
#[test]
fn export_burns_zoom_and_cursor_into_mp4() {
    let ffmpeg = find_ffmpeg();
    if !ffmpeg.is_file() {
        return;
    }
    let fixture = create_fixture(&ffmpeg);
    let result = export_cursor_case(&ffmpeg, &fixture);
    assert!(result.is_ok(), "导出失败：{:?}", result.err());

    // 抽 t=1.2s 帧验证红色光标像素存在（且随缩放移动）
    let frame = decode_rgb_frame(&ffmpeg, &fixture.output, "1.2");
    let red_pixels = count_red_pixels(&frame);
    assert!(
        red_pixels > 100,
        "成片里应烧录了红色光标（红色像素数={red_pixels}）"
    );
    let _ = std::fs::remove_dir_all(&fixture.dir);
}

fn create_fixture(ffmpeg: &Path) -> CursorFixture {
    let dir = test_dir("rl-exp-test");
    let source = dir.join("src.mp4");
    // 生成 2.5s 640x360 纯蓝背景测试视频（无光标）
    generate_lavfi(
        ffmpeg,
        &source,
        "color=c=blue:s=640x360:d=2.5:r=30",
        Some("yuv420p"),
    );
    write_cursor_meta(&source);
    let output = dir.join("out.mp4");
    CursorFixture {
        dir,
        source,
        output,
    }
}

fn write_cursor_meta(source: &Path) {
    let meta = cursor::CursorMeta {
        version: 1,
        width: 640,
        height: 360,
        points: (0..100)
            .map(|index| {
                let t = index as f64 * 0.025;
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
    cursor::save_meta(source, &meta).unwrap();
}

fn cursor_config() -> CursorRenderConfig {
    use base64::Engine as _;
    // 12x12 纯红实心光标精灵
    let mut rgba = Vec::new();
    for _ in 0..144 {
        rgba.extend_from_slice(&[255, 0, 0, 255]);
    }
    CursorRenderConfig {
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
    }
}

fn export_cursor_case(ffmpeg: &Path, fixture: &CursorFixture) -> Result<String, String> {
    let mut settings = export_settings(&fixture.output, 30);
    settings.zooms = vec![ZoomItem {
        start: 0.0,
        end: 2.4,
        focus_x: 0.25,
        focus_y: 0.5,
        amount: 2.0,
    }];
    settings.cursor = Some(cursor_config());
    let clips = vec![screen_clip("c1", "src", &fixture.source, 2.5)];
    run_export_inner(
        ffmpeg,
        &clips,
        &settings,
        &|_| {},
        &ExportControl::default(),
    )
}

fn count_red_pixels(frame: &[u8]) -> usize {
    frame
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 60)
        .count()
}
