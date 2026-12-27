// ---------------- 轨迹采样与光标/特效帧计算 ----------------

use super::{ClickEvent, CursorPoint};

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

struct SmoothingWindow {
    start: usize,
    end: usize,
    center: f64,
    radius: f64,
}

/// 三角核加权平均平滑（中心对称、零相位滞后），窗口外退回相邻点线性插值
pub fn sample_pos(points: &[CursorPoint], t: f64, win: f64) -> Option<(f64, f64)> {
    if points.is_empty() {
        return None;
    }
    if points.len() == 1 {
        return Some((points[0].x, points[0].y));
    }
    let win = win.max(0.01);
    let window = smoothing_window(points, t, win);
    if let Some(pos) = triangular_average(points, &window) {
        return Some(pos);
    }
    Some(linear_pos(points, t))
}

fn smoothing_window(points: &[CursorPoint], t: f64, win: f64) -> SmoothingWindow {
    let start = points.partition_point(|p| p.t < t - win);
    let end = points.partition_point(|p| p.t <= t + win);
    SmoothingWindow {
        start,
        end,
        center: t,
        radius: win,
    }
}

fn triangular_average(points: &[CursorPoint], window: &SmoothingWindow) -> Option<(f64, f64)> {
    if window.end - window.start < 2 {
        return None;
    }
    let mut sw = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    for p in &points[window.start..window.end] {
        let w = (1.0 - (p.t - window.center).abs() / window.radius).max(0.0);
        sw += w;
        sx += w * p.x;
        sy += w * p.y;
    }
    if sw > 1e-6 {
        Some((sx / sw, sy / sw))
    } else {
        None
    }
}

fn linear_pos(points: &[CursorPoint], t: f64) -> (f64, f64) {
    let idx = points.partition_point(|p| p.t <= t);
    if idx == 0 {
        return (points[0].x, points[0].y);
    }
    if idx >= points.len() {
        let p = points[points.len() - 1];
        return (p.x, p.y);
    }
    let a = points[idx - 1];
    let b = points[idx];
    let span = (b.t - a.t).max(1e-6);
    let u = ((t - a.t) / span).clamp(0.0, 1.0);
    (a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u)
}

#[derive(Debug, Clone, Copy)]
pub struct CursorPose {
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub scale: f64,
}

pub struct CursorMotionCfg {
    pub sway: f64,
    pub idle_hide: bool,
    pub click_zoom: bool,
    pub click_zoom_strength: f64,
    pub bounce_speed: f64,
}

pub fn cursor_pose_at(
    points: &[CursorPoint],
    clicks: &[ClickEvent],
    t: f64,
    cfg: &CursorMotionCfg,
) -> Option<CursorPose> {
    let first = points.first()?;
    let last = points.last()?;
    if t < first.t - 0.3 || t > last.t + 0.5 {
        return None;
    }
    let win = 0.04 + (cfg.sway.clamp(0.0, 100.0) / 100.0) * 0.2;
    let (x, y) = sample_pos(points, t, win)?;
    let alpha = idle_alpha(points, t, Point { x, y }, cfg.idle_hide);
    let scale = click_zoom_scale(clicks, t, cfg);
    if alpha <= 0.001 {
        return None;
    }
    Some(CursorPose { x, y, alpha, scale })
}

fn idle_alpha(points: &[CursorPoint], t: f64, position: Point, enabled: bool) -> f64 {
    if !enabled {
        return 1.0;
    }
    // 闲置隐藏：向回找最近的位置变化时间，超过 3 秒开始 0.3s 淡出
    let mut idx = points.partition_point(|p| p.t <= t);
    if idx >= points.len() {
        idx = points.len() - 1;
    }
    let mut j = idx;
    while j > 0 {
        let p = points[j - 1];
        if t - p.t > 4.0 {
            break;
        }
        let dx = p.x - position.x;
        let dy = p.y - position.y;
        if (dx * dx + dy * dy).sqrt() > 0.004 {
            break;
        }
        j -= 1;
    }
    let idle = (t - points[j].t).max(0.0);
    if idle > 3.0 {
        return (1.0 - (idle - 3.0) / 0.3).clamp(0.0, 1.0);
    }
    1.0
}

fn click_zoom_scale(clicks: &[ClickEvent], t: f64, cfg: &CursorMotionCfg) -> f64 {
    if !cfg.click_zoom {
        return 1.0;
    }
    let dur = 0.18 + (1.0 - cfg.bounce_speed.clamp(0.0, 100.0) / 100.0) * 0.35;
    let strength = cfg.click_zoom_strength.clamp(0.0, 100.0) / 100.0 * 0.45;
    let mut scale = 1.0_f64;
    for c in clicks.iter().rev() {
        let dt = t - c.t;
        if dt < -0.001 {
            continue;
        }
        if dt >= dur {
            break;
        }
        let u = (dt / dur).clamp(0.0, 1.0);
        let env = (1.0 - u) * (1.0 - u) * (dt * 26.0).cos();
        scale *= 1.0 - strength * env;
        break;
    }
    scale
}
