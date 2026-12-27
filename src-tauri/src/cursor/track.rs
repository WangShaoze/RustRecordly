// ---------------- 透明光标轨道合成 ----------------

mod encoder;
mod frame;

use self::encoder::{finish_encoder, spawn_cursor_encoder};
use self::frame::TrackFrameRenderer;
use super::meta::{load_meta, CursorMeta};
use super::render::CursorRenderConfig;
use super::zoom::ZoomItem;
use base64::Engine as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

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

#[derive(Clone, Copy)]
struct Canvas {
    width: u32,
    height: u32,
}

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

pub struct CursorRenderRequest<'a> {
    pub ffmpeg: &'a Path,
    pub output_mov: &'a Path,
    pub clips: &'a [ExportClipSpan],
    pub zooms: &'a [ZoomItem],
    pub cfg: &'a CursorRenderConfig,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub pad_x: i64,
    pub pad_y: i64,
    pub source_width: i64,
    pub source_height: i64,
    pub fps: u32,
    pub total: f64,
    pub cache_dir: &'a Path,
    pub progress_cb: &'a dyn Fn(f32),
}

struct CursorTrackRequest<'a> {
    ffmpeg: &'a Path,
    output_mov: &'a Path,
    clips: &'a [ExportClipSpan],
    zooms: &'a [ZoomItem],
    cfg: &'a CursorRenderConfig,
    canvas: Canvas,
    pad: Point,
    source_width: f64,
    source_height: f64,
    fps: u32,
    total: f64,
    cache_dir: &'a Path,
    progress_cb: &'a dyn Fn(f32),
}

struct OutputClick {
    t: f64,
    x: f64,
    y: f64,
}

struct CursorSprite {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    ready: bool,
}

struct TrackContent {
    metas: Vec<Option<CursorMeta>>,
    clicks: Vec<OutputClick>,
    sprite: CursorSprite,
}

pub fn render_cursor_track(request: &CursorRenderRequest<'_>) -> Result<Option<PathBuf>, String> {
    let request = CursorTrackRequest {
        ffmpeg: request.ffmpeg,
        output_mov: request.output_mov,
        clips: request.clips,
        zooms: request.zooms,
        cfg: request.cfg,
        canvas: Canvas {
            width: request.canvas_width,
            height: request.canvas_height,
        },
        pad: Point {
            x: request.pad_x as f64,
            y: request.pad_y as f64,
        },
        source_width: request.source_width as f64,
        source_height: request.source_height as f64,
        fps: request.fps.clamp(1, 120),
        total: request.total,
        cache_dir: request.cache_dir,
        progress_cb: request.progress_cb,
    };
    render_track_request(&request)
}

fn render_track_request(request: &CursorTrackRequest) -> Result<Option<PathBuf>, String> {
    if !request.cfg.enabled {
        return Ok(None);
    }
    if !request.cfg.show_cursor && (!request.cfg.click_play || request.cfg.click_effect == 0) {
        return Ok(None);
    }
    let Some(content) = prepare_track(request.clips, request.cfg, request.total)? else {
        return Ok(None);
    };
    if let Some(parent) = request.output_mov.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::create_dir_all(request.cache_dir);
    let mut child = spawn_cursor_encoder(
        request.ffmpeg,
        request.output_mov,
        request.canvas,
        request.fps,
    )?;
    let mut stdin = child.stdin.take().ok_or("无法写入光标帧数据")?;
    let stderr = child.stderr.take();
    let renderer = TrackFrameRenderer::new(request, &content);
    let total_frames = (request.total * request.fps as f64).round().max(1.0) as u64;
    let write_result = renderer
        .write_frames(&mut stdin, total_frames, request.progress_cb)
        .and_then(|_| stdin.flush().map_err(|e| format!("刷新光标流失败：{e}")));
    drop(stdin);
    finish_encoder(child, stderr, write_result)?;
    if !request.output_mov.exists() {
        return Err("光标透明轨道未生成".to_owned());
    }
    let _ = request.cache_dir;
    Ok(Some(request.output_mov.to_path_buf()))
}

fn prepare_track(
    clips: &[ExportClipSpan],
    cfg: &CursorRenderConfig,
    total: f64,
) -> Result<Option<TrackContent>, String> {
    // 载入每段素材的鼠标遥测，预计算片段源时间区间与点击的输出时间
    let metas: Vec<Option<CursorMeta>> = clips.iter().map(|c| load_meta(&c.path)).collect();
    let has_points = metas
        .iter()
        .any(|m| m.as_ref().map(|m| !m.points.is_empty()).unwrap_or(false));
    let clicks = collect_output_clicks(clips, &metas, cfg, total);
    if !cfg.show_cursor && clicks.is_empty() {
        return Ok(None);
    }
    if !has_points && clicks.is_empty() {
        return Ok(None);
    }
    let sprite = decode_sprite(cfg)?;
    Ok(Some(TrackContent {
        metas,
        clicks,
        sprite,
    }))
}

fn collect_output_clicks(
    clips: &[ExportClipSpan],
    metas: &[Option<CursorMeta>],
    cfg: &CursorRenderConfig,
    total: f64,
) -> Vec<OutputClick> {
    let mut out_clicks = Vec::new();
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
                        out_clicks.push(OutputClick {
                            t: t_out.max(0.0),
                            x: cl.x,
                            y: cl.y,
                        });
                    }
                }
            }
        }
        out_clicks.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    }
    out_clicks
}

fn decode_sprite(cfg: &CursorRenderConfig) -> Result<CursorSprite, String> {
    let pixels: Vec<u8> = if cfg.sprite_b64.is_empty() {
        Vec::new()
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(&cfg.sprite_b64)
            .map_err(|e| format!("解码光标精灵图失败：{e}"))?
    };
    let ready = cfg.sprite_w > 0
        && cfg.sprite_h > 0
        && pixels.len() == (cfg.sprite_w as usize) * (cfg.sprite_h as usize) * 4;
    Ok(CursorSprite {
        pixels,
        width: cfg.sprite_w,
        height: cfg.sprite_h,
        ready,
    })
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
