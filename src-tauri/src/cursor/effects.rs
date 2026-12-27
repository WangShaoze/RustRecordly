// ---------------- 点击特效 ----------------

use super::pixels::{
    blend_px, draw_ring, draw_segment, fill_disc, CursorFrame, PixelColor, Stroke,
};

#[derive(Clone, Copy)]
pub struct ClickEffectStyle {
    pub kind: u32,
    pub center: (f64, f64),
    pub base_radius: f64,
    pub progress: f64,
    pub rgb: (f32, f32, f32),
    pub alpha: f32,
}

#[derive(Clone, Copy)]
struct EffectStyle {
    rgb: (f32, f32, f32),
    alpha: f32,
    faded_alpha: f32,
}

impl EffectStyle {
    fn rgba(&self, alpha: f32) -> PixelColor {
        (self.rgb.0, self.rgb.1, self.rgb.2, alpha)
    }
}

struct ClickEffect {
    center: (f64, f64),
    base_r: f64,
    progress: f64,
    style: EffectStyle,
}

impl ClickEffect {
    fn draw(&self, frame: &mut CursorFrame, kind: u32) {
        match kind {
            1 => self.draw_dot(frame),
            2 => self.draw_expanding_ring(frame),
            3 => self.draw_ripple(frame),
            4 => self.draw_spotlight(frame),
            5 => self.draw_rays(frame),
            6 => self.draw_double_ring(frame),
            _ => {}
        }
    }

    fn draw_dot(&self, frame: &mut CursorFrame) {
        // 圆点：实心圆轻缩并淡出
        let radius = self.base_r * 0.42 * (1.0 - 0.25 * self.progress);
        let color = self.style.rgba(self.style.faded_alpha);
        fill_disc(frame, self.center, radius, color);
    }

    fn draw_expanding_ring(&self, frame: &mut CursorFrame) {
        // 圆环：扩散圆环
        let radius = self.base_r * (0.35 + 0.85 * self.progress);
        let stroke = Stroke {
            thickness: self.base_r * 0.2 * (1.0 - 0.6 * self.progress),
            color: self.style.rgba(self.style.faded_alpha),
        };
        draw_ring(frame, self.center, radius, stroke);
    }

    fn draw_ripple(&self, frame: &mut CursorFrame) {
        // 涟漪：三层错相扩散圆环（每层按自身进度淡出）
        for k in 0..3 {
            let pk = (self.progress - k as f64 * 0.16).max(0.0) / (1.0 - 0.16 * k as f64);
            if pk <= 0.0 {
                continue;
            }
            let alpha = self.style.alpha * 0.9 * (1.0 - pk).powf(1.2) as f32;
            let radius = self.base_r * (0.2 + 1.0 * pk);
            let stroke = Stroke {
                thickness: self.base_r * 0.13 * (1.0 - 0.5 * pk),
                color: self.style.rgba(alpha),
            };
            draw_ring(frame, self.center, radius, stroke);
        }
    }

    fn draw_spotlight(&self, frame: &mut CursorFrame) {
        // 聚光灯：径向软光晕 + 细环
        let (cx, cy) = self.center;
        let base_alpha = self.style.faded_alpha;
        let radius = self.base_r * 1.8;
        let (x0, x1) = ((cx - radius).floor() as i32, (cx + radius).ceil() as i32);
        let (y0, y1) = ((cy - radius).floor() as i32, (cy + radius).ceil() as i32);
        for y in y0.max(0)..=y1.min(frame.height as i32 - 1) {
            for x in x0.max(0)..=x1.min(frame.width as i32 - 1) {
                let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                if d < radius {
                    let u = 1.0 - d / radius;
                    let alpha = base_alpha * (u * u) as f32 * 0.65;
                    blend_px(frame, x, y, self.style.rgba(alpha));
                }
            }
        }
        let stroke = Stroke {
            thickness: 2.0,
            color: self.style.rgba(base_alpha * 0.7),
        };
        draw_ring(frame, self.center, radius * 0.75, stroke);
    }

    fn draw_rays(&self, frame: &mut CursorFrame) {
        // 放射线：8 条向外发散短线
        let p = self.progress;
        let r_in = self.base_r * (0.25 + 0.55 * p);
        let r_out = self.base_r * (0.6 + 0.75 * p);
        let thickness = (self.base_r * 0.13 * (1.0 - 0.5 * p)).max(1.5);
        let color = self.style.rgba(self.style.faded_alpha);
        for i in 0..8 {
            let angle = i as f64 * std::f64::consts::PI / 4.0 + 0.2;
            let start = (
                self.center.0 + r_in * angle.cos(),
                self.center.1 + r_in * angle.sin(),
            );
            let end = (
                self.center.0 + r_out * angle.cos(),
                self.center.1 + r_out * angle.sin(),
            );
            draw_segment(frame, start, end, Stroke { thickness, color });
        }
    }

    fn draw_double_ring(&self, frame: &mut CursorFrame) {
        // 双环：内外两圈同心扩散环
        let outer_stroke = Stroke {
            thickness: self.base_r * 0.12,
            color: self.style.rgba(self.style.faded_alpha * 0.9),
        };
        draw_ring(
            frame,
            self.center,
            self.base_r * (0.3 + 0.8 * self.progress),
            outer_stroke,
        );
        let inner_stroke = Stroke {
            thickness: self.base_r * 0.08,
            color: self.style.rgba(self.style.faded_alpha * 0.7),
        };
        draw_ring(
            frame,
            self.center,
            self.base_r * (0.15 + 0.55 * self.progress),
            inner_stroke,
        );
    }
}

/// 绘制一次点击特效：kind 0..6（0=无 1=圆点 2=圆环 3=涟漪 4=聚光灯 5=放射线 6=双环）
/// `progress` 为归一化进度 0..1，alpha 为不透明度倍率
pub fn draw_click_effect_progress(frame: &mut CursorFrame, style: ClickEffectStyle) {
    if style.alpha <= 0.003 {
        return;
    }
    let progress = style.progress.clamp(0.0, 0.9999);
    let fade = (1.0 - progress).powf(1.2) as f32;
    let effect = ClickEffect {
        center: style.center,
        base_r: style.base_radius,
        progress,
        style: EffectStyle {
            rgb: style.rgb,
            alpha: style.alpha,
            faded_alpha: style.alpha * fade,
        },
    };
    effect.draw(frame, style.kind);
}
