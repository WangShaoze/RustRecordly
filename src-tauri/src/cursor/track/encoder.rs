// ---------------- 光标轨道编码进程 ----------------

use super::{no_window, Canvas};
use std::path::Path;
use std::process::{Child, ChildStderr, Command, Stdio};

pub(super) fn spawn_cursor_encoder(
    ffmpeg: &Path,
    output_mov: &Path,
    canvas: Canvas,
    fps: u32,
) -> Result<Child, String> {
    let mut cmd = Command::new(ffmpeg);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("argb")
        .arg("-s")
        .arg(format!("{}x{}", canvas.width, canvas.height))
        .arg("-r")
        .arg(fps.to_string())
        .arg("-i")
        .arg("pipe:0")
        .arg("-c:v")
        .arg("qtrle")
        .arg("-pix_fmt")
        .arg("argb")
        .arg(output_mov)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    cmd.spawn()
        .map_err(|e| format!("启动光标合成进程失败：{e}"))
}

pub(super) fn finish_encoder(
    mut child: Child,
    stderr: Option<ChildStderr>,
    write_result: Result<(), String>,
) -> Result<(), String> {
    if let Some(se) = stderr {
        let mut err_s = String::new();
        let mut r = se;
        let _ = std::io::Read::read_to_string(&mut r, &mut err_s);
        let st = child.wait().map_err(|e| format!("等待光标合成失败：{e}"))?;
        write_result?;
        if !st.success() {
            return Err(format!("光标透明轨道编码失败：{err_s}"));
        }
    } else {
        let st = child.wait().map_err(|e| format!("等待光标合成失败：{e}"))?;
        write_result?;
        if !st.success() {
            return Err("光标透明轨道编码失败".to_owned());
        }
    }
    Ok(())
}
