// ---------------- 透明光标轨道合成 ----------------

use super::effects::draw_click_effect_progress;
use super::meta::{load_meta, CursorMeta};
use super::motion::{cursor_pose_at, CursorMotionCfg};
use super::pixels::blit_sprite;
use super::render::{parse_hex_rgb, CursorRenderConfig};
use super::zoom::{zoom_state_at, ZoomItem};
use base64::Engine as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

pub struct ExportClipSpan {
    pub path: PathBuf,
    pub trim_start: f64,
    pub trim_end: f64,
    pub speed: f64,
    pub timeline_offset: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn render_cursor_track(
    ffmpeg: &Path,
    output_mov: &Path,
    clips: &[ExportClipSpan],
    zooms: &[ZoomItem],
    cfg: &CursorRenderConfig,
    w: u32,
    h: u32,
    pad_x: i64,
    pad_y: i64,
    iw: i64,
    ih: i64,
    fps: u32,
    total: f64,
    cache_dir: &Path,
    progress_cb: &dyn Fn(f32),
) -> Result<Option<PathBuf>, String> {
    if !cfg.enabled {
        return Ok(None);
    }
    if !cfg.show_cursor && (!cfg.click_play || cfg.click_effect == 0) {
        return Ok(None);
    }
    let fps = fps.clamp(1, 120);
    // 载入每段素材的鼠标遥测，预计算片段源时间区间与点击的输出时间
    let metas: Vec<Option<CursorMeta>> = clips.iter().map(|c| load_meta(&c.path)).collect();
    let has_points = metas
        .iter()
        .any(|m| m.as_ref().map(|m| !m.points.is_empty()).unwrap_or(false));
    let mut out_clicks: Vec<(f64, f64, f64)> = Vec::new(); // (t_out, x, y)
    if cfg.click_play && cfg.click_effect != 0 {
        for (i, c) in clips.iter().enumerate() {
            if let Some(Some(m)) = metas.get(i) {
                for cl in &m.clicks {
                    if cl.t < c.trim_start || cl.t > c.trim_end {
                        continue;
                    }
                    let speed = c.speed.max(0.05);
                    let t_out = c.timeline_offset + (cl.t - c.trim_start) / speed;
                    if t_out >= -0.01 && t_out <= total + 0.01 {
                        out_clicks.push((t_out.max(0.0), cl.x, cl.y));
                    }
                }
            }
        }
        out_clicks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    if !cfg.show_cursor && out_clicks.is_empty() {
        return Ok(None);
    }
    if !has_points && out_clicks.is_empty() {
        return Ok(None);
    }

    let sprite: Vec<u8> = if cfg.sprite_b64.is_empty() {
        Vec::new()
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(&cfg.sprite_b64)
            .map_err(|e| format!("解码光标精灵图失败：{e}"))?
    };
    let sprite_ok = cfg.sprite_w > 0
        && cfg.sprite_h > 0
        && sprite.len() == (cfg.sprite_w as usize) * (cfg.sprite_h as usize) * 4;

    if let Some(parent) = output_mov.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::create_dir_all(cache_dir);
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("argb")
        .arg("-s")
        .arg(format!("{w}x{h}"))
        .arg("-r")
        .arg(fps.to_string())
        .arg("-i")
        .arg("pipe:0")
        .arg("-c:v")
        .arg("qtrle")
        .arg("-pix_fmt")
        .arg("argb")
        .arg(output_mov)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动光标合成进程失败：{e}"))?;
    let mut stdin = child.stdin.take().ok_or("无法写入光标帧数据")?;
    let stderr = child.stderr.take();

    // 分段进度映射到 0..0.10（后续 ffmpeg 合成占主要进度）
    let motion_cfg = CursorMotionCfg {
        sway: cfg.sway,
        idle_hide: cfg.idle_hide,
        click_zoom: cfg.click_zoom,
        click_zoom_strength: cfg.click_zoom_strength,
        bounce_speed: cfg.bounce_speed,
    };
    let k = ih as f64 / 1080.0;
    let cursor_px = (8.0 + cfg.size.clamp(0.0, 100.0) * 0.7) * k;
    let base_r = (8.0 + cfg.effect_size.clamp(0.0, 100.0) * 0.9) * k;
    let fx_alpha = (cfg.effect_opacity.clamp(0.0, 100.0) / 100.0) as f32 * 0.85;
    let fx_rgb = parse_hex_rgb(&cfg.effect_color);
    let fx_dur = 0.15 + (cfg.effect_duration.clamp(0.0, 100.0) / 100.0) * 1.85;
    let total_frames = (total * fps as f64).round().max(1.0) as u64;
    let iw_f = iw as f64;
    let ih_f = ih as f64;
    let pad_x_f = pad_x as f64;
    let pad_y_f = pad_y as f64;

    let mut frame = vec![0u8; (w as usize) * (h as usize) * 4];
    let write_result: Result<(), String> = (|| {
        for f_idx in 0..total_frames {
            frame.fill(0);
            let t_out = f_idx as f64 / fps as f64;
            let zs = zoom_state_at(zooms, t_out, fps);
            // 1. 点击特效（位置固定在点击处，仅随缩放平移变换映射到屏幕）
            if !out_clicks.is_empty() {
                let start_idx = out_clicks.partition_point(|c| c.0 < t_out - fx_dur);
                for &(ct, cx, cy) in &out_clicks[start_idx..] {
                    let dt = t_out - ct;
                    if dt < 0.0 {
                        continue;
                    }
                    if dt >= fx_dur {
                        break;
                    }
                    let p = dt / fx_dur;
                    let sx = zs.s * cx + zs.tx;
                    let sy = zs.s * cy + zs.ty;
                    let px = pad_x_f + sx * iw_f;
                    let py = pad_y_f + sy * ih_f;
                    draw_click_effect_progress(
                        &mut frame,
                        w,
                        h,
                        cfg.click_effect,
                        px,
                        py,
                        base_r,
                        p,
                        fx_rgb,
                        fx_alpha,
                    );
                }
            }
            // 2. 光标本体（轨迹平滑，点击时刻不变）
            if cfg.show_cursor && sprite_ok {
                // 找到 t_out 对应的时间轴片段与源时间
                let mut found: Option<(usize, f64)> = None;
                for (i, c) in clips.iter().enumerate() {
                    let dur_out = (c.trim_end - c.trim_start).max(0.0) / c.speed.max(0.05);
                    let end_t = c.timeline_offset + dur_out;
                    if (t_out >= c.timeline_offset && t_out < end_t)
                        || (i + 1 == clips.len() && t_out <= end_t + 0.001)
                    {
                        let local = (t_out - c.timeline_offset).max(0.0);
                        let ts = c.trim_start + local * c.speed.max(0.05);
                        if ts >= c.trim_start - 0.05 && ts <= c.trim_end + 0.05 {
                            found = Some((i, ts));
                        }
                        break;
                    }
                }
                if let Some((ci, ts)) = found {
                    if let Some(Some(meta)) = metas.get(ci) {
                        if let Some(pose) =
                            cursor_pose_at(&meta.points, &meta.clicks, ts, &motion_cfg)
                        {
                            let sx = zs.s * pose.x + zs.tx;
                            let sy = zs.s * pose.y + zs.ty;
                            let px = pad_x_f + sx * iw_f;
                            let py = pad_y_f + sy * ih_f;
                            let side = cursor_px * pose.scale;
                            let dx0 = px - cfg.hotspot_x * side;
                            let dy0 = py - cfg.hotspot_y * side;
                            blit_sprite(
                                &mut frame,
                                w,
                                h,
                                &sprite,
                                cfg.sprite_w,
                                cfg.sprite_h,
                                dx0,
                                dy0,
                                side,
                                side,
                                pose.alpha as f32,
                            );
                        }
                    }
                }
            }
            stdin
                .write_all(&frame)
                .map_err(|e| format!("写入光标帧失败：{e}"))?;
            if f_idx % (fps as u64 * 5).max(1) == 0 {
                let frac = f_idx as f32 / total_frames as f32;
                progress_cb(frac * 0.08);
            }
        }
        stdin.flush().map_err(|e| format!("刷新光标流失败：{e}"))?;
        drop(stdin);
        Ok(())
    })();

    if let Some(se) = stderr {
        let mut err_s = String::new();
        let mut r = se;
        let _ = std::io::Read::read_to_string(&mut r, &mut err_s);
        let st = child.wait().map_err(|e| format!("等待光标合成失败：{e}"))?;
        write_result?;
        if !st.success() {
            return Err(format!("光标透明轨道编码失败：{err_s}"));
        }
    } else {
        let st = child.wait().map_err(|e| format!("等待光标合成失败：{e}"))?;
        write_result?;
        if !st.success() {
            return Err("光标透明轨道编码失败".to_owned());
        }
    }
    if !output_mov.exists() {
        return Err("光标透明轨道未生成".to_owned());
    }
    let _ = cache_dir;
    Ok(Some(output_mov.to_path_buf()))
}

pub fn temp_cursor_track_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "recordly-cursor-{}-{}.mov",
        std::process::id(),
        chrono::Local::now().timestamp_millis()
    ))
}

pub struct CleanupOnDrop(pub PathBuf);
impl Drop for CleanupOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
