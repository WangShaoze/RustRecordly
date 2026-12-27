// ---------------- 缩放模型（预览 CSS transform 与导出 zoompan 共用同一公式） ----------------

use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone, Debug, Deserialize)]
pub struct ZoomItem {
    pub start: f64,
    pub end: f64,
    #[serde(default = "default_half")]
    pub focus_x: f64,
    #[serde(default = "default_half")]
    pub focus_y: f64,
    #[serde(default = "default_zoom_amount")]
    pub amount: f64,
}
fn default_half() -> f64 {
    0.5
}
fn default_zoom_amount() -> f64 {
    1.5
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomState {
    pub s: f64,
    pub tx: f64,
    pub ty: f64,
}

pub const NEUTRAL_ZOOM: ZoomState = ZoomState {
    s: 1.0,
    tx: 0.0,
    ty: 0.0,
};

/// 平滑阶梯 smoothstep：两端导数为 0，放大与回缩都不会跳变
fn smoothstep(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn zoom_weight(z: &ZoomItem, on: f64, fps: f64) -> f64 {
    let dur = (z.end - z.start).max(0.05);
    let start_f = (z.start * fps).round();
    let end_f = (z.end * fps).round();
    let ramp_f = (0.35f64.min(dur / 3.0).max(0.06) * fps).max(1.0);
    let a = ((on - start_f) / ramp_f).clamp(0.0, 1.0);
    let b = ((end_f - on) / ramp_f).clamp(0.0, 1.0);
    let lin = a.min(b);
    smoothstep(lin)
}

/// 计算输出时间轴 `t`（秒）时刻的缩放状态。
/// 返回 `s, tx, ty`：源归一化点 `(x, y)` 映射到视频框内归一化坐标 `(s*x + tx, s*y + ty)`。
/// 约束：焦点被夹在 `[0.5/amount, 1 - 0.5/amount]`，且 `(s, u=s*fx)` 从 `(1,0.5)` 线性插值，
/// 保证任意时刻可见区域都落在 `[0,1]` 内，绝不露出黑边。
pub fn zoom_state_at(zooms: &[ZoomItem], t: f64, fps: u32) -> ZoomState {
    let f = fps.max(1) as f64;
    let on = t * f;
    let mut best: Option<(f64, ZoomState)> = None;
    for z in zooms {
        if z.end <= z.start || t < z.start - 1.0 / f || t > z.end + 1.0 / f {
            continue;
        }
        let w = zoom_weight(z, on, f);
        if w <= 1e-5 {
            continue;
        }
        let amount = z.amount.clamp(1.0, 5.0);
        let lo = 0.5 / amount;
        let hi = (1.0 - 0.5 / amount).max(lo);
        let fx = z.focus_x.clamp(lo, hi);
        let fy = z.focus_y.clamp(lo, hi);
        let s = 1.0 + (amount - 1.0) * w;
        // tx = 0.5 - u_eff，其中 u_eff = 0.5 + (amount*fx - 0.5)*w
        let u_eff = 0.5 + (amount * fx - 0.5) * w;
        let v_eff = 0.5 + (amount * fy - 0.5) * w;
        let st = ZoomState {
            s,
            tx: 0.5 - u_eff,
            ty: 0.5 - v_eff,
        };
        if best.as_ref().map(|(bw, _)| w > *bw).unwrap_or(true) {
            best = Some((w, st));
        }
    }
    best.map(|(_, st)| st).unwrap_or(NEUTRAL_ZOOM)
}

/// 过滤掉无效/重叠区间（重叠区间交给权重最大的一段，避免串联 zoompan 倍率相乘）
pub fn normalize_zooms(zooms: &[ZoomItem]) -> Vec<ZoomItem> {
    let mut list: Vec<ZoomItem> = zooms
        .iter()
        .filter(|z| z.end > z.start + 0.05)
        .cloned()
        .collect();
    list.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out: Vec<ZoomItem> = Vec::new();
    for z in list {
        if let Some(last) = out.last_mut() {
            if z.start < last.end {
                // 重叠时保留前一段完整区间，把后一段起点推到前一段终点
                let mut nz = z.clone();
                nz.start = last.end;
                if nz.end > nz.start + 0.05 {
                    out.push(nz);
                }
                continue;
            }
        }
        out.push(z);
    }
    out
}

pub struct ZoomPanRequest<'a> {
    pub input: &'a str,
    pub output: &'a str,
    pub zoom: &'a ZoomItem,
    pub fps: u32,
    pub width: i64,
    pub height: i64,
}

/// 单个 zoompan 滤镜片段（含完整 ramp-in + ramp-out、焦点居中且不露黑边）
pub fn zoompan_filter(request: ZoomPanRequest<'_>) -> String {
    let ZoomPanRequest {
        input,
        output,
        zoom,
        fps,
        width,
        height,
    } = request;
    let amount = zoom.amount.clamp(1.01, 5.0);
    let lo = 0.5 / amount;
    let hi = (1.0 - 0.5 / amount).max(lo);
    let fx = zoom.focus_x.clamp(lo, hi);
    let fy = zoom.focus_y.clamp(lo, hi);
    let dur = (zoom.end - zoom.start).max(0.05);
    let start_f = (zoom.start * fps as f64).round() as i64;
    let end_f = (zoom.end * fps as f64).round() as i64;
    let ramp_f = (0.35f64.min(dur / 3.0).max(0.06) * fps as f64).max(1.0);
    let lin =
        format!("min(min(max((on-{start_f})/{ramp_f:.4},0),1),max(({end_f}-on)/{ramp_f:.4},0))");
    let w_expr = format!("({lin}*{lin}*(3-2*{lin}))");
    let uc = amount * fx - 0.5;
    let vc = amount * fy - 0.5;
    format!(
        "{input}zoompan=z='{:.6}+{:.6}*{w_expr}':x='iw*{uc:.6}*{w_expr}/zoom':y='ih*{vc:.6}*{w_expr}/zoom':d=1:s={width}x{height}:fps={fps}{output}",
        1.0,
        amount - 1.0
    )
}
