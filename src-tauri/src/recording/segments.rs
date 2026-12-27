use super::{camera_meta_path, camera_output_path, CameraOverlay};
use crate::paths::cache_dir;
use crate::process::{boot_log, last_error_line, no_window};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::SystemTime;

/// 各采集进程启动有先后，文件却都从 0 开始，必须按首帧落盘时间对齐。
/// 返回值 >0 表示该轨比屏幕晚开始，<0 表示比屏幕早开始。
fn track_offset(track: SystemTime, screen: SystemTime) -> f64 {
    match track.duration_since(screen) {
        Ok(delta) => delta.as_secs_f64(),
        Err(error) => -error.duration().as_secs_f64(),
    }
}

fn timing_at(starts: &[SystemTime], index: usize) -> SystemTime {
    starts.get(index).copied().unwrap_or(SystemTime::UNIX_EPOCH)
}

fn aligned_segment_path(segment: &Path, kind: &str) -> PathBuf {
    let name = segment
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("segment");
    cache_dir().join(format!("aligned-{kind}-{}-{name}", std::process::id()))
}

/// 音频比屏幕早开始时裁掉头部，晚开始时前面补静音。
pub(super) fn align_audio_segments(
    ffmpeg: &Path,
    segments: &[PathBuf],
    starts: &[SystemTime],
    screen_starts: &[SystemTime],
) -> Vec<PathBuf> {
    segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            let offset = track_offset(timing_at(starts, index), timing_at(screen_starts, index));
            align_audio_segment(ffmpeg, segment, offset)
        })
        .collect()
}

fn align_audio_segment(ffmpeg: &Path, segment: &Path, offset: f64) -> PathBuf {
    if offset.abs() < 0.08 {
        return segment.to_path_buf();
    }
    boot_log(&format!(
        "align audio {} offset={offset:.3}s",
        segment.display()
    ));
    let output = aligned_segment_path(segment, "audio");
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    if offset < 0.0 {
        cmd.arg("-ss").arg(format!("{:.3}", -offset));
    }
    cmd.arg("-i").arg(segment);
    if offset > 0.0 {
        cmd.arg("-af")
            .arg(format!("adelay={}ms:all=1", (offset * 1000.0).round()));
    }
    cmd.args(["-vn", "-c:a", "aac", "-b:a", "128k", "-ar", "48000"])
        .arg(&output)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut cmd);
    match cmd.status() {
        Ok(status) if status.success() && output.is_file() => output,
        _ => segment.to_path_buf(),
    }
}

/// 摄像头轨同样按首帧时间对齐；早开始裁头，晚开始补首帧。
pub(super) fn align_camera_segments(
    ffmpeg: &Path,
    segments: &[PathBuf],
    starts: &[SystemTime],
    screen_starts: &[SystemTime],
) -> Vec<PathBuf> {
    segments
        .iter()
        .enumerate()
        .map(|(index, segment)| {
            let offset = track_offset(timing_at(starts, index), timing_at(screen_starts, index));
            align_camera_segment(ffmpeg, segment, offset)
        })
        .collect()
}

fn align_camera_segment(ffmpeg: &Path, segment: &Path, offset: f64) -> PathBuf {
    if offset.abs() < 0.08 {
        return segment.to_path_buf();
    }
    boot_log(&format!(
        "align camera {} offset={offset:.3}s",
        segment.display()
    ));
    let output = aligned_segment_path(segment, "camera");
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    if offset < 0.0 {
        cmd.arg("-ss").arg(format!("{:.3}", -offset));
    }
    cmd.arg("-i").arg(segment);
    if offset > 0.0 {
        cmd.arg("-vf")
            .arg(format!("tpad=start_mode=clone:start_duration={offset:.3}"));
    }
    cmd.args([
        "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20",
    ])
    .args(["-pix_fmt", "yuv420p"])
    .arg(&output)
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    no_window(&mut cmd);
    match cmd.status() {
        Ok(status) if status.success() && output.is_file() => output,
        _ => segment.to_path_buf(),
    }
}

/// 由「最终文件路径」派生的分段路径：dir/mic.m4a → dir/mic-part1.m4a
pub(super) fn media_segment_path(final_path: &Path, index: usize) -> PathBuf {
    let stem = final_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording");
    let ext = final_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let parent = final_path.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}-part{index}.{ext}"))
}

pub(super) fn segment_path(output: &Path, index: usize) -> PathBuf {
    media_segment_path(output, index)
}

pub(super) fn camera_segment_path(output: &Path, index: usize) -> PathBuf {
    media_segment_path(&camera_output_path(output), index)
}

enum TrackKind {
    Video,
    Audio,
}

/// 视频轨收尾：单段直接改名，多段按 concat 拼接
pub(super) fn finalize_video_track(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
) -> Result<(), String> {
    finalize_track(ffmpeg, segments, output, TrackKind::Video)
}

/// 音频轨收尾：单段直接改名，多段重编码拼接（aac 流拷贝偶发不兼容）
pub(super) fn finalize_audio_track(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
) -> Result<(), String> {
    finalize_track(ffmpeg, segments, output, TrackKind::Audio)
}

fn finalize_track(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
    kind: TrackKind,
) -> Result<(), String> {
    if segments.is_empty() {
        return Err("没有可收尾的录制分段".to_owned());
    }
    if segments.len() == 1 {
        return move_single_segment(&segments[0], output, "保存录制文件失败");
    }
    match kind {
        TrackKind::Video => concat_segments(ffmpeg, segments, output),
        TrackKind::Audio => concat_audio(ffmpeg, segments, output),
    }
}

fn move_single_segment(segment: &Path, output: &Path, context: &str) -> Result<(), String> {
    if segment == output {
        return Ok(());
    }
    if output.exists() {
        let _ = std::fs::remove_file(output);
    }
    std::fs::rename(segment, output).map_err(|e| format!("{context}：{e}"))
}

fn concat_segments(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    if segments.is_empty() {
        return Err("没有可拼接的录制分段".to_owned());
    }
    let list_file = write_concat_list(segments, "concat", "写入拼接清单失败")?;
    let copied = run_concat(ffmpeg, &list_file, output, ConcatEncoding::Copy)
        .map(|out| out.status.success())
        .unwrap_or(false);
    if copied {
        let _ = std::fs::remove_file(&list_file);
        return Ok(());
    }

    // 分段编码参数偶有差异时，退回重新编码拼接，避免暂停后无法成片。
    let result = run_concat(ffmpeg, &list_file, output, ConcatEncoding::Video)
        .map_err(|e| format!("拼接录制分段失败：{e}"))?;
    let _ = std::fs::remove_file(&list_file);
    concat_result(result, "拼接录制分段失败")
}

/// 音频分段拼接（m4a）：统一重编码为 aac，避免分段元数据差异导致流拷贝失败
fn concat_audio(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    let list_file = write_concat_list(segments, "concat_audio", "写入音频拼接清单失败")?;
    let result = run_concat(ffmpeg, &list_file, output, ConcatEncoding::Audio)
        .map_err(|e| format!("拼接音频分段失败：{e}"))?;
    let _ = std::fs::remove_file(&list_file);
    concat_result(result, "拼接音频分段失败")
}

fn write_concat_list(
    segments: &[PathBuf],
    prefix: &str,
    error_context: &str,
) -> Result<PathBuf, String> {
    let list_file = cache_dir().join(format!(
        "{prefix}_{}_{}.txt",
        std::process::id(),
        chrono::Local::now().format("%Y%m%d%H%M%S%f")
    ));
    let mut list = String::new();
    for path in segments {
        let escaped = path
            .to_string_lossy()
            .replace('\\', "/")
            .replace("'", "\\'");
        list.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&list_file, list).map_err(|e| format!("{error_context}：{e}"))?;
    Ok(list_file)
}

enum ConcatEncoding {
    Copy,
    Video,
    Audio,
}

fn run_concat(
    ffmpeg: &Path,
    list_file: &Path,
    output: &Path,
    encoding: ConcatEncoding,
) -> std::io::Result<Output> {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("concat")
        .arg("-safe")
        .arg("0")
        .arg("-i")
        .arg(list_file);
    append_concat_encoding(&mut cmd, encoding);
    cmd.arg("-movflags")
        .arg("+faststart")
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    cmd.output()
}

fn append_concat_encoding(cmd: &mut Command, encoding: ConcatEncoding) {
    match encoding {
        ConcatEncoding::Copy => {
            cmd.arg("-c").arg("copy");
        }
        ConcatEncoding::Video => {
            cmd.arg("-c:v")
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
                .arg("128k");
        }
        ConcatEncoding::Audio => {
            cmd.arg("-vn")
                .arg("-c:a")
                .arg("aac")
                .arg("-b:a")
                .arg("128k")
                .arg("-ar")
                .arg("48000");
        }
    }
}

fn concat_result(output: Output, context: &str) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{context}：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub(super) fn finalize_camera_track(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
    camera: &CameraOverlay,
) -> Result<PathBuf, String> {
    if segments.is_empty() {
        return Err("摄像头已开启，但没有生成任何摄像头分段".to_owned());
    }
    let camera_output = camera_output_path(output);
    if segments.len() == 1 {
        move_single_segment(&segments[0], &camera_output, "保存摄像头视频失败")?;
    } else {
        concat_segments(ffmpeg, segments, &camera_output)?;
        remove_paths(segments);
    }
    validate_camera_output(ffmpeg, &camera_output)?;
    write_camera_meta(output, camera)?;
    Ok(camera_output)
}

fn validate_camera_output(ffmpeg: &Path, camera_output: &Path) -> Result<(), String> {
    // 不只检查进程退出码：必须能真实解出至少一帧，避免静默生成无摄像头成片。
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(camera_output)
        .args(["-map", "0:v:0", "-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let valid = cmd
        .output()
        .map_err(|e| format!("校验摄像头视频失败：{e}"))?;
    let valid_size = std::fs::metadata(camera_output)
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    if valid.status.success() && valid_size {
        return Ok(());
    }
    let _ = std::fs::remove_file(camera_output);
    Err(format!(
        "摄像头录制没有产生有效画面：{}",
        last_error_line(&String::from_utf8_lossy(&valid.stderr))
    ))
}

fn write_camera_meta(output: &Path, camera: &CameraOverlay) -> Result<(), String> {
    let meta = serde_json::json!({
        "position": camera.position,
        "shape": camera.shape,
        "scale": camera.scale,
    });
    let data =
        serde_json::to_vec_pretty(&meta).map_err(|e| format!("序列化摄像头位置失败：{e}"))?;
    std::fs::write(camera_meta_path(output), data).map_err(|e| format!("保存摄像头位置失败：{e}"))
}

pub(super) fn remove_paths(paths: &[PathBuf]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}
