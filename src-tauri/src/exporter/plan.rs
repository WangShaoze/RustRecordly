use super::{Clip, ExportSettings, MediaClip, OverlayItem};
use crate::media::probe_has_audio;
use crate::paths::base_dir;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) struct Canvas {
    pub(super) width: i64,
    pub(super) height: i64,
    pub(super) pad_x: i64,
    pub(super) pad_y: i64,
    pub(super) inner_width: i64,
    pub(super) inner_height: i64,
    pub(super) fps: u32,
    pub(super) background: String,
    pub(super) encoder: String,
    pub(super) is_gif: bool,
    pub(super) total: f64,
}

impl Canvas {
    fn new(settings: &ExportSettings, total: f64) -> Self {
        // yuv420p 只接受偶数宽高，前端即使传奇数也要在这里兜底
        let width = even(settings.width.max(320) as i64);
        let height = even(settings.height.max(240) as i64);
        // 内边距按目标画面比例缩放，避免剩余画面区域偏离目标宽高比。
        let pad_x = if settings.padding > 0 {
            settings
                .padding
                .min((width.min(height) / 2 - 8).max(0) as u32) as i64
        } else {
            0
        };
        let pad_y = if pad_x > 0 {
            ((pad_x as f64) * (height as f64) / (width as f64))
                .round()
                .min((height / 2 - 8).max(1) as f64) as i64
        } else {
            0
        };
        let inner_width = even(width - 2 * pad_x).max(64);
        let inner_height = even(height - 2 * pad_y).max(64);
        Self {
            width,
            height,
            pad_x,
            pad_y,
            inner_width,
            inner_height,
            fps: settings.fps.clamp(1, 120),
            background: safe_color(&settings.background),
            encoder: settings.encoder.clone(),
            is_gif: settings.format.eq_ignore_ascii_case("gif"),
            total,
        }
    }
}

pub(super) struct IndexedMedia<'a> {
    pub(super) input: usize,
    pub(super) clip: &'a MediaClip,
}

pub(super) struct IndexedOverlay<'a> {
    pub(super) input: usize,
    pub(super) overlay: &'a OverlayItem,
}

pub(super) struct InputPlan<'a> {
    pub(super) media: Vec<IndexedMedia<'a>>,
    pub(super) overlays: Vec<IndexedOverlay<'a>>,
    pub(super) background_image: Option<usize>,
    pub(super) round_mask: Option<usize>,
    pub(super) scene_background: Option<usize>,
    pub(super) corner_overlay: Option<usize>,
    pub(super) next_input: usize,
}

impl<'a> InputPlan<'a> {
    fn new(
        clips: &[Clip],
        settings: &'a ExportSettings,
        is_gif: bool,
        has_round_mask: bool,
        scene: Option<&super::scene::SceneAssets>,
    ) -> Self {
        let mut next_input = clips.len();
        let media = collect_media(settings, is_gif, &mut next_input);
        let overlays = collect_overlays(settings, &mut next_input);
        let static_scene = scene.is_some();
        let background_image = if static_scene {
            None
        } else {
            collect_background_image(settings, &mut next_input)
        };
        let round_mask = if has_round_mask && !static_scene {
            let input = next_input;
            next_input += 1;
            Some(input)
        } else {
            None
        };
        let scene_background = scene.map(|_| {
            let input = next_input;
            next_input += 1;
            input
        });
        let corner_overlay = scene.and_then(|assets| assets.corners.as_ref()).map(|_| {
            let input = next_input;
            next_input += 1;
            input
        });
        Self {
            media,
            overlays,
            background_image,
            round_mask,
            scene_background,
            corner_overlay,
            next_input,
        }
    }
}

pub(super) struct ExportPlan<'a> {
    pub(super) output: PathBuf,
    /// 先写临时文件，成功后再原子替换，避免中断留下无法播放的半成品
    pub(super) output_temp: PathBuf,
    /// 预渲染的静态圆角遮罩 PNG（避免每帧执行 geq）
    pub(super) round_mask: Option<PathBuf>,
    /// 静态背景、阴影与圆角图层，主导出时只做叠加
    pub(super) scene: Option<super::scene::SceneAssets>,
    pub(super) canvas: Canvas,
    pub(super) inputs: InputPlan<'a>,
    pub(super) has_audio: Vec<bool>,
    pub(super) zooms: Vec<crate::cursor::ZoomItem>,
}

pub(super) fn prepare_export<'a>(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &'a ExportSettings,
) -> Result<ExportPlan<'a>, String> {
    let total: f64 = clips.iter().map(|clip| clip.output_duration()).sum();
    if total <= 0.01 {
        return Err("时间线为空或片段长度无效".to_owned());
    }
    let output = resolve_output_path(settings);
    if output.as_os_str().is_empty() {
        return Err("输出路径为空".to_owned());
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let canvas = Canvas::new(settings, total);
    let has_audio = clips
        .iter()
        .map(|clip| probe_has_audio(ffmpeg, Path::new(&clip.path)))
        .collect();
    let round_mask = prepare_round_mask(ffmpeg, &canvas, settings.corner_radius);
    let scene = super::scene::prepare_scene(ffmpeg, &canvas, settings, round_mask.as_deref());
    let inputs = InputPlan::new(
        clips,
        settings,
        canvas.is_gif,
        round_mask.is_some(),
        scene.as_ref(),
    );
    let zooms = crate::cursor::normalize_zooms(&settings.zooms);
    let output_temp = temp_output_path(&output);
    Ok(ExportPlan {
        output,
        output_temp,
        round_mask,
        scene,
        canvas,
        inputs,
        has_audio,
        zooms,
    })
}

/// 圆角遮罩与画面内容无关，按尺寸缓存生成一次即可反复使用
fn prepare_round_mask(ffmpeg: &Path, canvas: &Canvas, corner_radius: u32) -> Option<PathBuf> {
    if corner_radius == 0 {
        return None;
    }
    let radius = corner_radius
        .min((canvas.inner_width / 2) as u32)
        .min((canvas.inner_height / 2) as u32)
        .max(1) as i64;
    let dir = crate::paths::cache_dir();
    let path = dir.join(format!(
        "round-mask-v3-{}x{}-{radius}.png",
        canvas.inner_width, canvas.inner_height
    ));
    if path.is_file() {
        return Some(path);
    }
    let alpha = super::filters::rounded_alpha(canvas.inner_width, canvas.inner_height, radius);
    let mut command = Command::new(ffmpeg);
    command
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("lavfi")
        .arg("-i")
        .arg(format!(
            "color=c=white:s={}x{}:d=1",
            canvas.inner_width, canvas.inner_height
        ))
        .arg("-vf")
        .arg(format!("format=rgba,geq=r=255:g=255:b=255:a='{alpha}'"))
        .arg("-frames:v")
        .arg("1")
        .arg(&path);
    crate::process::no_window(&mut command);
    let ok = command
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    (ok && path.is_file()).then_some(path)
}

fn temp_output_path(output: &Path) -> PathBuf {
    let stem = output
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("export");
    let ext = output
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("mp4");
    output.with_file_name(format!("{stem}.exporting.{ext}"))
}

fn resolve_output_path(settings: &ExportSettings) -> PathBuf {
    let output = PathBuf::from(&settings.output_path);
    if output.is_absolute() {
        output
    } else {
        base_dir().join(&settings.output_path)
    }
}

fn collect_media<'a>(
    settings: &'a ExportSettings,
    is_gif: bool,
    next_input: &mut usize,
) -> Vec<IndexedMedia<'a>> {
    let mut valid = Vec::new();
    let Some(media_clips) = settings.media_clips.as_ref() else {
        return valid;
    };
    for clip in media_clips {
        if !is_valid_media(clip, is_gif) {
            continue;
        }
        valid.push(IndexedMedia {
            input: *next_input,
            clip,
        });
        *next_input += 1;
    }
    valid
}

fn is_valid_media(clip: &MediaClip, is_gif: bool) -> bool {
    matches!(clip.kind.as_str(), "camera" | "audio")
        && clip.visible
        && (clip.kind != "audio" || (!is_gif && !clip.muted))
        && clip.output_duration() > 0.01
        && Path::new(&clip.path).exists()
}

fn collect_overlays<'a>(
    settings: &'a ExportSettings,
    next_input: &mut usize,
) -> Vec<IndexedOverlay<'a>> {
    let mut valid = Vec::new();
    for overlay in &settings.overlays {
        if !Path::new(&overlay.path).exists() {
            continue;
        }
        valid.push(IndexedOverlay {
            input: *next_input,
            overlay,
        });
        *next_input += 1;
    }
    valid
}

fn collect_background_image(settings: &ExportSettings, next_input: &mut usize) -> Option<usize> {
    let image = settings.background_image.as_ref()?;
    if !Path::new(image).exists() {
        return None;
    }
    let input = *next_input;
    *next_input += 1;
    Some(input)
}

pub(super) fn append_inputs(
    command: &mut Command,
    plan: &ExportPlan<'_>,
    clips: &[Clip],
    settings: &ExportSettings,
) {
    for clip in clips {
        command
            .arg("-ss")
            .arg(clip.trim_start.to_string())
            .arg("-t")
            .arg(clip.selected_duration().to_string())
            .arg("-i")
            .arg(&clip.path);
    }
    // 无效媒体不占索引，摄像头/音频、叠加图和背景图片依次紧随录屏输入。
    for media in &plan.inputs.media {
        let clip = media.clip;
        command
            .arg("-ss")
            .arg(clip.trim_start.max(0.0).to_string())
            .arg("-t")
            .arg((clip.trim_end - clip.trim_start).max(0.0).to_string())
            .arg("-i")
            .arg(&clip.path);
    }
    for overlay in &plan.inputs.overlays {
        command.arg("-i").arg(&overlay.overlay.path);
    }
    if plan.inputs.background_image.is_some() {
        if let Some(image) = settings.background_image.as_ref() {
            command.arg("-loop").arg("1").arg("-i").arg(image);
        }
    }
    if plan.inputs.round_mask.is_some() {
        if let Some(mask) = plan.round_mask.as_ref() {
            command
                .arg("-loop")
                .arg("1")
                .arg("-framerate")
                .arg(plan.canvas.fps.to_string())
                .arg("-i")
                .arg(mask);
        }
    }
    append_scene_inputs(command, plan);
}

fn append_scene_inputs(command: &mut Command, plan: &ExportPlan<'_>) {
    let Some(scene) = plan.scene.as_ref() else {
        return;
    };
    if plan.inputs.scene_background.is_some() {
        command
            .arg("-loop")
            .arg("1")
            .arg("-framerate")
            .arg(plan.canvas.fps.to_string())
            .arg("-i")
            .arg(&scene.background);
    }
    if plan.inputs.corner_overlay.is_none() {
        return;
    }
    if let Some(corners) = scene.corners.as_ref() {
        command
            .arg("-loop")
            .arg("1")
            .arg("-framerate")
            .arg(plan.canvas.fps.to_string())
            .arg("-i")
            .arg(corners);
    }
}

fn even(value: i64) -> i64 {
    (value / 2) * 2
}

fn safe_color(input: &str) -> String {
    let value = input.trim();
    if value.len() == 7
        && value.starts_with('#')
        && value[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        format!("0x{}", &value[1..])
    } else {
        "0xdbe7ff".to_owned()
    }
}
