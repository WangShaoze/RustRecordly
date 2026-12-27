use super::args::{audio_args, camera_args, ffmpeg_args};
use super::{CameraOverlay, RecordConfig};
use crate::paths::cache_dir;
use crate::process::{boot_log, drain_stream, last_error_line, no_window};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

pub(super) struct Recorder {
    child: Child,
    pub(super) path: PathBuf,
    /// FFmpeg 的 stderr（后台线程持续读取），用于把真实失败原因透出到界面
    stderr: Arc<Mutex<String>>,
    /// 摄像头录制进程的预览帧读取线程（stdout 关闭后自行退出）
    reader: Option<std::thread::JoinHandle<()>>,
    /// 首帧实际落盘时间，用于多轨音视频对齐
    started_at: SystemTime,
}

/// 独立音频录制进程
pub(super) struct AudioRecorder {
    child: Child,
    path: PathBuf,
    stderr: Arc<Mutex<String>>,
    started_at: SystemTime,
}

impl AudioRecorder {
    pub(super) fn start(ffmpeg: &Path, device: &str, output: &Path) -> Result<Self, String> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let args = audio_args(device, output);
        boot_log(&format!(
            "audio ffmpeg cmd: {} {}",
            ffmpeg.display(),
            args.join(" ")
        ));
        let mut cmd = Command::new(ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        no_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法启动音频采集进程：{e}"))?;
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(stream) = child.stderr.take() {
            let sink = Arc::clone(&stderr);
            std::thread::spawn(move || drain_stream(stream, sink));
        }
        let started_at = wait_until_alive(&mut child, &stderr, output)?;
        Ok(Self {
            child,
            path: output.to_path_buf(),
            stderr,
            started_at,
        })
    }

    pub(super) fn started_at(&self) -> SystemTime {
        self.started_at
    }

    /// 优雅停止（写 q 让 aac/m4a 写完索引），返回音频文件路径
    pub(super) fn stop(mut self) -> PathBuf {
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = writeln!(stdin, "q");
            let _ = stdin.flush();
        }
        for _ in 0..250 {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let err = self.stderr.lock().unwrap().clone();
        if !err.trim().is_empty() {
            boot_log(&format!("audio ffmpeg stderr:\n{err}"));
        }
        self.path
    }
}

fn wait_until_alive(
    child: &mut Child,
    stderr: &Arc<Mutex<String>>,
    output: &Path,
) -> Result<SystemTime, String> {
    // 设备被占用 / 不存在时 ffmpeg 会很快退出，这里等一下把真实原因带出来
    for _ in 0..10 {
        match child.try_wait() {
            Ok(Some(status)) => {
                let err = stderr.lock().unwrap().clone();
                return Err(format!(
                    "音频采集启动失败（{status}）：{}",
                    last_error_line(&err)
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(60)),
            Err(e) => return Err(format!("等待音频采集进程失败：{e}")),
        }
    }
    // 音频真正开始写数据的时间，是它与屏幕轨对齐的基准
    for _ in 0..25 {
        if std::fs::metadata(output)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            return Ok(SystemTime::now());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    Ok(SystemTime::now())
}

/// ffmpeg 子进程的启动方式。
/// Windows 上偶发秒退且 stderr 为空时，逐级更换进程创建方式。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LaunchMode {
    /// 默认：stdin 给管道（用于结束时写 q 优雅收尾）+ stdout 丢弃 + 不弹黑窗
    Default,
    /// 放弃 CREATE_NO_WINDOW：换一种进程创建方式（会弹出控制台窗口，仅作兜底）
    AllowConsole,
    /// 用缓存目录里的 ffmpeg 副本运行：绕开原始 exe 被占用/被扫描的问题
    Copied,
}

impl LaunchMode {
    fn label(&self) -> &'static str {
        match self {
            LaunchMode::Default => "默认",
            LaunchMode::AllowConsole => "允许控制台",
            LaunchMode::Copied => "副本运行",
        }
    }
}

/// 把 ffmpeg.exe 复制一份到缓存目录，用于「副本运行」策略。
/// 复制的是同一个文件，但 inode/文件锁/杀软缓存的路径都变了，
/// 有机会绕开「exe 正被占用导致创建进程被拒」这类问题。
fn copy_ffmpeg(ffmpeg: &Path) -> Result<PathBuf, String> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let target = dir.join("ffmpeg-run.exe");
    std::fs::copy(ffmpeg, &target).map_err(|e| format!("复制 FFmpeg 失败：{e}"))?;
    Ok(target)
}

struct LaunchRequest<'a> {
    ffmpeg: &'a Path,
    output: &'a Path,
    args: &'a [String],
    cmdline: &'a str,
    mode: LaunchMode,
    preview_pipe: bool,
}

struct LaunchContext<'a> {
    output: &'a Path,
    base_args: &'a [String],
    cmdline: &'a str,
    preview_pipe: bool,
}

#[derive(Default)]
struct LaunchProgress {
    last_err: String,
    tried: Vec<String>,
}

impl Recorder {
    /// 启动一次录制子进程（不做重试）。
    /// 有 ffmpeg 错误输出时不再重试；零输出秒退由上层更换启动方式。
    fn start_once(request: LaunchRequest<'_>) -> Result<Self, String> {
        let mut cmd = configure_launch_command(&request);
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "无法启动 FFmpeg 录制：{e}（kind={:?}, os_error={:?}）",
                e.kind(),
                e.raw_os_error()
            )
        })?;
        // 预览帧必须立刻开始读：stdout 管道写满会把 ffmpeg 的输出线程堵死
        let reader = if request.preview_pipe {
            child.stdout.take().and_then(crate::bar::spawn_camera_pipe)
        } else {
            None
        };
        let stderr = Arc::new(Mutex::new(String::new()));
        let stderr_thread = spawn_stderr_reader(&mut child, &stderr);
        let started_at = wait_for_first_frame(&mut child, &request, &stderr, stderr_thread)?;
        Ok(Self {
            child,
            path: request.output.to_path_buf(),
            stderr,
            reader,
            started_at,
        })
    }

    pub(super) fn started_at(&self) -> SystemTime {
        self.started_at
    }

    pub(super) fn start(ffmpeg: &Path, output: &Path, cfg: &RecordConfig) -> Result<Self, String> {
        Self::start_with_args(ffmpeg, output, ffmpeg_args(cfg, output), false)
    }

    pub(super) fn start_camera(
        ffmpeg: &Path,
        output: &Path,
        camera: &CameraOverlay,
        crf: u32,
    ) -> Result<Self, String> {
        Self::start_with_args(ffmpeg, output, camera_args(camera, crf, output), true)
    }

    /// 启动失败时按「默认 → 允许控制台 → 副本运行」逐级降级。
    /// 每种方式最多重试 2 次，只有零输出秒退视为可重试错误。
    fn start_with_args(
        ffmpeg: &Path,
        output: &Path,
        base_args: Vec<String>,
        preview_pipe: bool,
    ) -> Result<Self, String> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let cmdline = format!("{} {}", ffmpeg.display(), base_args.join(" "));
        let context = LaunchContext {
            output,
            base_args: &base_args,
            cmdline: &cmdline,
            preview_pipe,
        };
        let mut progress = LaunchProgress::default();
        for mode in [
            LaunchMode::Default,
            LaunchMode::AllowConsole,
            LaunchMode::Copied,
        ] {
            match try_launch_mode(ffmpeg, &context, mode, &mut progress)? {
                Some(recorder) => return Ok(recorder),
                None => continue,
            }
        }
        Err(format!(
            "{}\n（已尝试：{}）",
            progress.last_err,
            progress.tried.join("、")
        ))
    }

    pub(super) fn stop(mut self) -> Result<PathBuf, String> {
        // 先发 q 让 ffmpeg 优雅退出（写完 MP4 的 moov 索引）
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = writeln!(stdin, "q");
            let _ = stdin.flush();
        }
        // 最多等 10 秒；20ms 轮询以减少停止操作的体感延迟
        let started = Instant::now();
        for _ in 0..500 {
            match self.child.try_wait() {
                Ok(Some(status)) => return self.finish_exit(status, started),
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(format!("等待录制进程结束失败：{e}")),
            }
        }
        self.force_stop()
    }

    fn finish_exit(mut self, status: ExitStatus, started: Instant) -> Result<PathBuf, String> {
        let err = self.stderr.lock().unwrap().clone();
        if !err.trim().is_empty() {
            boot_log(&format!("ffmpeg stderr on exit:\n{err}"));
        }
        boot_log(&format!(
            "ffmpeg stopped in {}ms, status={status}",
            started.elapsed().as_millis()
        ));
        self.join_reader();
        if status.success() {
            Ok(self.path)
        } else {
            Err(format!(
                "FFmpeg 录制进程异常退出（{}）：{}",
                status,
                last_error_line(&err)
            ))
        }
    }

    fn force_stop(mut self) -> Result<PathBuf, String> {
        let pid = self.child.id();
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let _ = self.child.wait();
        self.join_reader();
        // 超时强制结束后仍返回已写入的分段，交由最终 concat 尽量保住录制内容。
        eprintln!("[record] ffmpeg stop timeout, pid={pid}, segment may be incomplete");
        Ok(self.path)
    }

    fn join_reader(&mut self) {
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn configure_launch_command(request: &LaunchRequest<'_>) -> Command {
    let mut cmd = Command::new(request.ffmpeg);
    cmd.args(request.args)
        .stdin(Stdio::piped())
        .stdout(if request.preview_pipe {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());
    if request.mode != LaunchMode::AllowConsole {
        no_window(&mut cmd);
    }
    cmd
}

fn spawn_stderr_reader(
    child: &mut Child,
    stderr: &Arc<Mutex<String>>,
) -> Option<std::thread::JoinHandle<()>> {
    child.stderr.take().map(|stream| {
        let sink = Arc::clone(stderr);
        std::thread::spawn(move || drain_stream(stream, sink))
    })
}

fn wait_for_first_frame(
    child: &mut Child,
    request: &LaunchRequest<'_>,
    stderr: &Arc<Mutex<String>>,
    mut stderr_thread: Option<std::thread::JoinHandle<()>>,
) -> Result<SystemTime, String> {
    // 高分辨率下写第一帧可能要 1.5s，轮询输出文件而不是固定时间点误杀。
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if std::fs::metadata(request.output)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
        {
            return Ok(SystemTime::now());
        }
        if let Ok(Some(status)) = child.try_wait() {
            if let Some(thread) = stderr_thread.take() {
                let _ = thread.join();
            }
            return Err(early_exit_error(request, status, stderr));
        }
        if Instant::now() >= deadline {
            return Err(first_frame_timeout_error(child, request, stderr));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn early_exit_error(
    request: &LaunchRequest<'_>,
    status: ExitStatus,
    stderr: &Arc<Mutex<String>>,
) -> String {
    let err = stderr.lock().unwrap().clone();
    let raw_code = status.code();
    boot_log(&format!(
        "ffmpeg exited early (mode={}), status={status}, code={raw_code:?}, stderr=\n{err}",
        request.mode.label()
    ));
    let _ = std::fs::remove_file(request.output);
    let detail = last_error_line(&err);
    if detail == "无输出" {
        return format!(
            "TRANSIENT:FFmpeg 启动失败（{status}，启动方式：{}）：ffmpeg 未输出任何错误信息。\
             常见原因：已有另一个录屏进程占用屏幕采集设备，或安全软件正在扫描程序文件。\n命令：{}",
            request.mode.label(),
            request.cmdline
        );
    }
    format!("FFmpeg 启动失败（{status}）：{detail}")
}

fn first_frame_timeout_error(
    child: &mut Child,
    request: &LaunchRequest<'_>,
    stderr: &Arc<Mutex<String>>,
) -> String {
    let err = stderr.lock().unwrap().clone();
    let detail = last_error_line(&err);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(request.output);
    boot_log(&format!("ffmpeg wrote no data, stderr=\n{err}"));
    format!(
        "FFmpeg 未写出任何画面数据：{detail}（输出目录：{}）",
        request.output.parent().unwrap_or(request.output).display()
    )
}

fn try_launch_mode(
    ffmpeg: &Path,
    context: &LaunchContext<'_>,
    mode: LaunchMode,
    progress: &mut LaunchProgress,
) -> Result<Option<Recorder>, String> {
    for attempt in 1..=2u32 {
        let Some(exe) = launch_executable(ffmpeg, mode) else {
            break;
        };
        boot_log(&format!(
            "ffmpeg cmd (mode={}, attempt {attempt}/2): {} {}",
            mode.label(),
            exe.display(),
            context.base_args.join(" ")
        ));
        let request = LaunchRequest {
            ffmpeg: &exe,
            output: context.output,
            args: context.base_args,
            cmdline: context.cmdline,
            mode,
            preview_pipe: context.preview_pipe,
        };
        match Recorder::start_once(request) {
            Ok(recorder) => return Ok(Some(recorder)),
            Err(error) => record_launch_failure(error, mode, attempt, progress)?,
        }
    }
    Ok(None)
}

fn launch_executable(ffmpeg: &Path, mode: LaunchMode) -> Option<PathBuf> {
    if mode != LaunchMode::Copied {
        return Some(ffmpeg.to_path_buf());
    }
    match copy_ffmpeg(ffmpeg) {
        Ok(path) => Some(path),
        Err(error) => {
            boot_log(&format!("copy ffmpeg failed: {error}"));
            None
        }
    }
}

fn record_launch_failure(
    error: String,
    mode: LaunchMode,
    attempt: u32,
    progress: &mut LaunchProgress,
) -> Result<(), String> {
    let transient = error.starts_with("TRANSIENT:");
    let message = error
        .strip_prefix("TRANSIENT:")
        .unwrap_or(&error)
        .to_owned();
    boot_log(&format!(
        "ffmpeg start failed (mode={}, transient={transient}): {message}",
        mode.label()
    ));
    if !transient {
        return Err(message);
    }
    progress.last_err = message;
    progress.tried.push(format!("{}×{}", mode.label(), attempt));
    // 退避后再试：杀软扫描 / 配额释放都需要一点时间
    let backoff = if attempt == 1 { 600 } else { 1800 };
    std::thread::sleep(Duration::from_millis(backoff));
    Ok(())
}
