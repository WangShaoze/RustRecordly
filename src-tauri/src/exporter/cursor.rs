use super::plan::ExportPlan;
use super::{Clip, ExportSettings};
use crate::cursor::{CleanupOnDrop, CursorRenderConfig, CursorRenderRequest, ExportClipSpan};
use crate::paths::cache_dir;
use crate::process::boot_log;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Default)]
pub(super) struct CursorTrack {
    pub(super) input: Option<usize>,
    // 必须持有到 FFmpeg 导出结束，确保临时中间片不会被提前删除。
    _guard: Option<CleanupOnDrop>,
}

pub(super) struct CursorRender<'a> {
    pub(super) ffmpeg: &'a Path,
    pub(super) clips: &'a [Clip],
    pub(super) settings: &'a ExportSettings,
    pub(super) plan: &'a ExportPlan<'a>,
    pub(super) progress_cb: &'a dyn Fn(f32),
}

pub(super) fn render_track(
    request: &CursorRender<'_>,
    command: &mut Command,
) -> Result<CursorTrack, String> {
    let Some(config) = request.settings.cursor.as_ref().filter(|c| c.enabled) else {
        return Ok(CursorTrack::default());
    };
    let spans = export_clip_spans(request.clips);
    let temp_track = crate::cursor::temp_cursor_track_path();
    let guard = CleanupOnDrop(temp_track.clone());
    let rendered = render_cursor_file(request, config, &spans, &temp_track);
    match rendered {
        Ok(Some(path)) => {
            let input = request.plan.inputs.next_input;
            command.arg("-i").arg(&path);
            Ok(CursorTrack {
                input: Some(input),
                _guard: Some(guard),
            })
        }
        Ok(None) => Ok(CursorTrack::default()),
        Err(error) => {
            boot_log(&format!("cursor track render failed: {error}"));
            Err(format!("光标特效合成失败：{error}"))
        }
    }
}

fn export_clip_spans(clips: &[Clip]) -> Vec<ExportClipSpan> {
    let mut spans = Vec::with_capacity(clips.len());
    let mut offset = 0.0_f64;
    for clip in clips {
        spans.push(ExportClipSpan {
            path: PathBuf::from(&clip.path),
            trim_start: clip.trim_start,
            trim_end: clip.trim_end,
            speed: clip.speed,
            timeline_offset: offset,
        });
        offset += clip.output_duration();
    }
    spans
}

fn render_cursor_file(
    request: &CursorRender<'_>,
    config: &CursorRenderConfig,
    spans: &[ExportClipSpan],
    temp_track: &Path,
) -> Result<Option<PathBuf>, String> {
    let canvas = &request.plan.canvas;
    crate::cursor::render_cursor_track(&CursorRenderRequest {
        ffmpeg: request.ffmpeg,
        output_mov: temp_track,
        clips: spans,
        zooms: &request.plan.zooms,
        cfg: config,
        canvas_width: canvas.width as u32,
        canvas_height: canvas.height as u32,
        pad_x: canvas.pad_x,
        pad_y: canvas.pad_y,
        source_width: canvas.inner_width,
        source_height: canvas.inner_height,
        fps: canvas.fps,
        total: canvas.total,
        cache_dir: &cache_dir(),
        progress_cb: &|progress| {
            (request.progress_cb)(progress.clamp(0.0, 0.08));
        },
    })
}
