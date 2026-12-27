use super::process::{AudioRecorder, Recorder};
use super::segments::{
    align_audio_segments, align_camera_segments, camera_segment_path, finalize_audio_track,
    finalize_camera_track, finalize_video_track, media_segment_path, remove_paths, segment_path,
};
use super::{
    audio_output_path, camera_meta_path, camera_output_path, project_file_path, RecordConfig,
    RecordMode,
};
use crate::cursor;
use crate::process::boot_log;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// 一条独立音频轨（麦克风 / 系统声音）：独立进程、独立文件、独立分段。
/// 项目里保留为独立素材，编辑器可分别调音量/静音/裁剪。
struct AudioTrack {
    /// mic / system
    kind: &'static str,
    device: String,
    /// 最终文件，如 dir/mic.m4a
    path: PathBuf,
    segments: Vec<PathBuf>,
    /// 每个分段首包音频落盘时间，与屏幕分段一一对应
    starts: Vec<SystemTime>,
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
    segment_starts: Vec<SystemTime>,
    camera_segment_starts: Vec<SystemTime>,
    clock: cursor::SessionClock,
    sampler: Option<cursor::SamplerHandle>,
    cfg: RecordConfig,
    /// 屏幕轨最终文件（dir/screen.mp4）
    output: PathBuf,
}

impl RecordingSession {
    pub(crate) fn start(ffmpeg: &Path, cfg: RecordConfig, output: PathBuf) -> Result<Self, String> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // 先起音频与摄像头，最后起屏幕：任何一路失败都清理已启动进程并报告错误。
        let mut audio_tracks = start_audio_tracks(ffmpeg, &cfg, &output)?;
        let camera_active = match start_camera(ffmpeg, &cfg, &output, 1) {
            Ok(camera) => camera,
            Err(error) => {
                rollback_audio(&mut audio_tracks);
                return Err(format!("摄像头录制启动失败：{error}"));
            }
        };
        let first = segment_path(&output, 1);
        let recorder = match Recorder::start(ffmpeg, &first, &cfg) {
            Ok(recorder) => recorder,
            Err(error) => {
                rollback_started(
                    camera_active,
                    &mut audio_tracks,
                    camera_segment_path(&output, 1),
                );
                return Err(error);
            }
        };
        let clock = cursor::SessionClock::new();
        let (width, height) = capture_size(&cfg);
        let region = cursor::CaptureRegion {
            origin_x: cfg.origin_x,
            origin_y: cfg.origin_y,
            width,
            height,
        };
        let sampler = cursor::SamplerHandle::start(clock.clone(), region);
        Ok(Self {
            active: Some(recorder),
            camera_active,
            audio_tracks,
            segments: Vec::new(),
            camera_segments: Vec::new(),
            segment_starts: Vec::new(),
            camera_segment_starts: Vec::new(),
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
        let recorder = self
            .active
            .take()
            .ok_or_else(|| "当前没有进行中的录制".to_owned())?;
        stop_active_audio(&mut self.audio_tracks);
        if let Some(camera) = self.camera_active.as_ref() {
            self.camera_segment_starts.push(camera.started_at());
        }
        let camera_error = stop_camera(&mut self.camera_active, &mut self.camera_segments)
            .err()
            .map(|error| format!("摄像头分段收尾失败：{error}"));
        self.segment_starts.push(recorder.started_at());
        let result = stop_screen(recorder, &mut self.segments);
        self.clock.pause();
        combine_stop_errors(result, camera_error)
    }

    pub(crate) fn resume(&mut self, ffmpeg: &Path) -> Result<(), String> {
        if !self.clock.is_paused() {
            return Ok(());
        }
        let index = self.segments.len() + 1;
        if let Err(error) = restart_audio_tracks(ffmpeg, &mut self.audio_tracks, index) {
            return Err(format!("音频恢复录制失败：{error}"));
        }
        let camera_active = match start_camera(ffmpeg, &self.cfg, &self.output, index) {
            Ok(camera) => camera,
            Err(error) => {
                rollback_audio(&mut self.audio_tracks);
                return Err(format!("摄像头恢复录制失败：{error}"));
            }
        };
        let path = segment_path(&self.output, index);
        let recorder = match Recorder::start(ffmpeg, &path, &self.cfg) {
            Ok(recorder) => recorder,
            Err(error) => {
                let camera_path = camera_segment_path(&self.output, index);
                rollback_started(camera_active, &mut self.audio_tracks, camera_path);
                return Err(error);
            }
        };
        self.camera_active = camera_active;
        self.active = Some(recorder);
        self.clock.resume();
        Ok(())
    }

    pub(crate) fn elapsed_ms(&self) -> u64 {
        self.clock.elapsed_ms()
    }

    fn stop_sampler_meta(&mut self) -> Option<Arc<Mutex<cursor::CursorMeta>>> {
        self.sampler
            .take()
            .map(|mut sampler| sampler.stop_and_take())
    }

    pub(crate) fn finish(mut self, ffmpeg: &Path) -> Result<PathBuf, String> {
        let meta = self.stop_sampler_meta();
        let elapsed_ms = self.clock.elapsed_ms();
        let mut tracks = std::mem::take(&mut self.audio_tracks);
        stop_active_audio(&mut tracks);
        let mut camera_segments = std::mem::take(&mut self.camera_segments);
        if let Some(camera) = self.camera_active.as_ref() {
            self.camera_segment_starts.push(camera.started_at());
        }
        let camera_error = stop_camera(&mut self.camera_active, &mut camera_segments)
            .err()
            .map(|error| format!("摄像头录制收尾失败：{error}"));
        let mut segments = std::mem::take(&mut self.segments);
        if let Some(recorder) = self.active.take() {
            self.segment_starts.push(recorder.started_at());
            stop_screen(recorder, &mut segments)?;
        }
        let segment_starts = std::mem::take(&mut self.segment_starts);
        let camera_segment_starts = std::mem::take(&mut self.camera_segment_starts);
        if let Some(error) = camera_error {
            return Err(error);
        }
        if segments.is_empty() {
            return Err("录制会话没有生成任何分段".to_owned());
        }
        finalize_screen(ffmpeg, &segments, &self.output)?;
        let camera_file = self.finalize_camera(
            ffmpeg,
            &camera_segments,
            &camera_segment_starts,
            &segment_starts,
        )?;
        let audio_files = finalize_audio_tracks(ffmpeg, &mut tracks, &segment_starts);
        save_cursor_meta(&self.output, meta);
        self.write_project(camera_file.as_deref(), &audio_files, elapsed_ms)?;
        Ok(self.output)
    }

    fn finalize_camera(
        &self,
        ffmpeg: &Path,
        segments: &[PathBuf],
        starts: &[SystemTime],
        screen_starts: &[SystemTime],
    ) -> Result<Option<PathBuf>, String> {
        match self.cfg.camera.as_ref() {
            Some(camera) => {
                let aligned = align_camera_segments(ffmpeg, segments, starts, screen_starts);
                let result = finalize_camera_track(ffmpeg, &aligned, &self.output, camera);
                remove_paths(segments);
                result.map(Some)
            }
            None => Ok(None),
        }
    }

    fn write_project(
        &self,
        camera_file: Option<&Path>,
        audio_files: &[(String, PathBuf)],
        elapsed_ms: u64,
    ) -> Result<(), String> {
        let dir = self.output.parent().unwrap_or_else(|| Path::new("."));
        crate::project::write_recording_project(crate::project::RecordingOutput {
            dir,
            screen: &self.output,
            camera: camera_file,
            audio: audio_files,
            duration_ms: elapsed_ms,
        })
    }

    /// 对齐原版 discardRecording：停止当前分段并删除所有未归档文件，不生成素材。
    pub(crate) fn discard(mut self) -> Result<(), String> {
        drop(self.stop_sampler_meta());
        let mut tracks = std::mem::take(&mut self.audio_tracks);
        stop_active_audio(&mut tracks);
        let mut segments = std::mem::take(&mut self.segments);
        let mut camera_segments = std::mem::take(&mut self.camera_segments);
        let mut error = stop_camera_for_discard(&mut self.camera_active, &mut camera_segments);
        if let Some(recorder) = self.active.take() {
            match recorder.stop() {
                Ok(path) => segments.push(path),
                Err(stop_error) => error = Some(stop_error),
            }
        }
        self.remove_discarded_files(&tracks, segments, camera_segments);
        match error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn remove_discarded_files(
        &self,
        tracks: &[AudioTrack],
        segments: Vec<PathBuf>,
        camera_segments: Vec<PathBuf>,
    ) {
        for path in segments.into_iter().chain(camera_segments) {
            let _ = std::fs::remove_file(path);
        }
        for track in tracks {
            remove_paths(&track.segments);
            let _ = std::fs::remove_file(&track.path);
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
    }
}

fn capture_size(cfg: &RecordConfig) -> (u32, u32) {
    match &cfg.mode {
        RecordMode::Screen { w, h, .. } | RecordMode::Window { w, h, .. } => (*w, *h),
    }
}

fn start_audio_tracks(
    ffmpeg: &Path,
    cfg: &RecordConfig,
    output: &Path,
) -> Result<Vec<AudioTrack>, String> {
    let mut tracks = Vec::new();
    for (kind, device) in [
        ("mic", cfg.mic_device.clone()),
        ("system", cfg.system_audio_device.clone()),
    ] {
        let Some(device) = device.filter(|device| !device.trim().is_empty()) else {
            continue;
        };
        let path = audio_output_path(output, kind);
        let segment = media_segment_path(&path, 1);
        match AudioRecorder::start(ffmpeg, &device, &segment) {
            Ok(active) => tracks.push(AudioTrack {
                kind,
                device,
                path,
                segments: Vec::new(),
                starts: vec![active.started_at()],
                active: Some(active),
            }),
            Err(error) => {
                rollback_audio(&mut tracks);
                return Err(error);
            }
        }
    }
    Ok(tracks)
}

fn restart_audio_tracks(
    ffmpeg: &Path,
    tracks: &mut [AudioTrack],
    index: usize,
) -> Result<(), String> {
    let mut track_index = 0;
    while track_index < tracks.len() {
        let segment = media_segment_path(&tracks[track_index].path, index);
        let started = AudioRecorder::start(ffmpeg, &tracks[track_index].device, &segment);
        match started {
            Ok(active) => {
                tracks[track_index].starts.push(active.started_at());
                tracks[track_index].active = Some(active);
            }
            Err(error) => {
                rollback_audio(tracks);
                return Err(error);
            }
        }
        track_index += 1;
    }
    Ok(())
}

fn start_camera(
    ffmpeg: &Path,
    cfg: &RecordConfig,
    output: &Path,
    index: usize,
) -> Result<Option<Recorder>, String> {
    let Some(camera) = cfg.camera.clone() else {
        return Ok(None);
    };
    Recorder::start_camera(
        ffmpeg,
        &camera_segment_path(output, index),
        &camera,
        cfg.crf,
    )
    .map(Some)
}

fn rollback_started(
    camera: Option<Recorder>,
    audio_tracks: &mut [AudioTrack],
    camera_path: PathBuf,
) {
    if let Some(camera) = camera {
        let path = camera.stop().unwrap_or(camera_path);
        let _ = std::fs::remove_file(path);
    }
    rollback_audio(audio_tracks);
}

fn rollback_audio(tracks: &mut [AudioTrack]) {
    for track in tracks {
        if let Some(active) = track.active.take() {
            let _ = std::fs::remove_file(active.stop());
        }
    }
}

fn stop_active_audio(tracks: &mut [AudioTrack]) {
    for track in tracks {
        if let Some(active) = track.active.take() {
            track.segments.push(active.stop());
        }
    }
}

fn stop_camera(active: &mut Option<Recorder>, segments: &mut Vec<PathBuf>) -> Result<(), String> {
    let Some(camera) = active.take() else {
        return Ok(());
    };
    let fallback = camera.path.clone();
    match camera.stop() {
        Ok(path) => {
            segments.push(path);
            Ok(())
        }
        Err(error) => {
            segments.push(fallback);
            Err(error)
        }
    }
}

fn stop_screen(recorder: Recorder, segments: &mut Vec<PathBuf>) -> Result<(), String> {
    let fallback = recorder.path.clone();
    match recorder.stop() {
        Ok(path) => {
            segments.push(path);
            Ok(())
        }
        Err(error) => {
            segments.push(fallback);
            Err(error)
        }
    }
}

fn combine_stop_errors(
    screen_result: Result<(), String>,
    camera_error: Option<String>,
) -> Result<(), String> {
    match (screen_result, camera_error) {
        (Err(screen), Some(camera)) => Err(format!("{screen}\n{camera}")),
        (Ok(()), Some(camera)) => Err(camera),
        (result, None) => result,
    }
}

fn finalize_screen(ffmpeg: &Path, segments: &[PathBuf], output: &Path) -> Result<(), String> {
    finalize_video_track(ffmpeg, segments, output)?;
    for path in segments {
        if path != output {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

fn finalize_audio_tracks(
    ffmpeg: &Path,
    tracks: &mut [AudioTrack],
    screen_starts: &[SystemTime],
) -> Vec<(String, PathBuf)> {
    let mut audio_files = Vec::new();
    for track in tracks {
        let aligned = align_audio_segments(ffmpeg, &track.segments, &track.starts, screen_starts);
        match finalize_audio_track(ffmpeg, &aligned, &track.path) {
            Ok(()) => audio_files.push((track.kind.to_owned(), track.path.clone())),
            Err(error) => boot_log(&format!(
                "audio track {} finalize failed: {error}",
                track.kind
            )),
        }
        for path in track.segments.iter().chain(aligned.iter()) {
            if path != &track.path {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    audio_files
}

fn save_cursor_meta(output: &Path, meta: Option<Arc<Mutex<cursor::CursorMeta>>>) {
    if let Some(meta) = meta {
        let meta = meta.lock().unwrap();
        if let Err(error) = cursor::save_meta(output, &meta) {
            boot_log(&format!("save cursor meta failed: {error}"));
        }
    }
}

fn stop_camera_for_discard(
    active: &mut Option<Recorder>,
    segments: &mut Vec<PathBuf>,
) -> Option<String> {
    let camera = active.take()?;
    match camera.stop() {
        Ok(path) => {
            segments.push(path);
            None
        }
        Err(error) => Some(format!("摄像头录制停止失败：{error}")),
    }
}
