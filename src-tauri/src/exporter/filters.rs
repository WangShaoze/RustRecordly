use super::plan::{Canvas, ExportPlan};
use super::{BlurRegion, Clip, ExportSettings};
use crate::media::probe_has_audio;
use std::path::Path;

pub(super) struct FilterGraph {
    pub(super) filters: Vec<String>,
    pub(super) composed: String,
    pub(super) audio_label: String,
    pub(super) needs_final_format: bool,
}

impl FilterGraph {
    fn new() -> Self {
        Self {
            filters: Vec::new(),
            composed: String::new(),
            audio_label: String::new(),
            needs_final_format: false,
        }
    }
}

pub(super) fn build_base_graph(
    ffmpeg: &Path,
    plan: &ExportPlan<'_>,
    clips: &[Clip],
    settings: &ExportSettings,
) -> FilterGraph {
    let mut graph = FilterGraph::new();
    push_clip_video_filters(&mut graph, &plan.canvas, clips);
    let audio_labels = push_screen_audio_filters(&mut graph, plan, clips, settings);
    connect_screen_tracks(&mut graph, clips.len(), audio_labels);
    mix_independent_audio(ffmpeg, &mut graph, plan, settings);
    if plan.inputs.scene_background.is_none() {
        append_rounding(
            &mut graph,
            &plan.canvas,
            settings.corner_radius,
            plan.inputs.round_mask,
        );
    }
    // 跟随缩放的摄像头必须在 zoom 之前合成，才能和录屏一起放大/移动
    super::camera::append_cameras(&mut graph, plan, true);
    append_zooms(&mut graph, plan);
    if let Some(scene_input) = plan.inputs.scene_background {
        append_static_scene(&mut graph, plan, scene_input);
    } else {
        append_background(
            &mut graph,
            &plan.canvas,
            settings,
            plan.inputs.background_image,
        );
    }
    super::camera::append_cameras(&mut graph, plan, false);
    append_blur_regions(&mut graph, &plan.canvas, &settings.blur_regions);
    append_overlays(&mut graph, plan);
    graph
}

fn push_clip_video_filters(graph: &mut FilterGraph, canvas: &Canvas, clips: &[Clip]) {
    let fps = canvas.fps;
    let width = canvas.inner_width;
    let height = canvas.inner_height;
    for (index, clip) in clips.iter().enumerate() {
        let speed = clip.speed.clamp(0.1, 16.0);
        graph.filters.push(format!(
            "[{index}:v]fps={fps},format=rgba,scale={width}:{height}:force_original_aspect_ratio=decrease:flags=bicubic,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:0x00000000,setsar=1,setpts=(PTS-STARTPTS)/{speed}[v{index}]"
        ));
    }
}

fn push_screen_audio_filters(
    graph: &mut FilterGraph,
    plan: &ExportPlan<'_>,
    clips: &[Clip],
    settings: &ExportSettings,
) -> Vec<String> {
    let mut labels = Vec::new();
    if plan.canvas.is_gif {
        return labels;
    }
    for (index, clip) in clips.iter().enumerate() {
        let label = format!("[a{index}]");
        if settings.media_clips.is_some() || !plan.has_audio[index] || clip.muted {
            let duration = clip.output_duration();
            graph.filters.push(format!(
                "anullsrc=r=48000:cl=stereo:d={duration:.3}[a{index}]"
            ));
        } else {
            let chain = atempo_volume(clip.speed, clip.volume);
            graph.filters.push(format!(
                "[{index}:a]aformat=sample_rates=48000:channel_layouts=stereo,{chain}asetpts=PTS-STARTPTS[a{index}]"
            ));
        }
        labels.push(label);
    }
    labels
}

fn connect_screen_tracks(graph: &mut FilterGraph, clip_count: usize, audio_labels: Vec<String>) {
    graph.composed = if clip_count == 1 {
        "[v0]".to_owned()
    } else {
        let labels: String = (0..clip_count).map(|index| format!("[v{index}]")).collect();
        graph
            .filters
            .push(format!("{labels}concat=n={clip_count}:v=1:a=0[vcat]"));
        "[vcat]".to_owned()
    };
    if !graph.audio_label.is_empty() || audio_labels.is_empty() {
        return;
    }
    graph.audio_label = if clip_count == 1 {
        audio_labels[0].clone()
    } else {
        let labels = audio_labels.join("");
        graph
            .filters
            .push(format!("{labels}concat=n={clip_count}:v=0:a=1[acat]"));
        "[acat]".to_owned()
    };
}

fn mix_independent_audio(
    ffmpeg: &Path,
    graph: &mut FilterGraph,
    plan: &ExportPlan<'_>,
    settings: &ExportSettings,
) {
    // 现代多轨项目以静音录屏为基轨，再混入所有独立音频，防止原声重复。
    if plan.canvas.is_gif || settings.media_clips.is_none() {
        return;
    }
    let mut mix_labels = vec![graph.audio_label.clone()];
    for (media_index, indexed) in plan.inputs.media.iter().enumerate() {
        let media = indexed.clip;
        if media.kind != "audio" || !probe_has_audio(ffmpeg, Path::new(&media.path)) {
            continue;
        }
        let label = format!("[am{media_index}]");
        let chain = atempo_volume(media.speed, media.volume);
        let delay = (media.timeline_start.max(0.0) * 1000.0).round() as i64;
        graph.filters.push(format!(
            "[{}:a]aformat=sample_rates=48000:channel_layouts=stereo,{chain}asetpts=PTS-STARTPTS,adelay={delay}:all=1{label}",
            indexed.input
        ));
        mix_labels.push(label);
    }
    if mix_labels.len() > 1 {
        graph.filters.push(format!(
            "{}amix=inputs={}:duration=first:dropout_transition=0:normalize=0[amixed]",
            mix_labels.join(""),
            mix_labels.len()
        ));
        graph.audio_label = "[amixed]".to_owned();
    }
}

/// 静态背景/阴影作为底图，录屏只需一次 overlay，圆角再用预渲染四角图层补齐。
fn append_static_scene(graph: &mut FilterGraph, plan: &ExportPlan<'_>, scene_input: usize) {
    graph
        .filters
        .push(format!("[{scene_input}:v]format=rgba[scenebg]"));
    graph.filters.push(format!(
        "[scenebg]{}overlay={}:{}:shortest=1[scene]",
        graph.composed, plan.canvas.pad_x, plan.canvas.pad_y
    ));
    graph.composed = "[scene]".to_owned();
    if let Some(corners) = plan.inputs.corner_overlay {
        graph.filters.push(format!(
            "{}[{corners}:v]overlay=0:0[scene_rounded]",
            graph.composed
        ));
        graph.composed = "[scene_rounded]".to_owned();
    }
    graph.needs_final_format = true;
}

fn append_rounding(
    graph: &mut FilterGraph,
    canvas: &Canvas,
    corner_radius: u32,
    mask_input: Option<usize>,
) {
    if corner_radius == 0 {
        return;
    }
    if let Some(input) = mask_input {
        // 圆角遮罩是静态图，预先渲染一次后循环复用，避免每帧执行数百万次 geq
        graph
            .filters
            .push(format!("[{input}:v]format=rgba,alphaextract[mask]"));
    } else {
        let width = canvas.inner_width;
        let height = canvas.inner_height;
        let radius = corner_radius
            .min((width / 2) as u32)
            .min((height / 2) as u32)
            .max(1) as i64;
        graph.filters.push(format!(
            "color=c=white:s={width}x{height}:r={}:d={:.3},format=rgba,geq=r=255:g=255:b=255:a='{}',alphaextract[mask]",
            canvas.fps,
            canvas.total,
            rounded_alpha(width, height, radius)
        ));
    }
    graph
        .filters
        .push(format!("{}[mask]alphamerge[rounded]", graph.composed));
    graph.composed = "[rounded]".to_owned();
}

/// 圆角 alpha 表达式：用平方距离代替 hypot，预渲染遮罩时也能更快。
/// 角落分支必须显式乘 255，否则 lte 只返回 0/1，四角会变成透明方角。
pub(super) fn rounded_alpha(width: i64, height: i64, radius: i64) -> String {
    let r2 = radius * radius;
    format!(
        "if(lt(X,{radius})*lt(Y,{radius}),255*lte((X-{radius})*(X-{radius})+(Y-{radius})*(Y-{radius}),{r2}),\
if(gt(X,{width}-{radius})*lt(Y,{radius}),255*lte((X-({width}-{radius}))*(X-({width}-{radius}))+(Y-{radius})*(Y-{radius}),{r2}),\
if(lt(X,{radius})*gt(Y,{height}-{radius}),255*lte((X-{radius})*(X-{radius})+(Y-({height}-{radius}))*(Y-({height}-{radius})),{r2}),\
if(gt(X,{width}-{radius})*gt(Y,{height}-{radius}),255*lte((X-({width}-{radius}))*(X-({width}-{radius}))+(Y-({height}-{radius}))*(Y-({height}-{radius})),{r2}),255))))"
    )
}

fn append_zooms(graph: &mut FilterGraph, plan: &ExportPlan<'_>) {
    // 与预览一致使用 smoothstep、焦点居中和边界约束；zoompan 内以帧号计算权重。
    for (index, zoom) in plan.zooms.iter().enumerate() {
        let output = format!("[zoom{index}]");
        let filter = crate::cursor::zoompan_filter(crate::cursor::ZoomPanRequest {
            input: &graph.composed,
            output: &output,
            zoom,
            fps: plan.canvas.fps,
            width: plan.canvas.inner_width,
            height: plan.canvas.inner_height,
        });
        graph.filters.push(filter);
        graph.composed = output;
    }
}

fn append_background(
    graph: &mut FilterGraph,
    canvas: &Canvas,
    settings: &ExportSettings,
    background_image: Option<usize>,
) {
    graph
        .filters
        .push(background_filter(canvas, background_image));
    if settings.shadow {
        graph
            .filters
            .push(format!("{}split=2[fgmain][fgshadow]", graph.composed));
        // 在 1/4 分辨率上做模糊再放大，阴影视觉几乎一致但开销降低约一个数量级
        let small_w = even(canvas.inner_width / 4).max(16);
        let small_h = even(canvas.inner_height / 4).max(16);
        graph.filters.push(format!(
            "[fgshadow]format=rgba,scale={small_w}:{small_h}:flags=bilinear,colorchannelmixer=aa=0.45,gblur=sigma=3.5,scale={}:{}:flags=bilinear[shblur]",
            canvas.inner_width, canvas.inner_height
        ));
        graph
            .filters
            .push("[bg][shblur]overlay=(W-w)/2+10:(H-h)/2+14:shortest=1[bgshadow]".to_owned());
        graph
            .filters
            .push("[bgshadow][fgmain]overlay=(W-w)/2:(H-h)/2:shortest=1[outv]".to_owned());
    } else {
        graph.filters.push(format!(
            "[bg]{}overlay=(W-w)/2:(H-h)/2:shortest=1[outv]",
            graph.composed
        ));
    }
    graph.composed = "[outv]".to_owned();
}

fn background_filter(canvas: &Canvas, background_image: Option<usize>) -> String {
    let width = canvas.width;
    let height = canvas.height;
    let fps = canvas.fps;
    let total = canvas.total;
    if let Some(input) = background_image {
        return format!(
            "[{input}:v]fps={fps},scale={width}:{height}:force_original_aspect_ratio=increase:flags=bicubic,crop={width}:{height},setsar=1,trim=duration={total:.3},setpts=PTS-STARTPTS[bg]"
        );
    }
    // 纯色背景做模糊没有任何视觉变化，直接输出可省掉整帧 boxblur
    format!(
        "color=c={}:s={width}x{height}:r={fps}:d={total:.3}[bg]",
        canvas.background
    )
}

/// 隐私遮挡：裁出区域，做模糊/像素化/纯色处理后按时间贴回原位置。
/// 相比透明 PNG 灰块，这样会真正破坏区域内的像素信息。
fn append_blur_regions(graph: &mut FilterGraph, canvas: &Canvas, regions: &[BlurRegion]) {
    for (index, region) in regions.iter().enumerate() {
        if region.end <= region.start {
            continue;
        }
        let (x, y, w, h) = blur_rect(canvas, region);
        graph.filters.push(format!(
            "{}split=2[blpre{index}][blsrc{index}]",
            graph.composed
        ));
        let effect = blur_effect(region);
        graph.filters.push(format!(
            "[blsrc{index}]crop={w}:{h}:{x}:{y},{effect}[blpatch{index}]"
        ));
        graph.filters.push(format!(
            "[blpre{index}][blpatch{index}]overlay={x}:{y}:enable='between(t\\,{:.3}\\,{:.3})'[blur{index}]",
            region.start, region.end
        ));
        graph.composed = format!("[blur{index}]");
        graph.needs_final_format = true;
    }
}

fn blur_rect(canvas: &Canvas, region: &BlurRegion) -> (i64, i64, i64, i64) {
    let width = canvas.width;
    let height = canvas.height;
    let w = even((region.w.clamp(0.01, 1.0) * width as f64).round() as i64).clamp(8, width);
    let h = even((region.h.clamp(0.01, 1.0) * height as f64).round() as i64).clamp(8, height);
    let x = ((region.x.clamp(0.0, 1.0) * width as f64).round() as i64).clamp(0, width - w);
    let y = ((region.y.clamp(0.0, 1.0) * height as f64).round() as i64).clamp(0, height - h);
    (x, y, w, h)
}

fn blur_effect(region: &BlurRegion) -> String {
    match region.style.as_str() {
        "solid" => "drawbox=x=0:y=0:w=iw:h=ih:color=black@0.97:t=fill".to_owned(),
        "pixelate" => {
            let block = (region.strength.round() as i64).clamp(4, 48);
            format!("pixelize=width={block}:height={block}")
        }
        _ => {
            let radius = (region.strength.round() as u32).clamp(2, 40);
            format!("boxblur=luma_radius={radius}:chroma_radius={radius}")
        }
    }
}

fn append_overlays(graph: &mut FilterGraph, plan: &ExportPlan<'_>) {
    // 字幕/标注叠加：透明 PNG 按时间区间 overlay 到成品画面。
    for (index, indexed) in plan.inputs.overlays.iter().enumerate() {
        let output = format!("[ov{index}]");
        let overlay = indexed.overlay;
        graph.filters.push(format!(
            "{}[{}:v]overlay=0:0:enable='between(t\\,{:.3}\\,{:.3})'{output}",
            graph.composed, indexed.input, overlay.start, overlay.end
        ));
        graph.composed = output;
    }
    if !plan.inputs.overlays.is_empty() {
        graph.needs_final_format = true;
    }
}

pub(super) fn append_cursor_graph(
    graph: &mut FilterGraph,
    cursor_input: Option<usize>,
    is_gif: bool,
) {
    if let Some(input) = cursor_input {
        graph.filters.push(format!(
            "{}[{input}:v]overlay=0:0:format=auto[curs]",
            graph.composed
        ));
        graph.composed = "[curs]".to_owned();
    }
    if graph.needs_final_format || cursor_input.is_some() {
        graph
            .filters
            .push(format!("{}format=yuv420p[outfinal]", graph.composed));
        graph.composed = "[outfinal]".to_owned();
    }
    if is_gif {
        graph
            .filters
            .push(format!("{}split=2[ga][gb]", graph.composed));
        graph
            .filters
            .push("[ga]palettegen=max_colors=256[pal]".to_owned());
        graph
            .filters
            .push("[gb][pal]paletteuse=dither=bayer[gifout]".to_owned());
        graph.composed = "[gifout]".to_owned();
    }
}

fn atempo_volume(speed: f64, volume: f64) -> String {
    let mut chain = String::new();
    let mut remaining = speed.clamp(0.1, 16.0);
    while remaining > 2.0 {
        chain.push_str("atempo=2.0,");
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        chain.push_str("atempo=0.5,");
        remaining /= 0.5;
    }
    if (remaining - 1.0).abs() > 0.001 {
        chain.push_str(&format!("atempo={remaining:.6},"));
    }
    let volume = volume.clamp(0.0, 4.0);
    if (volume - 1.0).abs() > 0.001 {
        chain.push_str(&format!("volume={volume:.4},"));
    }
    chain
}

fn even(value: i64) -> i64 {
    (value / 2) * 2
}
