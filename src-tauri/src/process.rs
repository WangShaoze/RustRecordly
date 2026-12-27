use std::io::{BufRead, BufReader};
use std::process::Command;
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// 强制结束指定 PID（跨平台）：用于取消导出等需要外部终止子进程的场景
pub(crate) fn kill_process(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/PID", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        no_window(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// 启动诊断日志：写文件而不是 eprintln（GUI 子系统下 stderr 可能不可见）
pub(crate) fn boot_log(msg: &str) {
    let path = std::env::temp_dir().join("recordly-boot.log");
    use std::io::Write as _;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[{}] {msg}", chrono::Local::now().format("%H:%M:%S%.3f"));
    }
}

/// 把子进程的输出流读完并写进 sink。
///
/// 之前用 `read_line` 读，遇到**非 UTF-8 字节就返回 Err 并 break**，
/// 于是整个读取线程提前退出、ffmpeg 的错误信息全部丢失，
/// 界面只能显示「无输出」。这里改成按字节读行 + 丢式解码，永不丢内容。
pub(crate) fn drain_stream<R: std::io::Read>(src: R, sink: Arc<Mutex<String>>) {
    let mut reader = BufReader::new(src);
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                let chunk = String::from_utf8_lossy(&buf);
                let mut s = sink.lock().unwrap();
                s.push_str(&chunk);
                if s.len() > 16 * 1024 {
                    let cut = s.len() - 8 * 1024;
                    s.drain(..cut);
                }
            }
            Err(_) => {
                // 读不动了也别把已有内容丢掉
                if !buf.is_empty() {
                    let chunk = String::from_utf8_lossy(&buf);
                    sink.lock().unwrap().push_str(&chunk);
                }
                break;
            }
        }
    }
}

/// 从 stdout / stderr 里挑出第一行有内容的文本。
/// ffmpeg 的版本横幅、错误信息多数走 **stderr**（av_log 默认输出到 stderr），
/// 只看 stdout 会得到空字符串，于是被误判成「FFmpeg 不可用」。
pub(crate) fn first_line_of(stdout: &str, stderr: &str) -> String {
    for src in [stderr, stdout] {
        for l in src.lines() {
            let t = l.trim();
            if !t.is_empty() {
                return t.to_owned();
            }
        }
    }
    String::new()
}

/// 从 FFmpeg 的 stderr 里挑出最有价值的一行（最后一条非空错误行）
pub(crate) fn last_error_line(stderr: &str) -> String {
    stderr
        .lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("无输出")
        .to_owned()
}
