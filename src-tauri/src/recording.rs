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
    pub(crate) crf: u32,
}

struct Recorder {
    child: Child,
    path: PathBuf,
    /// FFmpeg 的 stderr（后台线程持续读取），用于把真实失败原因透出到界面
    stderr: Arc<Mutex<String>>,
}

/// 一次录制会话：暂停时把当前分段收尾，恢复时新开分段，最终 stop 时按原版思路拼接。
pub(crate) struct RecordingSession {
    active: Option<Recorder>,
    segments: Vec<PathBuf>,
    clock: cursor::SessionClock,
    sampler: Option<cursor::SamplerHandle>,
    cfg: RecordConfig,
    output: PathBuf,
}

/// 拼出 ffmpeg 的完整参数列表。
/// 单独抽出来是为了让「录制自检」和真实录制走完全同一条命令路径，
/// 避免自检通过、实际录制失败这种两套逻辑对不上的情况。
pub(crate) fn ffmpeg_args(cfg: &RecordConfig, output: &Path) -> Vec<String> {
    let (x, y, w, h) = match &cfg.mode {
        RecordMode::Screen { x, y, w, h } => (*x, *y, *w, *h),
    };
    // 使用 Desktop Duplication (ddagrab) 而不是 gdigrab：
    // gdigrab 走 GDI BitBlt，被 SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE) 排除的
    // 悬浮录制条会在画面里留下一块纯黑矩形；ddagrab 走 DXGI Desktop Duplication，
    // 能真正把该窗口从画面中剔除，录像里看不到悬浮条，也不会有黑块。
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
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        // draw_mouse=0：不把系统光标烧死在原始画面里。
        // 光标大小/样式/颜色、点击回弹与点击特效统一由鼠标遥测在预览与导出时逐帧重建。
        format!(
            "ddagrab=framerate={}:draw_mouse=0:output_idx={}:offset_x={}:offset_y={}:video_size={}x{}",
            cfg.fps, cfg.output_idx, x, y, w, h
        ),
    ];

    let has_mic = cfg.mic_device.is_some();
    if let Some(dev) = &cfg.mic_device {
        args.push("-f".into());
        args.push("dshow".into());
        args.push("-i".into());
        args.push(format!("audio={dev}"));
    }

    // -vf 属于输出选项：必须放在所有 -i 之后，否则带麦克风时会被误解析为音频输入参数
    // ddagrab 输出 d3d11 硬件帧，下载为主存像素后再交给 libx264
    args.push("-vf".into());
    args.push("hwdownload,format=bgra".into());

    args.push("-c:v".into());
    args.push("libx264".into());
    args.push("-preset".into());
    args.push("veryfast".into());
    args.push("-crf".into());
    args.push(cfg.crf.to_string());
    args.push("-pix_fmt".into());
    args.push("yuv420p".into());
    if has_mic {
        args.push("-c:a".into());
        args.push("aac".into());
        args.push("-b:a".into());
        args.push("128k".into());
    }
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
        _cfg: &RecordConfig,
        args: &[String],
        cmdline: &str,
        mode: LaunchMode,
    ) -> Result<Self, String> {
        let mut cmd = Command::new(ffmpeg);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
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
            if std::fs::metadata(output).map(|m| m.len() > 0).unwrap_or(false) {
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
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let base_args = ffmpeg_args(cfg, output);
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
                match Self::start_once(&exe, output, cfg, &args, &cmdline, mode) {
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
        Err(format!(
            "{last_err}\n（已尝试：{}）",
            tried.join("、")
        ))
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
                        return Err(format!(
                            "FFmpeg 录制进程异常退出（{}）：{}",
                            status,
                            last_error_line(&err)
                        ));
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
        // 超时强制结束后仍返回已写入的分段，交由最终 concat 尽量保住录制内容。
        eprintln!("[record] ffmpeg stop timeout, pid={pid}, segment may be incomplete");
        Ok(self.path)
    }
}

fn segment_path(output: &Path, index: usize) -> PathBuf {
    let stem = output
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("recording");
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    parent.join(format!("{stem}-part{index}.{ext}"))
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
        let escaped = p
            .to_string_lossy()
            .replace('\\', "/")
            .replace("'", "\\'");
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
    let copied = cmd
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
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
    let out = cmd
        .output()
        .map_err(|e| format!("拼接录制分段失败：{e}"))?;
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

impl RecordingSession {
    pub(crate) fn start(ffmpeg: &Path, cfg: RecordConfig, output: PathBuf) -> Result<Self, String> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let first = segment_path(&output, 1);
        let recorder = Recorder::start(ffmpeg, &first, &cfg)?;
        let clock = cursor::SessionClock::new();
        let sampler = cursor::SamplerHandle::start(
            clock.clone(),
            cfg.origin_x,
            cfg.origin_y,
            match &cfg.mode {
                RecordMode::Screen { w, .. } => *w,
            },
            match &cfg.mode {
                RecordMode::Screen { h, .. } => *h,
            },
        );
        Ok(Self {
            active: Some(recorder),
            segments: Vec::new(),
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
        let fallback = rec.path.clone();
        let result = match rec.stop() {
            Ok(path) => {
                self.segments.push(path);
                Ok(())
            }
            Err(e) => {
                self.segments.push(fallback);
                Err(e)
            }
        };
        self.clock.pause();
        result
    }

    pub(crate) fn resume(&mut self, ffmpeg: &Path) -> Result<(), String> {
        if !self.clock.is_paused() {
            return Ok(());
        }
        let index = self.segments.len() + 1;
        let path = segment_path(&self.output, index);
        let rec = Recorder::start(ffmpeg, &path, &self.cfg)?;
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
        let mut segments = self.segments;
        if let Some(rec) = self.active {
            let fallback = rec.path.clone();
            match rec.stop() {
                Ok(path) => segments.push(path),
                Err(e) => {
                    segments.push(fallback);
                    return Err(e);
                }
            }
        }
        if segments.is_empty() {
            return Err("录制会话没有生成任何分段".to_owned());
        }
        if segments.len() == 1 {
            if segments[0] != self.output {
                if self.output.exists() {
                    let _ = std::fs::remove_file(&self.output);
                }
                std::fs::rename(&segments[0], &self.output)
                    .map_err(|e| format!("保存录制文件失败：{e}"))?;
            }
        } else {
            concat_segments(ffmpeg, &segments, &self.output)?;
            for p in segments {
                let _ = std::fs::remove_file(p);
            }
        }
        if let Some(m) = meta_arc {
            let meta = m.lock().unwrap();
            if let Err(e) = cursor::save_meta(&self.output, &meta) {
                boot_log(&format!("save cursor meta failed: {e}"));
            }
        }
        Ok(self.output)
    }

    /// 对齐原版 discardRecording：停止当前分段并删除所有未归档文件，不生成素材。
    pub(crate) fn discard(mut self) -> Result<(), String> {
        self.stop_sampler_meta();
        let mut segments = self.segments;
        if let Some(rec) = self.active {
            let fallback = rec.path.clone();
            match rec.stop() {
                Ok(path) => segments.push(path),
                Err(e) => {
                    let _ = std::fs::remove_file(&fallback);
                    return Err(e);
                }
            }
        }
        for p in segments {
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_file(&self.output);
        let _ = std::fs::remove_file(cursor::cursor_meta_path(&self.output));
        Ok(())
    }
}
