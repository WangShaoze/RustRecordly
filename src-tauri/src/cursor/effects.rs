// ---------------- 点击特效 ----------------

use super::pixels::{blend_px, draw_ring, draw_segment, fill_disc};

/// 绘制一次点击特效：kind 0..6（0=无 1=圆点 2=圆环 3=涟漪 4=聚光灯 5=放射线 6=双环）
/// `progress` 为归一化进度 0..1，alpha 为不透明度倍率
#[allow(clippy::too_many_arguments)]
pub fn draw_click_effect_progress(
    buf: &mut [u8],
    w: u32,
    h: u32,
    kind: u32,
    cx: f64,
    cy: f64,
    base_r: f64,
    progress: f64,
    rgb: (f32, f32, f32),
    alpha: f32,
) {
    if alpha <= 0.003 {
        return;
    }
    let p = progress.clamp(0.0, 0.9999);
    let fade = (1.0 - p).powf(1.2) as f32;
    let base_a = alpha * fade;
    match kind {
        1 => {
            // 圆点：实心圆轻缩并淡出
            fill_disc(
                buf,
                w,
                h,
                cx,
                cy,
                base_r * 0.42 * (1.0 - 0.25 * p),
                rgb,
                base_a,
            );
        }
        2 => {
            // 圆环：扩散圆环
            let r = base_r * (0.35 + 0.85 * p);
            draw_ring(
                buf,
                w,
                h,
                cx,
                cy,
                r,
                base_r * 0.2 * (1.0 - 0.6 * p),
                rgb,
                base_a,
            );
        }
        3 => {
            // 涟漪：三层错相扩散圆环（每层按自身进度淡出）
            for k in 0..3 {
                let pk = (p - k as f64 * 0.16).max(0.0) / (1.0 - 0.16 * k as f64);
                if pk <= 0.0 {
                    continue;
                }
                let a = alpha * 0.9 * (1.0 - pk).powf(1.2) as f32;
                let r = base_r * (0.2 + 1.0 * pk);
                draw_ring(
                    buf,
                    w,
                    h,
                    cx,
                    cy,
                    r,
                    base_r * 0.13 * (1.0 - 0.5 * pk),
                    rgb,
                    a,
                );
            }
        }
        4 => {
            // 聚光灯：径向软光晕 + 细环
            let rad = base_r * 1.8;
            let (x0, x1) = ((cx - rad).floor() as i32, (cx + rad).ceil() as i32);
            let (y0, y1) = ((cy - rad).floor() as i32, (cy + rad).ceil() as i32);
            for y in y0.max(0)..=y1.min(h as i32 - 1) {
                for x in x0.max(0)..=x1.min(w as i32 - 1) {
                    let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                    if d < rad {
                        let u = 1.0 - d / rad;
                        let a = base_a * (u * u) as f32 * 0.65;
                        blend_px(buf, w, h, x, y, rgb.0, rgb.1, rgb.2, a);
                    }
                }
            }
            draw_ring(buf, w, h, cx, cy, rad * 0.75, 2.0, rgb, base_a * 0.7);
        }
        5 => {
            // 放射线：8 条向外发散短线
            let r_in = base_r * (0.25 + 0.55 * p);
            let r_out = base_r * (0.6 + 0.75 * p);
            let thick = (base_r * 0.13 * (1.0 - 0.5 * p)).max(1.5);
            for i in 0..8 {
                let ang = i as f64 * std::f64::consts::PI / 4.0 + 0.2;
                draw_segment(
                    buf,
                    w,
                    h,
                    cx + r_in * ang.cos(),
                    cy + r_in * ang.sin(),
                    cx + r_out * ang.cos(),
                    cy + r_out * ang.sin(),
                    thick,
                    rgb,
                    base_a,
                );
            }
        }
        6 => {
            // 双环：内外两圈同心扩散环
            draw_ring(
                buf,
                w,
                h,
                cx,
                cy,
                base_r * (0.3 + 0.8 * p),
                base_r * 0.12,
                rgb,
                base_a * 0.9,
            );
            draw_ring(
                buf,
                w,
                h,
                cx,
                cy,
                base_r * (0.15 + 0.55 * p),
                base_r * 0.08,
                rgb,
                base_a * 0.7,
            );
        }
        _ => {}
    }
}
