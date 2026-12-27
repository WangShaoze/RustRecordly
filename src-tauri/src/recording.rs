use crate::cursor;
use crate::paths::cache_dir;
use crate::process::{boot_log, drain_stream, last_error_line, no_window};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------- 录制器 ----------
#[derive(Clone)]
pub(crate) enum RecordMode {
    /// 指定屏幕/区域（坐标为虚拟桌面中的物理像素）
    Screen { x: i32, y: i32, w: u32, h: u32 },
    /// 单个窗口（gdigrab hwnd）；w/h 为窗口客户区尺寸
    Window { hwnd: isize, w: u32, h: u32 },
}

/// 摄像头画中画：独立录制视频轨，预览和导出时再叠加到屏幕画面
#[derive(Clone)]
pub(crate) struct CameraOverlay {
    pub(crate) device: String,
    /// topLeft / topCenter / topRight / middleLeft / middleCenter / middleRight / bottomLeft / bottomCenter / bottomRight
    pub(crate) position: String,
    /// round / rect / circle
    pub(crate) shape: String,
    /// 相对默认画中画高度的缩放比例
    pub(crate) scale: f32,
}

#[derive(Clone)]
pub(crate) struct RecordConfig {
    pub(crate) mode: RecordMode,
    /// 捕获区域左上角在虚拟桌面中的物理像素坐标（用于把 GetCursorPos 归一化到画面 0..1）
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
    /// DXGI 输出索引（0 = 主显示器）；ddagrab 的 offset_x/y 相对该显示器左上角
    pub(crate) output_idx: usize,
    pub(crate) fps: u32,
    pub(crate) mic_device: Option<String>,
    /// 系统声音回环设备（立体声混音 / What U Hear 等 dshow 音频设备）
    pub(crate) system_audio_device: Option<String>,
    /// 摄像头画中画（可选）
    pub(crate) camera: Option<CameraOverlay>,
    pub(crate) crf: u32,
}

struct Recorder {
    child: Child,
    path: PathBuf,
    /// FFmpeg 的 stderr（后台线程持续读取），用于把真实失败原因透出到界面
    stderr: Arc<Mutex<String>>,
    /// 摄像头录制进程的预览帧读取线程（stdout 关闭后自行退出）
    reader: Option<std::thread::JoinHandle<()>>,
}

/// 一条独立音频轨（麦克风 / 系统声音）：独立进程、独立文件、独立分段。
/// 项目里保留为独立素材，编辑器可分别调音量/静音/裁剪。
struct AudioTrack {
    /// mic / system
    kind: &'static str,
    device: String,
    /// 最终文件，如 dir/mic.m4a
    path: PathBuf,
    segments: Vec<PathBuf>,
    active: Option<AudioRecorder>,
}

/// 一次录制会话：暂停时把当前分段收尾，恢复时新开分段，最终 stop 时按原版思路拼接。
pub(crate) struct RecordingSession {
    active: Option<Recorder>,
    /// 独立摄像头进程，与屏幕分段同步暂停、恢复和收尾
    camera_active: Option<Recorder>,
    /// 独立音频轨（麦克风 / 系统声音）
    audio_tracks: Vec<AudioTrack>,
    segments: Vec<PathBuf>,
    camera_segments: Vec<PathBuf>,
    clock: cursor::SessionClock,
    sampler: Option<cursor::SamplerHandle>,
    cfg: RecordConfig,
    /// 屏幕轨最终文件（dir/screen.mp4）
    output: PathBuf,
}

/// 拼出 ffmpeg 的完整参数列表。
/// 单独抽出来是为了让「录制自检」和真实录制走完全同一条命令路径，
/// 避免自检通过、实际录制失败这种两套逻辑对不上的情况。
pub(crate) fn ffmpeg_args(cfg: &RecordConfig, output: &Path) -> Vec<String> {
    let (x, y, w, h) = match &cfg.mode {
        RecordMode::Screen { x, y, w, h } => (*x, *y, *w, *h),
        RecordMode::Window { w, h, .. } => (0, 0, *w, *h),
    };
    // 屏幕采集走 Desktop Duplication (ddagrab)：gdigrab 走 GDI BitBlt，被
    // SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除的悬浮录制条会在画面里
    // 留下纯黑矩形；ddagrab 能真正把该窗口从画面中剔除。
    // 单窗口采集只能用 gdigrab（ddagrab 无法按窗口裁切）。
    let window_hwnd = match &cfg.mode {
        RecordMode::Window { hwnd, .. } => Some(*hwnd),
        _ => None,
    };
    // 屏幕是硬件帧需要 hwdownload；窗口是软件帧直接转 bgra
    let base_filter = if window_hwnd.is_some() {
        "format=bgra"
    } else {
        "hwdownload,format=bgra"
    };
    let mut args: Vec<String> = vec![
        "-y".into(),
        "-hide_banner".into(),
        // warning 级别：能拿到真正的告警/错误上下文，又不会刷屏逐帧统计
        "-loglevel".into(),
        "warning".into(),
        "-init_hw_device".into(),
        "d3d11va=hw".into(),
        "-filter_hw_device".into(),
        "hw".into(),
    ];

    // 摄像头由独立进程录制，屏幕轨只包含纯屏幕画面，后续 zoom 不会放大摄像头。
    // 画面采集：屏幕（ddagrab）或单个窗口（gdigrab hwnd）
    match window_hwnd {
        Some(hwnd) => {
            args.push("-thread_queue_size".into());
            args.push("512".into());
            args.push("-f".into());
            args.push("gdigrab".into());
            args.push("-framerate".into());
            args.push(cfg.fps.to_string());
            args.push("-draw_mouse".into());
            args.push("0".into());
            args.push("-i".into());
            args.push(format!("hwnd=0x{:x}", hwnd as usize));
        }
        None => {
            args.push("-f".into());
            args.push("lavfi".into());
            args.push("-i".into());
            // draw_mouse=0：不把系统光标烧死在原始画面里。
            // 光标大小/样式/颜色、点击回弹与点击特效统一由鼠标遥测在预览与导出时逐帧重建。
            args.push(format!(
                "ddagrab=framerate={}:draw_mouse=0:output_idx={}:offset_x={}:offset_y={}:video_size={}x{}",
                cfg.fps, cfg.output_idx, x, y, w, h
            ));
        }
    }

    // 屏幕轨只包含画面：麦克风与系统声音各自独立录制（mic.m4a / system.m4a），
    // 编辑器里分轨调节，导出时再混音。这样项目里每条记录都是独立、可再编辑的素材。
    if window_hwnd.is_none() {
        args.push("-vf".into());
        args.push(base_filter.into());
    }

    args.push("-an".into());
    args.push("-c:v".into());
    args.push("libx264".into());
    args.push("-preset".into());
    args.push("veryfast".into());
    args.push("-crf".into());
    args.push(cfg.crf.to_string());
    args.push("-pix_fmt".into());
    args.push("yuv420p".into());
    // faststart：把 moov 索引放到文件头，写完即可直接播放/预览（与原版一致）
    args.push("-movflags".into());
    args.push("+faststart".into());
    // **不要加 -shortest**
    //
    // -shortest 的语义是「输出到最短的那个输入结束为止」。屏幕采集(gdigrab)永远不会
    // 自己结束，所以一旦带了麦克风(dshow)，整段录制的长度就等于**麦克风流的时长**：
    // 麦克风一旦出现瞬时中断（被别的程序占用、设备切换、驱动抖动），
    // ffmpeg 会立刻收尾，于是「录了 30 秒，产出 1 秒的视频」。
    // 录制时长由我们自己控制（停止时给 ffmpeg 写 q 优雅封装），不需要 -shortest。
    args.push(output.to_string_lossy().to_string());
    args
}

/// 独立摄像头轨只保存原始画面，不在这里缩放、裁形或叠加。
/// 第二个输出把同一路摄像头画面缩成预览尺寸，经 stdout 交给悬浮预览窗，
/// 这样录制过程中也能看到摄像头（摄像头设备只被打开一次）。
fn camera_args(camera: &CameraOverlay, crf: u32, output: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-thread_queue_size".into(),
        "512".into(),
        "-f".into(),
        "dshow".into(),
        "-i".into(),
        format!("video={}", camera.device),
        "-an".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-crf".into(),
        crf.to_string(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().to_string(),
        "-map".into(),
        "0:v".into(),
        "-vf".into(),
        crate::bar::camera_preview_filter(),
        "-pix_fmt".into(),
        "bgra".into(),
        "-f".into(),
        "rawvideo".into(),
        "pipe:1".into(),
    ]
}

// ---------------- 独立音频轨 ----------------
//
// 麦克风与系统声音回环各自一个 ffmpeg 进程、各自一个文件，
// 这样项目里是两条真正独立的音轨，编辑器可以分别调音量/静音/裁剪。

/// 单设备音频录制参数（m4a / aac）
fn audio_args(device: &str, output: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "warning".into(),
        "-thread_queue_size".into(),
        "512".into(),
        "-f".into(),
        "dshow".into(),
        "-i".into(),
        format!("audio={device}"),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-ar".into(),
        "48000".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().to_string(),
    ]
}

/// 独立音频录制进程
struct AudioRecorder {
    child: Child,
    path: PathBuf,
    stderr: Arc<Mutex<String>>,
}

impl AudioRecorder {
    fn start(ffmpeg: &Path, device: &str, output: &Path) -> Result<Self, String> {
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
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let sink = Arc::clone(&stderr_buf);
            std::thread::spawn(move || drain_stream(stderr, sink));
        }
        // 设备被占用 / 不存在时 ffmpeg 会很快退出，这里等一下把真实原因带出来
        for _ in 0..10 {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let err = stderr_buf.lock().unwrap().clone();
                    return Err(format!(
                        "音频采集启动失败（{status}）：{}",
                        last_error_line(&err)
                    ));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(60)),
                Err(e) => return Err(format!("等待音频采集进程失败：{e}")),
            }
        }
        Ok(Self {
            child,
            path: output.to_path_buf(),
            stderr: stderr_buf,
        })
    }

    /// 优雅停止（写 q 让 aac/m4a 写完索引），返回音频文件路径
    fn stop(mut self) -> PathBuf {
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

/// ffmpeg 子进程的启动方式。
///
/// Windows 上实测存在一种「秒退」故障：ffmpeg 刚被拉起就在 100~200ms 内退出，
/// 退出码 5（ERROR_ACCESS_DENIED），stderr **完全为空** —— 说明它连自己的
/// 日志都还没来得及打出来就被掐掉了。同一个进程实例里连续重试都会失败，
/// 换一个实例启动又好了。典型的诱因有：杀软实时扫描刚写盘的可执行文件、
/// WebView2 子进程占用系统资源、exe 被占用导致创建进程被拒。
///
/// 既然「换个方式启动」就能绕开，就把它做成**策略阶梯**，逐级降级直到拉起来。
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

impl Recorder {
    /// 启动一次录制子进程（不做重试）。
    /// 返回的 Err 里区分两类问题：
    /// - 有 ffmpeg 的错误输出 → 参数/设备/目录等**确定性**问题，重试也没用
    /// - 完全没有输出、进程秒退 → 外部进程偶发起不来（安全软件扫描、进程配额、
    ///   沙箱策略），**换一种启动方式通常就好了**，所以由上层降级重试
    fn start_once(
        ffmpeg: &Path,
        output: &Path,
        args: &[String],
        cmdline: &str,
        mode: LaunchMode,
        preview_pipe: bool,
    ) -> Result<Self, String> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(if preview_pipe {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stderr(Stdio::piped());
        if mode != LaunchMode::AllowConsole {
            no_window(&mut cmd);
        }
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "无法启动 FFmpeg 录制：{e}（kind={:?}, os_error={:?}）",
                e.kind(),
                e.raw_os_error()
            )
        })?;
        // 预览帧必须立刻开始读：stdout 管道写满会把 ffmpeg 的输出线程堵死
        let reader = if preview_pipe {
            child.stdout.take().and_then(crate::bar::spawn_camera_pipe)
        } else {
            None
        };

        // 后台读取 stderr：ffmpeg 的报错全在这里，之前被丢弃导致失败完全不可见
        let stderr_buf = Arc::new(Mutex::new(String::new()));
        let stderr_thread = if let Some(stderr) = child.stderr.take() {
            let sink = Arc::clone(&stderr_buf);
            Some(std::thread::spawn(move || {
                drain_stream(stderr, sink);
            }))
        } else {
            None
        };

        // 存活 + 首帧检测：
        // - 参数错误 / 设备打不开 / 输出目录不可写时，ffmpeg 会立刻退出 → 立刻报错
        // - 正常启动时，高分辨率下写第一帧要 1.5s 左右（4K 虚拟桌面实测 1465ms），
        //   固定时间点判「没写出数据」会误杀健康的录制，所以这里改成轮询等待
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if std::fs::metadata(output)
                .map(|m| m.len() > 0)
                .unwrap_or(false)
            {
                break;
            }
            if let Ok(Some(status)) = child.try_wait() {
                // 进程已退出：等 stderr 读取线程收尾，确保拿到完整错误
                if let Some(t) = stderr_thread {
                    let _ = t.join();
                }
                let err = stderr_buf.lock().unwrap().clone();
                // 记录退出码：Windows 上 code() 返回 None 代表原始码 > i32::MAX
                // （也就是 0xC000xxxx 的异常终止），这里一并打出来便于定位「秒退」。
                let raw_code = status.code();
                boot_log(&format!(
                    "ffmpeg exited early (mode={}), status={status}, code={raw_code:?}, stderr=\n{err}",
                    mode.label()
                ));
                let _ = std::fs::remove_file(output);
                let detail = last_error_line(&err);
                // ffmpeg 偶尔会「零输出退出」（例如屏幕采集设备被另一个进程占用、
                // 或杀软在扫描刚写盘的 exe），这时必须给出可操作的提示，
                // 而不是干巴巴一句「无输出」
                if detail == "无输出" {
                    return Err(format!(
                        "TRANSIENT:FFmpeg 启动失败（{status}，启动方式：{}）：ffmpeg 未输出任何错误信息。\
                         常见原因：已有另一个录屏进程占用屏幕采集设备，或安全软件正在扫描程序文件。\n命令：{cmdline}",
                        mode.label()
                    ));
                }
                return Err(format!("FFmpeg 启动失败（{status}）：{detail}"));
            }
            if Instant::now() >= deadline {
                let err = stderr_buf.lock().unwrap().clone();
                let detail = last_error_line(&err);
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(output);
                boot_log(&format!("ffmpeg wrote no data, stderr=\n{err}"));
                return Err(format!(
                    "FFmpeg 未写出任何画面数据：{detail}（输出目录：{}）",
                    output.parent().unwrap_or(output).display()
                ));
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        Ok(Self {
            child,
            path: output.to_path_buf(),
            stderr: stderr_buf,
            reader,
        })
    }

    /// 启动录制子进程，失败时按「策略阶梯」逐级降级重试。
    ///
    /// 外部进程**偶发**起不来是真实存在的（杀软实时扫描、系统进程配额、沙箱策略），
    /// 表现是 ffmpeg 刚启动就退出、退出码非 0、且没有任何输出。
    /// 实测同一进程实例内连续用同一种方式重试会一直失败，**换一种启动方式反而成功**，
    /// 所以这里把「怎么启动 ffmpeg」也做成降级阶梯：
    /// 默认 → 断开 stdin → 允许弹控制台 → 换成 ffmpeg 副本运行。
    /// 只有 ffmpeg 明确报出错误（参数/设备/目录问题）才立刻放弃 —— 那种重试也没用。
    fn start(ffmpeg: &Path, output: &Path, cfg: &RecordConfig) -> Result<Self, String> {
        Self::start_with_args(ffmpeg, output, ffmpeg_args(cfg, output), false)
    }

    fn start_camera(
        ffmpeg: &Path,
        output: &Path,
        camera: &CameraOverlay,
        crf: u32,
    ) -> Result<Self, String> {
        Self::start_with_args(ffmpeg, output, camera_args(camera, crf, output), true)
    }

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

        // 策略阶梯：每种方式最多重试 2 次（第一次失败后短暂退避）
        let ladder = [
            LaunchMode::Default,
            LaunchMode::AllowConsole,
            LaunchMode::Copied,
        ];
        let mut last_err = String::new();
        let mut tried: Vec<String> = Vec::new();
        for mode in ladder {
            for attempt in 1..=2u32 {
                let args = base_args.clone();
                // 「副本运行」策略改用缓存目录里的 ffmpeg 副本
                let exe = if mode == LaunchMode::Copied {
                    match copy_ffmpeg(ffmpeg) {
                        Ok(p) => p,
                        Err(e) => {
                            boot_log(&format!("copy ffmpeg failed: {e}"));
                            break;
                        }
                    }
                } else {
                    ffmpeg.to_path_buf()
                };
                boot_log(&format!(
                    "ffmpeg cmd (mode={}, attempt {attempt}/2): {} {}",
                    mode.label(),
                    exe.display(),
                    args.join(" ")
                ));
                match Self::start_once(&exe, output, &args, &cmdline, mode, preview_pipe) {
                    Ok(r) => return Ok(r),
                    Err(e) => {
                        let transient = e.starts_with("TRANSIENT:");
                        let msg = e.strip_prefix("TRANSIENT:").unwrap_or(&e).to_owned();
                        boot_log(&format!(
                            "ffmpeg start failed (mode={}, transient={transient}): {msg}",
                            mode.label()
                        ));
                        if !transient {
                            return Err(msg);
                        }
                        last_err = msg;
                        tried.push(format!("{}×{}", mode.label(), attempt));
                        // 退避后再试：杀软扫描 / 配额释放都需要一点时间
                        let backoff = if attempt == 1 { 600 } else { 1800 };
                        std::thread::sleep(Duration::from_millis(backoff));
                    }
                }
            }
        }
        Err(format!("{last_err}\n（已尝试：{}）", tried.join("、")))
    }

    fn stop(mut self) -> Result<PathBuf, String> {
        // 先发 q 让 ffmpeg 优雅退出（写完 MP4 的 moov 索引）
        if let Some(stdin) = self.child.stdin.as_mut() {
            let _ = writeln!(stdin, "q");
            let _ = stdin.flush();
        }
        // 最多等 10 秒；超时强制结束进程，避免界面卡死（此时文件可能不完整）
        // 20ms 轮询：点击停止后尽快让 ffmpeg 收尾，减少「点了没反应」的体感延迟
        let started = Instant::now();
        for _ in 0..500 {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    let err = self.stderr.lock().unwrap().clone();
                    // ffmpeg 的告警（尤其是 dshow 设备中途掉线）只在这里能拿到，
                    // 不记下来的话，录制被悄悄截断都无从查起
                    if !err.trim().is_empty() {
                        boot_log(&format!("ffmpeg stderr on exit:\n{err}"));
                    }
                    boot_log(&format!(
                        "ffmpeg stopped in {}ms, status={status}",
                        started.elapsed().as_millis()
                    ));
                    if !status.success() {
                        // 进程已退出，stdout 随之关闭：等预览读取线程收尾
                        if let Some(r) = self.reader.take() {
                            let _ = r.join();
                        }
                        return Err(format!(
                            "FFmpeg 录制进程异常退出（{}）：{}",
                            status,
                            last_error_line(&err)
                        ));
                    }
                    if let Some(r) = self.reader.take() {
                        let _ = r.join();
                    }
                    return Ok(self.path);
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(e) => return Err(format!("等待录制进程结束失败：{e}")),
            }
        }
        let pid = self.child.id();
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let _ = self.child.wait();
        if let Some(r) = self.reader.take() {
            let _ = r.join();
        }
        // 超时强制结束后仍返回已写入的分段，交由最终 concat 尽量保住录制内容。
        eprintln!("[record] ffmpeg stop timeout, pid={pid}, segment may be incomplete");
        Ok(self.path)
    }
}

/// 由「最终文件路径」派生的分段路径：dir/mic.m4a → dir/mic-part1.m4a
fn media_segment_path(final_path: &Path, index: usize) -> PathBuf {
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

fn segment_path(output: &Path, index: usize) -> PathBuf {
    media_segment_path(output, index)
}

/// 摄像头轨最终文件：与屏幕轨同目录的 camera.mp4
pub(crate) fn camera_output_path(output: &Path) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("camera.mp4")
}

pub(crate) fn camera_meta_path(output: &Path) -> PathBuf {
    let mut path = output.as_os_str().to_os_string();
    path.push(".camera.json");
    PathBuf::from(path)
}

fn camera_segment_path(output: &Path, index: usize) -> PathBuf {
    media_segment_path(&camera_output_path(output), index)
}

/// 独立音频轨最终文件：dir/mic.m4a、dir/system.m4a
pub(crate) fn audio_output_path(output: &Path, kind: &str) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{kind}.m4a"))
}

/// 项目工程文件：dir/project.recordly
pub(crate) fn project_file_path(output: &Path) -> PathBuf {
    output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("project.recordly")
}

fn concat_segments(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    if segments.is_empty() {
        return Err("没有可拼接的录制分段".to_owned());
    }
    let list_file = cache_dir().join(format!(
        "concat_{}_{}.txt",
        std::process::id(),
        chrono::Local::now().format("%Y%m%d%H%M%S%f")
    ));
    let mut list = String::new();
    for p in segments {
        let escaped = p.to_string_lossy().replace('\\', "/").replace("'", "\\'");
        list.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&list_file, list).map_err(|e| format!("写入拼接清单失败：{e}"))?;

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
        .arg(&list_file)
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let copied = cmd.output().map(|o| o.status.success()).unwrap_or(false);
    if copied {
        let _ = std::fs::remove_file(&list_file);
        return Ok(());
    }

    // 分段编码参数偶有差异时，退回重新编码拼接，避免暂停后无法成片。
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
        .arg(&list_file)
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
        .arg("+faststart")
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("拼接录制分段失败：{e}"))?;
    let _ = std::fs::remove_file(&list_file);
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "拼接录制分段失败：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// 视频轨收尾：单段直接改名，多段按 concat 拼接
fn finalize_video_track(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    finalize_track(ffmpeg, segments, output, false)
}

/// 音频轨收尾：单段直接改名，多段重编码拼接（aac 流拷贝偶发不兼容）
fn finalize_audio_track(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    finalize_track(ffmpeg, segments, output, true)
}

fn finalize_track(
    ffmpeg: &Path,
    segments: &[PathBuf],
    output: &Path,
    audio_only: bool,
) -> Result<(), String> {
    if segments.is_empty() {
        return Err("没有可收尾的录制分段".to_owned());
    }
    if segments.len() == 1 {
        if segments[0] != output {
            if output.exists() {
                let _ = std::fs::remove_file(output);
            }
            std::fs::rename(&segments[0], output).map_err(|e| format!("保存录制文件失败：{e}"))?;
        }
        return Ok(());
    }
    if audio_only {
        concat_audio(ffmpeg, segments, output)
    } else {
        concat_segments(ffmpeg, segments, output)
    }
}

/// 音频分段拼接（m4a）：统一重编码为 aac，避免分段元数据差异导致流拷贝失败
fn concat_audio(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    let list_file = cache_dir().join(format!(
        "concat_audio_{}_{}.txt",
        std::process::id(),
        chrono::Local::now().format("%Y%m%d%H%M%S%f")
    ));
    let mut list = String::new();
    for p in segments {
        let escaped = p.to_string_lossy().replace('\\', "/").replace("'", "\\'");
        list.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&list_file, list).map_err(|e| format!("写入音频拼接清单失败：{e}"))?;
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
        .arg(&list_file)
        .arg("-vn")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("128k")
        .arg("-ar")
        .arg("48000")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("拼接音频分段失败：{e}"))?;
    let _ = std::fs::remove_file(&list_file);
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "拼接音频分段失败：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn finalize_camera_track(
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
        if camera_output.exists() {
            let _ = std::fs::remove_file(&camera_output);
        }
        std::fs::rename(&segments[0], &camera_output)
            .map_err(|e| format!("保存摄像头视频失败：{e}"))?;
    } else {
        concat_segments(ffmpeg, segments, &camera_output)?;
        for path in segments {
            let _ = std::fs::remove_file(path);
        }
    }

    // 不只检查进程退出码：必须能真实解出至少一帧，避免静默生成无摄像头成片。
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&camera_output)
        .args(["-map", "0:v:0", "-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let valid = cmd
        .output()
        .map_err(|e| format!("校验摄像头视频失败：{e}"))?;
    let valid_size = std::fs::metadata(&camera_output)
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    if !valid.status.success() || !valid_size {
        let _ = std::fs::remove_file(&camera_output);
        return Err(format!(
            "摄像头录制没有产生有效画面：{}",
            last_error_line(&String::from_utf8_lossy(&valid.stderr))
        ));
    }

    let meta = serde_json::json!({
        "position": camera.position,
        "shape": camera.shape,
        "scale": camera.scale,
    });
    let data =
        serde_json::to_vec_pretty(&meta).map_err(|e| format!("序列化摄像头位置失败：{e}"))?;
    std::fs::write(camera_meta_path(output), data)
        .map_err(|e| format!("保存摄像头位置失败：{e}"))?;
    Ok(camera_output)
}

impl RecordingSession {
    pub(crate) fn start(
        ffmpeg: &Path,
        cfg: RecordConfig,
        output: PathBuf,
    ) -> Result<Self, String> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let first = segment_path(&output, 1);
        // 先起音频与摄像头，最后起屏幕：任何一路失败都清理已启动进程并报告错误。
        let mut audio_tracks: Vec<AudioTrack> = Vec::new();
        for (kind, device) in [
            ("mic", cfg.mic_device.clone()),
            ("system", cfg.system_audio_device.clone()),
        ] {
            let Some(device) = device.filter(|d| !d.trim().is_empty()) else {
                continue;
            };
            let path = audio_output_path(&output, kind);
            match AudioRecorder::start(ffmpeg, &device, &media_segment_path(&path, 1)) {
                Ok(active) => audio_tracks.push(AudioTrack {
                    kind,
                    device,
                    path,
                    segments: Vec::new(),
                    active: Some(active),
                }),
                Err(e) => {
                    for t in &mut audio_tracks {
                        if let Some(a) = t.active.take() {
                            let _ = std::fs::remove_file(a.stop());
                        }
                    }
                    return Err(e);
                }
            }
        }
        let camera_active = match cfg.camera.clone() {
            Some(camera) => match Recorder::start_camera(
                ffmpeg,
                &camera_segment_path(&output, 1),
                &camera,
                cfg.crf,
            ) {
                Ok(r) => Some(r),
                Err(e) => {
                    for t in &mut audio_tracks {
                        if let Some(a) = t.active.take() {
                            let _ = std::fs::remove_file(a.stop());
                        }
                    }
                    return Err(format!("摄像头录制启动失败：{e}"));
                }
            },
            None => None,
        };
        let recorder = match Recorder::start(ffmpeg, &first, &cfg) {
            Ok(r) => r,
            Err(e) => {
                if let Some(c) = camera_active {
                    let _ = std::fs::remove_file(
                        c.stop().unwrap_or_else(|_| camera_segment_path(&output, 1)),
                    );
                }
                for t in &mut audio_tracks {
                    if let Some(a) = t.active.take() {
                        let _ = std::fs::remove_file(a.stop());
                    }
                }
                return Err(e);
            }
        };
        let clock = cursor::SessionClock::new();
        let (cap_w, cap_h) = match &cfg.mode {
            RecordMode::Screen { w, h, .. } => (*w, *h),
            RecordMode::Window { w, h, .. } => (*w, *h),
        };
        let sampler =
            cursor::SamplerHandle::start(clock.clone(), cfg.origin_x, cfg.origin_y, cap_w, cap_h);
        Ok(Self {
            active: Some(recorder),
            camera_active,
            audio_tracks,
            segments: Vec::new(),
            camera_segments: Vec::new(),
            clock,
            sampler: Some(sampler),
            cfg,
            output,
        })
    }

    pub(crate) fn is_paused(&self) -> bool {
        self.clock.is_paused()
    }

    pub(crate) fn pause(&mut self) -> Result<(), String> {
        if self.clock.is_paused() {
            return Ok(());
        }
        let rec = self
            .active
            .take()
            .ok_or_else(|| "当前没有进行中的录制".to_owned())?;
        for t in &mut self.audio_tracks {
            if let Some(a) = t.active.take() {
                t.segments.push(a.stop());
            }
        }
        let mut camera_error = None;
        if let Some(camera) = self.camera_active.take() {
            let fallback = camera.path.clone();
            match camera.stop() {
                Ok(path) => self.camera_segments.push(path),
                Err(e) => {
                    self.camera_segments.push(fallback);
                    camera_error = Some(format!("摄像头分段收尾失败：{e}"));
                }
            }
        }
        let fallback = rec.path.clone();
        let mut result = match rec.stop() {
            Ok(path) => {
                self.segments.push(path);
                Ok(())
            }
            Err(e) => {
                self.segments.push(fallback);
                Err(e)
            }
        };
        if let Some(e) = camera_error {
            result = match result {
                Ok(()) => Err(e),
                Err(screen) => Err(format!("{screen}\n{e}")),
            };
        }
        self.clock.pause();
        result
    }

    pub(crate) fn resume(&mut self, ffmpeg: &Path) -> Result<(), String> {
        if !self.clock.is_paused() {
            return Ok(());
        }
        let index = self.segments.len() + 1;
        let path = segment_path(&self.output, index);
        // 各音频轨重新拉起新分段；任一路失败都要回滚已启动的进程
        let mut tracks = std::mem::take(&mut self.audio_tracks);
        for t in tracks.iter_mut() {
            match AudioRecorder::start(ffmpeg, &t.device, &media_segment_path(&t.path, index)) {
                Ok(a) => t.active = Some(a),
                Err(e) => {
                    for started in tracks.iter_mut() {
                        if let Some(a) = started.active.take() {
                            let _ = std::fs::remove_file(a.stop());
                        }
                    }
                    self.audio_tracks = tracks;
                    return Err(format!("音频恢复录制失败：{e}"));
                }
            }
        }
        self.audio_tracks = tracks;
        let camera_active = match self.cfg.camera.clone() {
            Some(camera) => match Recorder::start_camera(
                ffmpeg,
                &camera_segment_path(&self.output, index),
                &camera,
                self.cfg.crf,
            ) {
                Ok(r) => Some(r),
                Err(e) => {
                    for t in &mut self.audio_tracks {
                        if let Some(a) = t.active.take() {
                            let _ = std::fs::remove_file(a.stop());
                        }
                    }
                    return Err(format!("摄像头恢复录制失败：{e}"));
                }
            },
            None => None,
        };
        let rec = match Recorder::start(ffmpeg, &path, &self.cfg) {
            Ok(r) => r,
            Err(e) => {
                if let Some(c) = camera_active {
                    let _ = std::fs::remove_file(
                        c.stop()
                            .unwrap_or_else(|_| camera_segment_path(&self.output, index)),
                    );
                }
                for t in &mut self.audio_tracks {
                    if let Some(a) = t.active.take() {
                        let _ = std::fs::remove_file(a.stop());
                    }
                }
                return Err(e);
            }
        };
        self.camera_active = camera_active;
        self.active = Some(rec);
        self.clock.resume();
        Ok(())
    }

    pub(crate) fn elapsed_ms(&self) -> u64 {
        self.clock.elapsed_ms()
    }

    fn stop_sampler_meta(&mut self) -> Option<Arc<Mutex<cursor::CursorMeta>>> {
        self.sampler.take().map(|mut s| s.stop_and_take())
    }

    pub(crate) fn finish(mut self, ffmpeg: &Path) -> Result<PathBuf, String> {
        let meta_arc = self.stop_sampler_meta();
        let elapsed_ms = self.clock.elapsed_ms();
        // 1. 停独立音频轨（每轨收尾为独立 m4a）
        let mut tracks = std::mem::take(&mut self.audio_tracks);
        for t in tracks.iter_mut() {
            if let Some(a) = t.active.take() {
                t.segments.push(a.stop());
            }
        }
        // 2. 停摄像头
        let mut camera_segments = std::mem::take(&mut self.camera_segments);
        let mut camera_error = None;
        if let Some(camera) = self.camera_active.take() {
            let fallback = camera.path.clone();
            match camera.stop() {
                Ok(path) => camera_segments.push(path),
                Err(e) => {
                    camera_segments.push(fallback);
                    camera_error = Some(format!("摄像头录制收尾失败：{e}"));
                }
            }
        }
        // 3. 停屏幕
        let mut segments = std::mem::take(&mut self.segments);
        if let Some(rec) = self.active.take() {
            let fallback = rec.path.clone();
            match rec.stop() {
                Ok(path) => segments.push(path),
                Err(e) => {
                    segments.push(fallback);
                    return Err(e);
                }
            }
        }
        if let Some(e) = camera_error {
            return Err(e);
        }
        if segments.is_empty() {
            return Err("录制会话没有生成任何分段".to_owned());
        }
        // 4. 屏幕轨拼接（纯画面，无音频）
        finalize_video_track(ffmpeg, &segments, &self.output)?;
        for p in &segments {
            if *p != self.output {
                let _ = std::fs::remove_file(p);
            }
        }
        // 5. 摄像头轨
        let camera_file = if let Some(camera) = self.cfg.camera.as_ref() {
            Some(finalize_camera_track(
                ffmpeg,
                &camera_segments,
                &self.output,
                camera,
            )?)
        } else {
            None
        };
        // 6. 独立音频轨：逐条拼接，失败只影响该轨（不拖垮整段录制）
        let mut audio_files: Vec<(String, PathBuf)> = Vec::new();
        for t in tracks.iter_mut() {
            match finalize_audio_track(ffmpeg, &t.segments, &t.path) {
                Ok(()) => audio_files.push((t.kind.to_owned(), t.path.clone())),
                Err(e) => boot_log(&format!("audio track {} finalize failed: {e}", t.kind)),
            }
            for p in &t.segments {
                if *p != t.path {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        // 7. 鼠标轨迹/点击 sidecar
        if let Some(m) = meta_arc {
            let meta = m.lock().unwrap();
            if let Err(e) = cursor::save_meta(&self.output, &meta) {
                boot_log(&format!("save cursor meta failed: {e}"));
            }
        }
        // 8. 写项目工程文件：屏幕 + 摄像头 + 独立音轨 + 光标轨迹合成一个项目
        let dir = self.output.parent().unwrap_or_else(|| Path::new("."));
        crate::project::write_recording_project(
            dir,
            &self.output,
            camera_file.as_deref(),
            &audio_files,
            elapsed_ms,
        )?;
        Ok(self.output)
    }

    /// 对齐原版 discardRecording：停止当前分段并删除所有未归档文件，不生成素材。
    pub(crate) fn discard(mut self) -> Result<(), String> {
        self.stop_sampler_meta();
        let mut tracks = std::mem::take(&mut self.audio_tracks);
        for t in tracks.iter_mut() {
            if let Some(a) = t.active.take() {
                t.segments.push(a.stop());
            }
        }
        let mut segments = std::mem::take(&mut self.segments);
        let mut camera_segments = std::mem::take(&mut self.camera_segments);
        let mut error = None;
        if let Some(camera) = self.camera_active.take() {
            match camera.stop() {
                Ok(path) => camera_segments.push(path),
                Err(e) => error = Some(format!("摄像头录制停止失败：{e}")),
            }
        }
        if let Some(rec) = self.active.take() {
            match rec.stop() {
                Ok(path) => segments.push(path),
                Err(e) => error = Some(e),
            }
        }
        for p in segments.into_iter().chain(camera_segments) {
            let _ = std::fs::remove_file(p);
        }
        for t in &tracks {
            for p in &t.segments {
                let _ = std::fs::remove_file(p);
            }
            let _ = std::fs::remove_file(&t.path);
        }
        let _ = std::fs::remove_file(&self.output);
        let _ = std::fs::remove_file(camera_output_path(&self.output));
        let _ = std::fs::remove_file(camera_meta_path(&self.output));
        let _ = std::fs::remove_file(cursor::cursor_meta_path(&self.output));
        let _ = std::fs::remove_file(project_file_path(&self.output));
        let _ = std::fs::remove_file(crate::project::recording_meta_path(&self.output));
        // 目录空了就一并删掉，避免留下空项目文件夹
        if let Some(dir) = self.output.parent() {
            let _ = std::fs::remove_dir(dir);
        }
        match error {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
