use super::cursor::{render_track, CursorRender};
use super::filters::{append_cursor_graph, build_base_graph};
use super::plan::{append_inputs, prepare_export};
use super::process::{base_command, configure_output, execute_export};
use super::{Clip, ExportControl, ExportSettings};
use std::path::Path;
use std::sync::atomic::Ordering;

pub(super) fn run(
    ffmpeg: &Path,
    clips: &[Clip],
    settings: &ExportSettings,
    progress_cb: &dyn Fn(f32),
    control: &ExportControl,
) -> Result<String, String> {
    let plan = prepare_export(ffmpeg, clips, settings)?;
    let mut command = base_command(ffmpeg);
    append_inputs(&mut command, &plan, clips, settings);
    let mut graph = build_base_graph(ffmpeg, &plan, clips, settings);
    let cursor_request = CursorRender {
        ffmpeg,
        clips,
        settings,
        plan: &plan,
        progress_cb,
    };
    let cursor_track = render_track(&cursor_request, &mut command)?;
    if control.cancel.load(Ordering::SeqCst) {
        return Err("导出已取消".to_owned());
    }
    append_cursor_graph(&mut graph, cursor_track.input, plan.canvas.is_gif);
    configure_output(&mut command, &plan, &graph);
    execute_export(command, &plan, &cursor_track, progress_cb, control)
}
