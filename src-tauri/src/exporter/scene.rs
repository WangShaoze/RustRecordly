use super::plan::Canvas;
use super::ExportSettings;
use crate::process::no_window;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 背景、阴影和圆角在整个导出期间都不变，预先渲染成两张 PNG：
/// background 是不透明场景底图，corners 只含四角需要盖回背景的像素。
pub(super) struct SceneAssets {
    pub(super) background: PathBuf,
    pub(super) corners: Option<PathBuf>,
}

impl Drop for SceneAssets {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.background);
        if let Some(path) = &self.corners {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(super) fn prepare_scene(
    ffmpeg: &Path,
    canvas: &Canvas,
    settings: &ExportSettings,
    round_mask: Option<&Path>,
) -> Option<SceneAssets> {
    let id = format!(
        "{}-{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt()?
    );
    let dir = crate::paths::cache_dir();
    let background = dir.join(format!("scene-background-{id}.png"));
    if !render_background(ffmpeg, canvas, settings, round_mask, &background) {
        return None;
    }
    let corners = match round_mask {
        Some(mask) => {
            let path = dir.join(format!("scene-corners-{id}.png"));
            if !render_corners(ffmpeg, canvas, &background, mask, &path) {
                let _ = std::fs::remove_file(&background);
                return None;
            }
            Some(path)
        }
        None => None,
    };
    Some(SceneAssets {
        background,
        corners,
    })
}

fn render_background(
    ffmpeg: &Path,
    canvas: &Canvas,
    settings: &ExportSettings,
    round_mask: Option<&Path>,
    output: &Path,
) -> bool {
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-hide_banner", "-loglevel", "error"]);
    let mut filters = Vec::new();
    if let Some(image) = settings.background_image.as_ref() {
        command.arg("-i").arg(image);
        filters.push(format!(
            "[0:v]scale={}:{}:force_original_aspect_ratio=increase:flags=bicubic,crop={}:{}:{},format=rgba[base]",
            canvas.width, canvas.height, canvas.width, canvas.height, "0:0"
        ));
    } else {
        command.arg("-f").arg("lavfi").arg("-i").arg(format!(
            "color=c={}:s={}x{}:d=1",
            canvas.background, canvas.width, canvas.height
        ));
        filters.push("[0:v]format=rgba[base]".to_owned());
    }
    if settings.shadow {
        append_shadow_filters(&mut command, &mut filters, canvas, round_mask);
    }
    let label = if settings.shadow { "[scene]" } else { "[base]" };
    command
        .arg("-filter_complex")
        .arg(filters.join(";"))
        .arg("-map")
        .arg(label)
        .arg("-frames:v")
        .arg("1")
        .arg(output);
    run_png_render(&mut command, output)
}

fn append_shadow_filters(
    command: &mut Command,
    filters: &mut Vec<String>,
    canvas: &Canvas,
    round_mask: Option<&Path>,
) {
    if let Some(mask) = round_mask {
        command.arg("-i").arg(mask);
        filters.push("[1:v]format=rgba,alphaextract,gblur=sigma=14[shape]".to_owned());
    } else {
        filters.push(format!(
            "color=c=white:s={}x{}:d=1,format=rgba,alphaextract,gblur=sigma=14[shape]",
            canvas.inner_width, canvas.inner_height
        ));
    }
    filters.push(format!(
        "color=c=black@0.45:s={}x{}:d=1,format=rgba[shadowrgb]",
        canvas.inner_width, canvas.inner_height
    ));
    filters.push("[shadowrgb][shape]alphamerge[shadow]".to_owned());
    filters.push(format!(
        "[base][shadow]overlay={}:{}:shortest=1[scene]",
        canvas.pad_x + 10,
        canvas.pad_y + 14
    ));
}

fn render_corners(
    ffmpeg: &Path,
    canvas: &Canvas,
    background: &Path,
    mask: &Path,
    output: &Path,
) -> bool {
    // 反相圆角 alpha 只保留四个角；alphamerge 使用灰度图，所以要先 alphaextract。
    let filter = format!(
        "[1:v]format=rgba,negate=components=a,alphaextract,pad={}:{}:{}:{}:color=black@0[mask];\
[0:v][mask]alphamerge,format=rgba[out]",
        canvas.width, canvas.height, canvas.pad_x, canvas.pad_y
    );
    let mut command = Command::new(ffmpeg);
    command
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .arg("-i")
        .arg(background)
        .arg("-i")
        .arg(mask)
        .arg("-filter_complex")
        .arg(filter)
        .arg("-map")
        .arg("[out]")
        .arg("-frames:v")
        .arg("1")
        .arg(output);
    run_png_render(&mut command, output)
}

fn run_png_render(command: &mut Command, output: &Path) -> bool {
    no_window(command);
    command
        .status()
        .map(|status| status.success() && output.is_file())
        .unwrap_or(false)
}
