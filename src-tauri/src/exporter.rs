use crate::cursor;
use crate::cursor::ZoomItem;
use crate::media::probe_has_audio;
use crate::paths::{base_dir, cache_dir};
use crate::process::{boot_log, no_window};
use crate::state::AppState;
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter, State};

// ---------- 导出 ----------
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct Clip {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) duration: f64,
    pub(crate) trim_start: f64,
    pub(crate) trim_end: f64,
    pub(crate) speed: f64,
    pub(crate) muted: bool,
    #[serde(default = "default_volume")]
    pub(crate) volume: f64,
}

fn default_volume() -> f64 {
    1.0
}
fn default_camera_position() -> String {
    "bottomRight".to_owned()
}
fn default_camera_shape() -> String {
    "round".to_owned()
}
fn default_camera_scale() -> f64 {
    1.0
}
fn default_visible() -> bool {
    true
}

/// 独立摄像头/音频轨片段。timeline_start 是相对整条录屏时间轴的输出秒数。
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct MediaClip {
    pub(crate) id: String,
    pub(crate) path: String,
    pub(crate) kind: String,
    pub(crate) trim_start: f64,
    pub(crate) trim_end: f64,
    pub(crate) speed: f64,
    pub(crate) timeline_start: f64,
    #[serde(default = "default_camera_position")]
    pub(crate) position: String,
    #[serde(default = "default_camera_shape")]
    pub(crate) shape: String,
    #[serde(default = "default_camera_scale")]
    pub(crate) scale: f64,
    #[serde(default)]
    pub(crate) muted: bool,
    #[serde(default = "default_volume")]
    pub(crate) volume: f64,
    #[serde(default = "default_visible")]
    pub(crate) visible: bool,
}

impl MediaClip {
    fn output_duration(&self) -> f64 {
        (self.trim_end - self.trim_start).max(0.0) / self.speed.max(0.01)
    }
}

/// 字幕/标注叠加项：前端把内容渲染成透明 PNG，后端按输出时间区间 overlay
#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct OverlayItem {
    path: String,
    start: f64,
    end: f64,
    #[serde(default)]
    blur_region: Option<Vec<f64>>, // [x, y, w, h] 相对 0-1；有值则对该区域做局部模糊
}

impl Clip {
    fn selected_duration(&self) -> f64 {
        (self.trim_end - self.trim_start).max(0.0)
    }
    fn output_duration(&self) -> f64 {
        self.selected_duration() / self.speed.max(0.01)
    }
}

#[derive(Serialize, Clone, serde::Deserialize)]
pub(crate) struct ExportSettings {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: u32,
    pub(crate) format: String,
    pub(crate) background: String,
    pub(crate) padding: u32,
    pub(crate) blur: u32,
    pub(crate) shadow: bool,
    pub(crate) shadow_depth: u32,
    pub(crate) corner_radius: u32,
    pub(crate) output_path: String,
    #[serde(default)]
    pub(crate) overlays: Vec<OverlayItem>,
    #[serde(default)]
    pub(crate) zooms: Vec<ZoomItem>,
    #[serde(default)]
    pub(crate) background_image: Option<String>,
    #[serde(default)]
    pub(crate) cursor: Option<cursor::CursorRenderConfig>,
    /// None 兼容旧项目；Some 表示屏幕原声已拆到独立音频轨，避免重复混音。
    #[serde(default)]
    pub(crate) media_clips: Option<Vec<MediaClip>>,
}

fn even(v: i64) -> i64 {
    (v / 2) * 2
}

fn safe_color(input: &str) -> String {
    let s = input.trim();
    if s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        format!("0x{}", &s[1..])
    } else {
        "0xdbe7ff".to_owned()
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
    let vol = volume.clamp(0.0, 4.0);
    if (vol - 1.0).abs() > 0.001 {
        chain.push_str(&format!("volume={vol:.4},"));
    }
    chain
}

fn camera_shape_filter(shape: &str, radius: i64) -> String {
    let alpha = match shape {
        "circle" => "if(lte(hypot(X-W/2,Y-H/2),min(W,H)/2),255,0)".to_owned(),
        "round" => {
            let r = radius.max(2);
            format!("if(lt(X,{r})*lt(Y,{r}),lte(hypot(X-{r},Y-{r}),{r}),if(gt(X,W-{r})*lt(Y,{r}),lte(hypot(X-(W-{r}),Y-{r}),{r}),if(lt(X,{r})*gt(Y,H-{r}),lte(hypot(X-{r},Y-(H-{r})),{r}),if(gt(X,W-{r})*gt(Y,H-{r}),lte(hypot(X-(W-{r}),Y-(H-{r})),{r}),255))))")
        }
        _ => "255".to_owned(),
    };
    format!("format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='{alpha}'")
}

#[tauri::command]
pub(crate) async fn export_video(
    app: AppHandle,
    clips: Vec<Clip>,
    settings: ExportSettings,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let ffmpeg = state.ffmpeg.clone();
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        run_export(&ffmpeg, &clips, &settings, &handle)
    })
    .await
    .map_err(|e| format!("导出线程失败：{e}"))?;
    match result {
        Ok(path) => Ok(serde_json::json!({ "ok": true, "path": path })),
        Err(e) => Ok(serde_json::json!({ "ok": false, "error": e })),
    }
}

fn run_export(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    app: &AppHandle,
) -> Result<String, String> {
    run_export_inner(ffmpeg, clips, settings, &|p| {
        let _ = app.emit("export-progress", p);
    })
}

pub(crate) fn run_export_inner(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    progress_cb: &dyn Fn(f32),
) -> Result<String, String> {
    let total: f64 = clips.iter().map(|c| c.output_duration()).sum();
    if total <= 0.01 {
        return Err("时间线为空或片段长度无效".to_owned());
    }
    let output = PathBuf::from(&settings.output_path);
    let is_rel = !output.is_absolute();
    let output = if is_rel {
        base_dir().join(&settings.output_path)
    } else {
        output
    };
    if output.as_os_str().is_empty() {
        return Err("输出路径为空".to_owned());
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let w = settings.width.max(320) as i64;
    let h = settings.height.max(240) as i64;
    // 内边距按目标画面比例缩放：若四边都用同一像素值，剩余画面区域会偏离 16:9，
    // scale=...:force_original_aspect_ratio=decrease 后会在两侧/上下出现透明黑边。
    let pad_x = if settings.padding > 0 {
        settings.padding.min((w.min(h) / 2 - 8).max(0) as u32) as i64
    } else {
        0
    };
    let pad_y = if pad_x > 0 {
        ((pad_x as f64) * (h as f64) / (w as f64))
            .round()
            .min((h / 2 - 8).max(1) as f64) as i64
    } else {
        0
    };
    let iw = even(w - 2 * pad_x).max(64);
    let ih = even(h - 2 * pad_y).max(64);
    let fps = settings.fps.clamp(1, 120);
    let bg = safe_color(&settings.background);
    let is_gif = settings.format.eq_ignore_ascii_case("gif");

    let has_audio: Vec<bool> = clips
        .iter()
        .map(|c| probe_has_audio(ffmpeg, Path::new(&c.path)))
        .collect();

    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-nostdin")
        .arg("-loglevel")
        .arg("warning");

    for clip in clips {
        let dur = clip.selected_duration();
        cmd.arg("-ss")
            .arg(clip.trim_start.to_string())
            .arg("-t")
            .arg(dur.to_string())
            .arg("-i")
            .arg(&clip.path);
    }

    // 独立摄像头/音频输入紧随录屏片段。无效文件不占索引，避免后续叠加输入错位。
    let mut next_input = clips.len();
    let mut valid_media: Vec<(usize, &MediaClip)> = Vec::new();
    if let Some(media) = settings.media_clips.as_ref() {
        for clip in media {
            if !matches!(clip.kind.as_str(), "camera" | "audio")
                || !clip.visible
                || (clip.kind == "audio" && (is_gif || clip.muted))
                || clip.output_duration() <= 0.01
                || !Path::new(&clip.path).exists()
            {
                continue;
            }
            let idx = next_input;
            next_input += 1;
            cmd.arg("-ss")
                .arg(clip.trim_start.max(0.0).to_string())
                .arg("-t")
                .arg((clip.trim_end - clip.trim_start).max(0.0).to_string())
                .arg("-i")
                .arg(&clip.path);
            valid_media.push((idx, clip));
        }
    }

    // 叠加图（字幕/标注 PNG）作为附加输入，索引紧随所有媒体之后。
    let mut valid_overlays: Vec<(usize, &OverlayItem)> = Vec::new();
    for ov in &settings.overlays {
        if Path::new(&ov.path).exists() {
            let idx = next_input;
            next_input += 1;
            cmd.arg("-i").arg(&ov.path);
            valid_overlays.push((idx, ov));
        }
    }

    // 背景图片作为叠加输入（铺满底板）
    let bg_image_idx = if let Some(img) = settings.background_image.as_ref() {
        if Path::new(img).exists() {
            let idx = next_input;
            next_input += 1;
            cmd.arg("-loop").arg("1").arg("-i").arg(img);
            Some(idx)
        } else {
            None
        }
    } else {
        None
    };

    let mut filters: Vec<String> = Vec::new();
    for (i, clip) in clips.iter().enumerate() {
        let speed = clip.speed.clamp(0.1, 16.0);
        filters.push(format!(
            "[{i}:v]fps={fps},format=rgba,scale={iw}:{ih}:force_original_aspect_ratio=decrease:flags=lanczos,pad={iw}:{ih}:(ow-iw)/2:(oh-ih)/2:0x00000000,setsar=1,setpts=(PTS-STARTPTS)/{speed}[v{i}]"
        ));
    }

    // 音频链：GIF 无需音频；有音频保留 + atempo 变速；无音频补静音
    let mut audio_labels: Vec<String> = Vec::new();
    if !is_gif {
        for (i, clip) in clips.iter().enumerate() {
            let speed = clip.speed.clamp(0.1, 16.0) as f64;
            if settings.media_clips.is_some() || !has_audio[i] || clip.muted {
                let dur = clip.output_duration();
                filters.push(format!("anullsrc=r=48000:cl=stereo:d={dur:.3}[a{i}]"));
                audio_labels.push(format!("[a{i}]"));
            } else {
                // 变速链
                let mut chain = String::new();
                let mut remaining = speed;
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
                let vol = clip.volume.clamp(0.0, 4.0);
                if (vol - 1.0).abs() > 0.001 {
                    chain.push_str(&format!("volume={vol:.4},"));
                }
                let chain = chain.trim_end_matches(',');
                let chain = if chain.is_empty() {
                    String::new()
                } else {
                    format!("{chain},")
                };
                filters.push(format!(
                    "[{i}:a]aformat=sample_rates=48000:channel_layouts=stereo,{chain}asetpts=PTS-STARTPTS[a{i}]"
                ));
                audio_labels.push(format!("[a{i}]"));
            }
        }
    }

    let video_label = if clips.len() == 1 {
        "[v0]".to_owned()
    } else {
        let labels: String = (0..clips.len()).map(|i| format!("[v{i}]")).collect();
        filters.push(format!("{labels}concat=n={}:v=1:a=0[vcat]", clips.len()));
        "[vcat]".to_owned()
    };

    let mut audio_label = if is_gif {
        String::new()
    } else if clips.len() == 1 {
        audio_labels[0].clone()
    } else {
        let labels: String = audio_labels.join("");
        filters.push(format!("{labels}concat=n={}:v=0:a=1[acat]", clips.len()));
        "[acat]".to_owned()
    };

    // 现代多轨项目以静音录屏为基轨，再混入所有独立音频，防止原声重复。
    if !is_gif && settings.media_clips.is_some() {
        let mut mix_labels = vec![audio_label.clone()];
        for (media_idx, (input_idx, media)) in valid_media.iter().enumerate() {
            if media.kind != "audio" || !probe_has_audio(ffmpeg, Path::new(&media.path)) {
                continue;
            }
            let label = format!("[am{media_idx}]");
            let chain = atempo_volume(media.speed, media.volume);
            let delay = (media.timeline_start.max(0.0) * 1000.0).round() as i64;
            filters.push(format!(
                "[{input_idx}:a]aformat=sample_rates=48000:channel_layouts=stereo,{chain}asetpts=PTS-STARTPTS,adelay={delay}:all=1{label}"
            ));
            mix_labels.push(label);
        }
        if mix_labels.len() > 1 {
            filters.push(format!(
                "{}amix=inputs={}:duration=first:dropout_transition=0:normalize=0[amixed]",
                mix_labels.join(""),
                mix_labels.len()
            ));
            audio_label = "[amixed]".to_owned();
        }
    }

    // 圆角蒙版
    let fg_label = if settings.corner_radius > 0 {
        let r = settings
            .corner_radius
            .min((iw / 2) as u32)
            .min((ih / 2) as u32)
            .max(1) as i64;
        let alpha = format!(
            "255*if(lt(X,{r})*lt(Y,{r}),lte(hypot(X-{r},Y-{r}),{r}),if(gt(X,{iw}-{r})*lt(Y,{r}),lte(hypot(X-({iw}-{r}),Y-{r}),{r}),if(lt(X,{r})*gt(Y,{ih}-{r}),lte(hypot(X-{r},Y-({ih}-{r})),{r}),if(gt(X,{iw}-{r})*gt(Y,{ih}-{r}),lte(hypot(X-({iw}-{r}),Y-({ih}-{r})),{r}),255))))"
        );
        let expr = format!("r=255:g=255:b=255:a='{alpha}'");
        filters.push(format!(
            "color=c=white:s={iw}x{ih}:r={fps}:d={total:.3},format=rgba,geq={expr}[mask]"
        ));
        let label = "[rounded]".to_owned();
        filters.push(format!("{video_label}[mask]alphamerge{label}"));
        label
    } else {
        video_label.clone()
    };

    // 缩放片段：使用与预览完全一致的 smoothstep 平滑出入 + 焦点居中 + 边界约束
    // （zoompan 不支持 `t` 变量，内部以帧号 `on` 计算权重）
    let norm_zooms = cursor::normalize_zooms(&settings.zooms);
    let mut zoom_label = fg_label.clone();
    for (zoom_counter, z) in norm_zooms.iter().enumerate() {
        let out_lbl = format!("[zoom{zoom_counter}]");
        let zp = cursor::zoompan_filter(&zoom_label, &out_lbl, z, fps, iw, ih);
        filters.push(zp);
        zoom_label = out_lbl;
    }

    // 背景 + 阴影 + 叠加
    let bg_filter = if let Some(idx) = bg_image_idx {
        // 图片背景：缩放铺满画布
        format!(
            "[{idx}:v]fps={fps},scale={w}:{h}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{h},setsar=1,trim=duration={total:.3},setpts=PTS-STARTPTS[bg]"
        )
    } else if settings.blur > 0 {
        let radius = settings.blur.clamp(1, 40);
        format!(
            "color=c={bg}:s={w}x{h}:r={fps}:d={total:.3},boxblur=luma_radius={radius}:chroma_radius={radius}[bg]"
        )
    } else {
        format!("color=c={bg}:s={w}x{h}:r={fps}:d={total:.3}[bg]")
    };
    filters.push(bg_filter);
    if settings.shadow {
        filters.push(format!("{zoom_label}split=2[fgmain][fgshadow]"));
        filters.push(
            "[fgshadow]format=rgba,colorchannelmixer=aa=0.45,gblur=sigma=14[shblur]".to_owned(),
        );
        filters.push(format!(
            "[bg][shblur]overlay=(W-w)/2+10:(H-h)/2+14:shortest=1[bgshadow]"
        ));
        filters.push(format!(
            "[bgshadow][fgmain]overlay=(W-w)/2:(H-h)/2:shortest=1[outv]"
        ));
    } else {
        filters.push(format!(
            "[bg]{zoom_label}overlay=(W-w)/2:(H-h)/2:shortest=1[outv]"
        ));
    }

    // 摄像头在 zoom 和场景背景之后叠加，因此尺寸/位置不受录屏缩放影响。
    let mut composed = "[outv]".to_owned();
    let mut has_camera_composite = false;
    let mut camera_count = 0usize;
    for (input_idx, media) in valid_media.iter().filter(|(_, m)| m.kind == "camera") {
        let scale = media.scale.clamp(0.2, 3.0);
        let cam_h = even((ih as f64 * 0.28 * scale).round() as i64).clamp(32, ih - 16);
        let margin = (ih as f64 * 0.06).round() as i64;
        let x = if media.position.ends_with("Left") {
            (pad_x + margin).to_string()
        } else if media.position.ends_with("Right") {
            format!("{}-w", pad_x + iw - margin)
        } else {
            format!("{}+({}-w)/2", pad_x, iw)
        };
        let y = if media.position.starts_with("top") {
            (pad_y + margin).to_string()
        } else if media.position.starts_with("bottom") {
            format!("{}-h", pad_y + ih - margin)
        } else {
            format!("{}+({}-h)/2", pad_y, ih)
        };
        let crop = if media.shape == "circle" {
            "crop='min(iw,ih)':'min(ih,iw)',"
        } else {
            ""
        };
        let shape = camera_shape_filter(&media.shape, (cam_h as f64 * 0.14) as i64);
        let camera_label = format!("[camera{camera_count}]");
        let speed = media.speed.clamp(0.1, 16.0);
        filters.push(format!(
            "[{input_idx}:v]fps={fps},{crop}scale=-2:{cam_h},{shape},setpts=(PTS-STARTPTS)/{speed}+{:.6}/TB{camera_label}",
            media.timeline_start.max(0.0)
        ));
        let out_label = format!("[camera_out{camera_count}]");
        let start = media.timeline_start.max(0.0);
        let end = start + media.output_duration();
        filters.push(format!(
            "{composed}{camera_label}overlay={x}:{y}:eof_action=pass:enable='between(t\\,{start:.3}\\,{end:.3})'{out_label}"
        ));
        composed = out_label;
        camera_count += 1;
        has_camera_composite = true;
    }

    // 字幕/标注叠加：透明 PNG 按时间区间 overlay 到成品画面
    for (k, (idx, ov)) in valid_overlays.iter().enumerate() {
        let out_lbl = format!("[ov{k}]");
        filters.push(format!(
            "{composed}[{idx}:v]overlay=0:0:enable='between(t\\,{:.3}\\,{:.3})'{out_lbl}",
            ov.start, ov.end
        ));
        composed = out_lbl.clone();
    }

    // 光标与点击特效透明轨道：Rust 逐帧渲染 RGBA → qtrle(alpha) 中间片 → 叠加到成品
    let mut cursor_track_input: Option<usize> = None;
    let cursor_guard = if let Some(ccfg) = settings.cursor.as_ref().filter(|c| c.enabled) {
        let mut spans = Vec::with_capacity(clips.len());
        let mut off = 0.0_f64;
        for c in clips {
            spans.push(cursor::ExportClipSpan {
                path: PathBuf::from(&c.path),
                trim_start: c.trim_start,
                trim_end: c.trim_end,
                speed: c.speed,
                timeline_offset: off,
            });
            off += c.output_duration();
        }
        let tmp_mov = cursor::temp_cursor_track_path();
        let guard = cursor::CleanupOnDrop(tmp_mov.clone());
        match cursor::render_cursor_track(
            ffmpeg,
            &tmp_mov,
            &spans,
            &norm_zooms,
            ccfg,
            w as u32,
            h as u32,
            pad_x,
            pad_y,
            iw,
            ih,
            fps,
            total,
            &cache_dir(),
            &|p| {
                progress_cb(p.clamp(0.0, 0.08));
            },
        ) {
            Ok(Some(path)) => {
                let idx = next_input;
                cmd.arg("-i").arg(&path);
                cursor_track_input = Some(idx);
                Some(guard)
            }
            Ok(None) => None,
            Err(e) => {
                boot_log(&format!("cursor track render failed: {e}"));
                return Err(format!("光标特效合成失败：{e}"));
            }
        }
    } else {
        None
    };
    let _keep_cursor_guard_until_done = cursor_guard;

    if let Some(cidx) = cursor_track_input {
        filters.push(format!("{composed}[{cidx}:v]overlay=0:0:format=auto[curs]"));
        composed = "[curs]".to_owned();
    }
    if has_camera_composite || !valid_overlays.is_empty() || cursor_track_input.is_some() {
        filters.push(format!("{composed}format=yuv420p[outfinal]"));
        composed = "[outfinal]".to_owned();
    }

    let final_video_label = if is_gif {
        filters.push(format!("{composed}split=2[ga][gb]"));
        filters.push("[ga]palettegen=max_colors=256[pal]".to_owned());
        filters.push("[gb][pal]paletteuse=dither=bayer[gifout]".to_owned());
        "[gifout]".to_owned()
    } else {
        composed.clone()
    };

    cmd.arg("-filter_complex")
        .arg(filters.join(";"))
        .arg("-map")
        .arg(final_video_label);
    if is_gif {
        cmd.arg("-loop").arg("0");
    } else {
        cmd.arg("-map")
            .arg(&audio_label)
            .arg("-c:v")
            .arg("libx264")
            .arg("-preset")
            .arg("veryfast")
            .arg("-crf")
            .arg("20")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg("-c:a")
            .arg("aac")
            .arg("-b:a")
            .arg("128k")
            .arg("-movflags")
            .arg("+faststart");
    }
    cmd.arg("-progress")
        .arg("pipe:1")
        .arg("-shortest")
        .arg(&output)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 FFmpeg 导出：{e}"))?;
    let stdout = child.stdout.take().ok_or("无法读取导出进度")?;
    let stderr = child.stderr.take().ok_or("无法读取导出日志")?;
    let log_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let mut r = stderr;
        let _ = r.read_to_string(&mut s);
        s
    });

    let reader = BufReader::new(stdout);
    for line in reader.lines().map_while(Result::ok) {
        let value = line
            .strip_prefix("out_time_us=")
            .or_else(|| line.strip_prefix("out_time_ms="))
            .or_else(|| line.strip_prefix("out_time="));
        if let Some(v) = value {
            let secs = if v.contains(':') {
                let p: Vec<&str> = v.split(':').collect();
                p[0].parse::<f64>().unwrap_or(0.0) * 3600.0
                    + p[1].parse::<f64>().unwrap_or(0.0) * 60.0
                    + p[2].parse::<f64>().unwrap_or(0.0)
            } else {
                v.parse::<f64>().unwrap_or(0.0) / 1_000_000.0
            };
            let raw = (secs / total).clamp(0.0, 1.0) as f32;
            progress_cb(if cursor_track_input.is_some() {
                0.08 + raw * 0.92
            } else {
                raw
            });
        }
    }
    let status = child.wait().map_err(|e| format!("等待导出进程失败：{e}"))?;
    let log = log_thread.join().unwrap_or_default();
    if status.success() {
        Ok(output.to_string_lossy().into_owned())
    } else {
        let tail: String = log
            .chars()
            .rev()
            .take(1600)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        Err(format!("FFmpeg 导出失败：\n{tail}"))
    }
}
