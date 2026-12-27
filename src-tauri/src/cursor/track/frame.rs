// ---------------- 光标轨道逐帧绘制 ----------------

use super::super::effects::{draw_click_effect_progress, ClickEffectStyle};
use super::super::motion::{cursor_pose_at, CursorMotionCfg};
use super::super::pixels::{blit_sprite, CursorFrame, SpriteCanvas};
use super::super::render::{parse_hex_rgb, CursorRenderConfig};
use super::super::zoom::{zoom_state_at, ZoomState};
use super::{CursorTrackRequest, ExportClipSpan, Point, TrackContent};
use std::io::Write;

struct TrackStyle {
    cursor_px: f64,
    base_r: f64,
    fx_alpha: f32,
    fx_rgb: (f32, f32, f32),
    fx_dur: f64,
}

impl TrackStyle {
    fn from_config(cfg: &CursorRenderConfig, source_height: f64) -> Self {
        let k = source_height / 1080.0;
        Self {
            cursor_px: (8.0 + cfg.size.clamp(0.0, 100.0) * 0.7) * k,
            base_r: (8.0 + cfg.effect_size.clamp(0.0, 100.0) * 0.9) * k,
            fx_alpha: (cfg.effect_opacity.clamp(0.0, 100.0) / 100.0) as f32 * 0.85,
            fx_rgb: parse_hex_rgb(&cfg.effect_color),
            fx_dur: 0.15 + (cfg.effect_duration.clamp(0.0, 100.0) / 100.0) * 1.85,
        }
    }
}

pub(super) struct TrackFrameRenderer<'a, 'b> {
    request: &'a CursorTrackRequest<'b>,
    content: &'a TrackContent,
    motion_cfg: CursorMotionCfg,
    style: TrackStyle,
}

impl<'a, 'b> TrackFrameRenderer<'a, 'b> {
    pub(super) fn new(request: &'a CursorTrackRequest<'b>, content: &'a TrackContent) -> Self {
        let cfg = request.cfg;
        let motion_cfg = CursorMotionCfg {
            sway: cfg.sway,
            idle_hide: cfg.idle_hide,
            click_zoom: cfg.click_zoom,
            click_zoom_strength: cfg.click_zoom_strength,
            bounce_speed: cfg.bounce_speed,
        };
        let style = TrackStyle::from_config(cfg, request.source_height);
        Self {
            request,
            content,
            motion_cfg,
            style,
        }
    }

    // 分段进度映射到 0..0.10（后续 ffmpeg 合成占主要进度）
    pub(super) fn write_frames(
        &self,
        stdin: &mut dyn Write,
        total_frames: u64,
        progress_cb: &dyn Fn(f32),
    ) -> Result<(), String> {
        let canvas = self.request.canvas;
        let mut frame = vec![0u8; (canvas.width as usize) * (canvas.height as usize) * 4];
        for f_idx in 0..total_frames {
            frame.fill(0);
            let t_out = f_idx as f64 / self.request.fps as f64;
            self.render_frame(&mut frame, t_out);
            stdin
                .write_all(&frame)
                .map_err(|e| format!("写入光标帧失败：{e}"))?;
            if f_idx % (self.request.fps as u64 * 5).max(1) == 0 {
                let frac = f_idx as f32 / total_frames as f32;
                progress_cb(frac * 0.08);
            }
        }
        Ok(())
    }

    fn render_frame(&self, pixels: &mut [u8], t_out: f64) {
        let canvas = self.request.canvas;
        let mut frame = CursorFrame {
            pixels,
            width: canvas.width,
            height: canvas.height,
        };
        let zs = zoom_state_at(self.request.zooms, t_out, self.request.fps);
        self.draw_click_effects(&mut frame, t_out, &zs);
        self.draw_cursor(&mut frame, t_out, &zs);
    }

    fn draw_click_effects(&self, frame: &mut CursorFrame, t_out: f64, zs: &ZoomState) {
        if self.content.clicks.is_empty() {
            return;
        }
        // 点击位置固定，仅随缩放平移变换映射到屏幕
        let start_idx = self
            .content
            .clicks
            .partition_point(|c| c.t < t_out - self.style.fx_dur);
        for click in &self.content.clicks[start_idx..] {
            let dt = t_out - click.t;
            if dt < 0.0 {
                continue;
            }
            if dt >= self.style.fx_dur {
                break;
            }
            let p = dt / self.style.fx_dur;
            let point = self.screen_point(click.x, click.y, zs);
            let style = ClickEffectStyle {
                kind: self.request.cfg.click_effect,
                center: (point.x, point.y),
                base_radius: self.style.base_r,
                progress: p,
                rgb: self.style.fx_rgb,
                alpha: self.style.fx_alpha,
            };
            draw_click_effect_progress(frame, style);
        }
    }

    fn draw_cursor(&self, frame: &mut CursorFrame, t_out: f64, zs: &ZoomState) {
        let cfg = self.request.cfg;
        let sprite = &self.content.sprite;
        if !cfg.show_cursor || !sprite.ready {
            return;
        }
        // 轨迹平滑不改变点击时刻
        let Some((ci, ts)) = source_time_at(self.request.clips, t_out) else {
            return;
        };
        let Some(Some(meta)) = self.content.metas.get(ci) else {
            return;
        };
        let Some(pose) = cursor_pose_at(&meta.points, &meta.clicks, ts, &self.motion_cfg) else {
            return;
        };
        let point = self.screen_point(pose.x, pose.y, zs);
        let side = self.style.cursor_px * pose.scale;
        let dx0 = point.x - cfg.hotspot_x * side;
        let dy0 = point.y - cfg.hotspot_y * side;
        let sprite_canvas = SpriteCanvas {
            pixels: &sprite.pixels,
            source_width: sprite.width,
            source_height: sprite.height,
            x: dx0,
            y: dy0,
            width: side,
            height: side,
            alpha: pose.alpha as f32,
        };
        blit_sprite(frame, sprite_canvas);
    }

    fn screen_point(&self, x: f64, y: f64, zs: &ZoomState) -> Point {
        let sx = zs.s * x + zs.tx;
        let sy = zs.s * y + zs.ty;
        Point {
            x: self.request.pad.x + sx * self.request.source_width,
            y: self.request.pad.y + sy * self.request.source_height,
        }
    }
}

fn source_time_at(clips: &[ExportClipSpan], t_out: f64) -> Option<(usize, f64)> {
    for (i, c) in clips.iter().enumerate() {
        let dur_out = (c.trim_end - c.trim_start).max(0.0) / c.speed.max(0.05);
        let end_t = c.timeline_offset + dur_out;
        if (t_out >= c.timeline_offset && t_out < end_t)
            || (i + 1 == clips.len() && t_out <= end_t + 0.001)
        {
            let local = (t_out - c.timeline_offset).max(0.0);
            let ts = c.trim_start + local * c.speed.max(0.05);
            if ts >= c.trim_start - 0.05 && ts <= c.trim_end + 0.05 {
                return Some((i, ts));
            }
            break;
        }
    }
    None
}
