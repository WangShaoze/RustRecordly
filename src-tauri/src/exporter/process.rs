use super::cursor::CursorTrack;
use super::filters::FilterGraph;
use super::plan::ExportPlan;
use super::ExportControl;
use crate::process::no_window;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

pub(super) fn base_command(ffmpeg: &Path) -> Command {
    let mut command = Command::new(ffmpeg);
    command
        .arg("-y")
        .arg("-hide_banner")
        .arg("-nostdin")
        .arg("-loglevel")
        .arg("warning");
    command
}

pub(super) fn configure_output(command: &mut Command, plan: &ExportPlan<'_>, graph: &FilterGraph) {
    // 屏幕、摄像头、遮罩等独立分支并行处理，避免滤镜链默认单线程拖慢导出
    let filter_threads = std::thread::available_parallelism()
        .map(|count| count.get().min(8))
        .unwrap_or(4);
    command
        .arg("-filter_complex_threads")
        .arg(filter_threads.to_string())
        .arg("-filter_complex")
        .arg(graph.filters.join(";"))
        .arg("-map")
        .arg(&graph.composed);
    if plan.canvas.is_gif {
        command.arg("-loop").arg("0");
    } else {
        append_mp4_output(command, &graph.audio_label, &plan.canvas.encoder);
    }
    command
        .arg("-progress")
        .arg("pipe:1")
        .arg("-shortest")
        .arg(&plan.output_temp)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(command);
}

fn append_mp4_output(command: &mut Command, audio_label: &str, encoder: &str) {
    let (preset, crf) = super::encoding_profile(encoder);
    command
        .arg("-map")
        .arg(audio_label)
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg(preset)
        .arg("-crf")
        .arg(crf.to_string())
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("128k")
        .arg("-movflags")
        .arg("+faststart");
}

pub(super) fn execute_export(
    mut command: Command,
    plan: &ExportPlan<'_>,
    cursor_track: &CursorTrack,
    progress_cb: &dyn Fn(f32),
    control: &ExportControl,
) -> Result<String, String> {
    // 清掉上一次中断可能残留的临时文件
    let _ = std::fs::remove_file(&plan.output_temp);
    // 取消可能发生在“检查取消标记”与真正启动进程之间，这里再兜一次
    if control.cancel.load(Ordering::SeqCst) {
        return Err("导出已取消".to_owned());
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("无法启动 FFmpeg 导出：{e}"))?;
    control.pid.store(child.id(), Ordering::SeqCst);
    if control.cancel.load(Ordering::SeqCst) {
        crate::process::kill_process(child.id());
    }
    let stdout = child.stdout.take().ok_or("无法读取导出进度")?;
    let stderr = child.stderr.take().ok_or("无法读取导出日志")?;
    let log_thread = std::thread::spawn(move || {
        let mut log = String::new();
        let mut reader = stderr;
        let _ = reader.read_to_string(&mut log);
        log
    });
    read_progress(
        stdout,
        plan.canvas.total,
        cursor_track.input.is_some(),
        progress_cb,
    );
    let status = child.wait().map_err(|e| format!("等待导出进程失败：{e}"))?;
    control.pid.store(0, Ordering::SeqCst);
    let log = log_thread.join().unwrap_or_default();
    if control.cancel.load(Ordering::SeqCst) {
        // 取消后不留下无法播放的半成品文件
        let _ = std::fs::remove_file(&plan.output_temp);
        return Err("导出已取消".to_owned());
    }
    if !status.success() {
        let _ = std::fs::remove_file(&plan.output_temp);
        return Err(format!("FFmpeg 导出失败：\n{}", log_tail(&log)));
    }
    // 只有完整编码成功才替换目标文件，异常退出不会留下损坏的成片
    let _ = std::fs::remove_file(&plan.output);
    std::fs::rename(&plan.output_temp, &plan.output)
        .map_err(|error| format!("导出完成但无法替换目标文件：{error}"))?;
    Ok(plan.output.to_string_lossy().into_owned())
}

fn read_progress(
    stdout: std::process::ChildStdout,
    total: f64,
    has_cursor: bool,
    progress_cb: &dyn Fn(f32),
) {
    let reader = BufReader::new(stdout);
    for line in reader.lines().map_while(Result::ok) {
        let Some(value) = progress_value(&line) else {
            continue;
        };
        let seconds = parse_out_time(value);
        let raw = (seconds / total).clamp(0.0, 1.0) as f32;
        progress_cb(if has_cursor { 0.08 + raw * 0.92 } else { raw });
    }
}

fn progress_value(line: &str) -> Option<&str> {
    line.strip_prefix("out_time_us=")
        .or_else(|| line.strip_prefix("out_time_ms="))
        .or_else(|| line.strip_prefix("out_time="))
}

fn parse_out_time(value: &str) -> f64 {
    if !value.contains(':') {
        return value.parse::<f64>().unwrap_or(0.0) / 1_000_000.0;
    }
    let parts: Vec<&str> = value.split(':').collect();
    parts[0].parse::<f64>().unwrap_or(0.0) * 3600.0
        + parts[1].parse::<f64>().unwrap_or(0.0) * 60.0
        + parts[2].parse::<f64>().unwrap_or(0.0)
}

fn log_tail(log: &str) -> String {
    log.chars()
        .rev()
        .take(1600)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}
