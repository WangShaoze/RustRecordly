use super::track::no_window;
use super::*;
use base64::Engine as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn pt(t: f64, x: f64, y: f64) -> CursorPoint {
    CursorPoint { t, x, y }
}

#[test]
fn zoom_never_exposes_out_of_bounds_edges() {
    for amount in [1.25, 1.8, 2.5, 4.0] {
        for fx in [-1.0, 0.0, 0.1, 0.5, 0.95, 1.0, 2.0] {
            let zooms = vec![ZoomItem {
                start: 1.0,
                end: 4.0,
                focus_x: fx,
                focus_y: fx,
                amount,
            }];
            for k in 0..=300 {
                let t = k as f64 * 0.02;
                let zs = zoom_state_at(&zooms, t, 30);
                // 可见源区域左边界 x_left = -tx/s 必须 >= -1e-6，右边界 <= 1+1e-6
                let x_left = -zs.tx / zs.s;
                let y_top = -zs.ty / zs.s;
                assert!(
                    x_left >= -1e-6 && y_top >= -1e-6,
                    "越界左上：t={t} fx={fx} amount={amount} x_left={x_left}"
                );
                assert!(
                    (x_left + 1.0 / zs.s) <= 1.0 + 1e-6,
                    "越界右下：t={t} fx={fx} amount={amount} x_right={}",
                    x_left + 1.0 / zs.s
                );
                assert!((y_top + 1.0 / zs.s) <= 1.0 + 1e-6);
            }
        }
    }
}

#[test]
fn smooth_trajectory_does_not_shift_click_time() {
    let pts: Vec<CursorPoint> = (0..100)
        .map(|i| {
            let t = i as f64 * 0.02;
            // 在 t=0.5 处突变
            let x = if t < 0.5 { 0.2 } else { 0.8 };
            pt(t, x, 0.5)
        })
        .collect();
    let clicks = vec![ClickEvent {
        t: 0.5,
        x: 0.8,
        y: 0.5,
        button: 0,
    }];
    let cfg = CursorMotionCfg {
        sway: 50.0,
        idle_hide: false,
        click_zoom: true,
        click_zoom_strength: 40.0,
        bounce_speed: 50.0,
    };
    // 点击时刻附近确实触发回弹（dt=0 时光标缩小），且点击时间本身不变
    let pose_at_click = cursor_pose_at(&pts, &clicks, clicks[0].t, &cfg).unwrap();
    assert!(clicks[0].t == 0.5);
    assert!(pose_at_click.scale < 1.0);
    let before = cursor_pose_at(&pts, &clicks, clicks[0].t - 0.3, &cfg).unwrap();
    assert!(
        (before.x - 0.2).abs() < 1e-4,
        "平滑不应让点击前位置提前漂移"
    );
}

#[test]
fn idle_hide_fades_cursor_after_still_period() {
    let pts: Vec<CursorPoint> = (0..300).map(|i| pt(i as f64 * 0.02, 0.5, 0.5)).collect();
    let cfg = CursorMotionCfg {
        sway: 10.0,
        idle_hide: true,
        click_zoom: false,
        click_zoom_strength: 0.0,
        bounce_speed: 35.0,
    };
    assert!(cursor_pose_at(&pts, &[], 1.0, &cfg).is_some());
    assert!(
        cursor_pose_at(&pts, &[], 5.0, &cfg).is_none(),
        "闲置 5 秒应已隐藏光标"
    );
}

#[test]
fn software_effect_and_sprite_draw_pixels() {
    let w = 200u32;
    let h = 200u32;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    draw_click_effect_progress(
        &mut buf,
        w,
        h,
        2,
        100.0,
        100.0,
        60.0,
        0.3,
        (255.0, 0.0, 0.0),
        1.0,
    );
    let non_zero = buf.chunks_exact(4).filter(|px| px[0] > 0).count();
    assert!(non_zero > 200, "圆环特效应产生非透明像素");

    // 8x8 实心白色方块精灵
    let sprite = vec![255u8; 8 * 8 * 4];
    blit_sprite(&mut buf, w, h, &sprite, 8, 8, 10.0, 10.0, 20.0, 20.0, 1.0);
    let idx = ((20 * w + 20) * 4) as usize;
    assert_eq!(buf[idx], 255, "精灵图 alpha 应为 255");
    assert_eq!(buf[idx + 1], 255, "精灵图 R 应为 255");
}

/// 端到端验证：鼠标遥测 sidecar → 透明光标轨道 qtrle(.mov) → ffmpeg 解码 alpha 非空
#[test]
fn cursor_track_renders_transparent_mov_from_sidecar() {
    let ff = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/ffmpeg.exe");
    if !ff.is_file() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("rl-cur-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let fake_video = dir.join("clip.mp4");
    let meta = CursorMeta {
        version: 1,
        width: 320,
        height: 180,
        points: (0..50)
            .map(|i| pt(i as f64 * 0.02, 0.2 + i as f64 * 0.01, 0.5))
            .collect(),
        clicks: vec![ClickEvent {
            t: 0.3,
            x: 0.25,
            y: 0.5,
            button: 0,
        }],
    };
    save_meta(&fake_video, &meta).unwrap();
    assert!(load_meta(&fake_video).is_some());

    // 16x16 红色实心精灵
    let mut rgba = Vec::new();
    for _ in 0..256 {
        rgba.extend_from_slice(&[255, 0, 0, 255]);
    }
    let mut cfg = CursorRenderConfig {
        enabled: true,
        show_cursor: true,
        click_play: true,
        click_effect: 3,
        idle_hide: false,
        click_zoom: true,
        sprite_w: 16,
        sprite_h: 16,
        hotspot_x: 0.125,
        hotspot_y: 0.08,
        ..Default::default()
    };
    cfg.sprite_b64 = base64::engine::general_purpose::STANDARD.encode(&rgba);
    let out_mov = dir.join("track.mov");
    let spans = vec![ExportClipSpan {
        path: fake_video.clone(),
        trim_start: 0.0,
        trim_end: 1.0,
        speed: 1.0,
        timeline_offset: 0.0,
    }];
    let res = render_cursor_track(
        &ff,
        &out_mov,
        &spans,
        &[],
        &cfg,
        320,
        180,
        0,
        0,
        320,
        180,
        30,
        1.0,
        &dir,
        &|_| {},
    )
    .expect("渲染光标轨道失败")
    .expect("应生成轨道文件");
    assert!(res.exists() && res.metadata().unwrap().len() > 0);

    // 用 ffmpeg 解码第 0.35s 帧为 rgba 原始字节，检查存在 alpha>200 的光标像素
    let mut cmd = Command::new(&ff);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-ss")
        .arg("0.35")
        .arg("-i")
        .arg(&res)
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("pipe:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    no_window(&mut cmd);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "解码 qtrle 失败");
    let opaque = out.stdout.chunks_exact(4).filter(|px| px[3] > 200).count();
    assert!(opaque > 20, "透明轨道里应包含光标/点击像素，实际 {opaque}");
    let _ = std::fs::remove_dir_all(&dir);
}
