// ---------------- 轨迹采样与光标/特效帧计算 ----------------

use super::{ClickEvent, CursorPoint};

/// 三角核加权平均平滑（中心对称、零相位滞后），窗口外退回相邻点线性插值
pub fn sample_pos(points: &[CursorPoint], t: f64, win: f64) -> Option<(f64, f64)> {
    if points.is_empty() {
        return None;
    }
    if points.len() == 1 {
        return Some((points[0].x, points[0].y));
    }
    let win = win.max(0.01);
    let lo = t - win;
    let hi = t + win;
    let mut l = 0usize;
    let mut r = points.len();
    while l < r {
        let m = (l + r) / 2;
        if points[m].t < lo {
            l = m + 1;
        } else {
            r = m;
        }
    }
    let start = l;
    let mut l2 = start;
    let mut r2 = points.len();
    while l2 < r2 {
        let m = (l2 + r2) / 2;
        if points[m].t <= hi {
            l2 = m + 1;
        } else {
            r2 = m;
        }
    }
    let end = l2;
    if end - start >= 2 {
        let mut sw = 0.0;
        let mut sx = 0.0;
        let mut sy = 0.0;
        for p in &points[start..end] {
            let w = (1.0 - (p.t - t).abs() / win).max(0.0);
            sw += w;
            sx += w * p.x;
            sy += w * p.y;
        }
        if sw > 1e-6 {
            return Some((sx / sw, sy / sw));
        }
    }
    // 相邻点线性插值
    let idx = points.partition_point(|p| p.t <= t);
    if idx == 0 {
        return Some((points[0].x, points[0].y));
    }
    if idx >= points.len() {
        let p = points[points.len() - 1];
        return Some((p.x, p.y));
    }
    let a = points[idx - 1];
    let b = points[idx];
    let span = (b.t - a.t).max(1e-6);
    let u = ((t - a.t) / span).clamp(0.0, 1.0);
    Some((a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u))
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
    // 闲置隐藏：向回找最近的位置变化时间，超过 3 秒开始 0.3s 淡出
    let mut alpha = 1.0_f64;
    if cfg.idle_hide {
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
            let dx = p.x - x;
            let dy = p.y - y;
            if (dx * dx + dy * dy).sqrt() > 0.004 {
                break;
            }
            j -= 1;
        }
        let idle = (t - points[j].t).max(0.0);
        if idle > 3.0 {
            alpha = (1.0 - (idle - 3.0) / 0.3).clamp(0.0, 1.0);
        }
    }
    let mut scale = 1.0_f64;
    if cfg.click_zoom {
        let dur = 0.18 + (1.0 - cfg.bounce_speed.clamp(0.0, 100.0) / 100.0) * 0.35;
        let strength = cfg.click_zoom_strength.clamp(0.0, 100.0) / 100.0 * 0.45;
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
    }
    if alpha <= 0.001 {
        return None;
    }
    Some(CursorPose { x, y, alpha, scale })
}
