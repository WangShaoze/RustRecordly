// ---------------- 软件像素绘制（ARGB） ----------------

pub struct CursorFrame<'a> {
    pub pixels: &'a mut [u8],
    pub width: u32,
    pub height: u32,
}

pub(crate) type PixelColor = (f32, f32, f32, f32);

pub(crate) struct Stroke {
    pub thickness: f64,
    pub color: PixelColor,
}

/// ARGB 像素缓冲上的 src-over 混合
pub(crate) fn blend_px(frame: &mut CursorFrame, x: i32, y: i32, color: PixelColor) {
    let (r, g, b, a) = color;
    if x < 0 || y < 0 || x >= frame.width as i32 || y >= frame.height as i32 || a <= 0.001 {
        return;
    }
    let sa = a.clamp(0.0, 1.0);
    let i = ((y as u32 * frame.width + x as u32) * 4) as usize;
    let da = frame.pixels[i] as f32 / 255.0;
    let (dr, dg, db) = (
        frame.pixels[i + 1] as f32,
        frame.pixels[i + 2] as f32,
        frame.pixels[i + 3] as f32,
    );
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0001 {
        return;
    }
    let or = (r * sa + dr * da * (1.0 - sa)) / out_a;
    let og = (g * sa + dg * da * (1.0 - sa)) / out_a;
    let ob = (b * sa + db * da * (1.0 - sa)) / out_a;
    frame.pixels[i] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    frame.pixels[i + 1] = or.round().clamp(0.0, 255.0) as u8;
    frame.pixels[i + 2] = og.round().clamp(0.0, 255.0) as u8;
    frame.pixels[i + 3] = ob.round().clamp(0.0, 255.0) as u8;
}

pub(crate) fn fill_disc(
    frame: &mut CursorFrame,
    center: (f64, f64),
    radius: f64,
    color: PixelColor,
) {
    let (cx, cy) = center;
    let r = radius.max(0.5);
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for y in y0.max(0)..=y1.min(frame.height as i32 - 1) {
        for x in x0.max(0)..=x1.min(frame.width as i32 - 1) {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let alpha = color.3 * cov as f32;
                blend_px(frame, x, y, (color.0, color.1, color.2, alpha));
            }
        }
    }
}

pub(crate) fn draw_ring(frame: &mut CursorFrame, center: (f64, f64), radius: f64, stroke: Stroke) {
    let (cx, cy) = center;
    let half = (stroke.thickness / 2.0).max(0.5);
    let outer = radius + half + 1.0;
    let (x0, x1) = ((cx - outer).floor() as i32, (cx + outer).ceil() as i32);
    let (y0, y1) = ((cy - outer).floor() as i32, (cy + outer).ceil() as i32);
    for y in y0.max(0)..=y1.min(frame.height as i32 - 1) {
        for x in x0.max(0)..=x1.min(frame.width as i32 - 1) {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            let cov = (half + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
            if cov > 0.0 {
                let color = stroke.color;
                let alpha = color.3 * cov as f32;
                blend_px(frame, x, y, (color.0, color.1, color.2, alpha));
            }
        }
    }
}

pub(crate) fn draw_segment(
    frame: &mut CursorFrame,
    start: (f64, f64),
    end: (f64, f64),
    stroke: Stroke,
) {
    let ((x1, y1), (x2, y2)) = (start, end);
    let half = (stroke.thickness / 2.0).max(0.5);
    let pad = half + 2.0;
    let minx = (x1.min(x2) - pad).floor() as i32;
    let maxx = (x1.max(x2) + pad).ceil() as i32;
    let miny = (y1.min(y2) - pad).floor() as i32;
    let maxy = (y1.max(y2) + pad).ceil() as i32;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in miny.max(0)..=maxy.min(frame.height as i32 - 1) {
        for x in minx.max(0)..=maxx.min(frame.width as i32 - 1) {
            let u = (((x as f64 - x1) * dx + (y as f64 - y1) * dy) / len2).clamp(0.0, 1.0);
            let px = x1 + u * dx;
            let py = y1 + u * dy;
            let d = ((x as f64 - px).powi(2) + (y as f64 - py).powi(2)).sqrt();
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let color = stroke.color;
                let alpha = color.3 * cov as f32;
                blend_px(frame, x, y, (color.0, color.1, color.2, alpha));
            }
        }
    }
}

pub struct SpriteCanvas<'a> {
    pub pixels: &'a [u8],
    pub source_width: u32,
    pub source_height: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub alpha: f32,
}

struct SampledPixel {
    r: f32,
    g: f32,
    b: f32,
    alpha: f64,
}

impl SpriteCanvas<'_> {
    fn sample(&self, x: f64, y: f64) -> Option<SampledPixel> {
        let ix = x.floor() as u32;
        let iy = y.floor() as u32;
        let fx = x - ix as f64;
        let fy = y - iy as f64;
        let ix1 = (ix + 1).min(self.source_width - 1);
        let iy1 = (iy + 1).min(self.source_height - 1);
        let wts = [
            (1.0 - fx) * (1.0 - fy),
            fx * (1.0 - fy),
            (1.0 - fx) * fy,
            fx * fy,
        ];
        let coords = [(ix, iy), (ix1, iy), (ix, iy1), (ix1, iy1)];
        let mut a_acc = 0.0_f64;
        let mut r_acc = 0.0_f64;
        let mut g_acc = 0.0_f64;
        let mut b_acc = 0.0_f64;
        for k in 0..4 {
            let idx = ((coords[k].1 * self.source_width + coords[k].0) * 4) as usize;
            let a = self.pixels[idx + 3] as f64 / 255.0;
            let wa = wts[k] * a;
            a_acc += wts[k] * a;
            r_acc += wa * self.pixels[idx] as f64;
            g_acc += wa * self.pixels[idx + 1] as f64;
            b_acc += wa * self.pixels[idx + 2] as f64;
        }
        if a_acc <= 0.002 {
            return None;
        }
        Some(SampledPixel {
            r: (r_acc / a_acc) as f32,
            g: (g_acc / a_acc) as f32,
            b: (b_acc / a_acc) as f32,
            alpha: a_acc,
        })
    }
}

/// 把 RGBA 精灵图按目标框双线性缩放绘制到 ARGB 缓冲（预乘 alpha 采样避免黑边）
pub fn blit_sprite(frame: &mut CursorFrame, sprite: SpriteCanvas) {
    if sprite.source_width == 0
        || sprite.source_height == 0
        || sprite.width < 1.0
        || sprite.height < 1.0
        || sprite.alpha <= 0.003
    {
        return;
    }
    let x0 = sprite.x.floor().max(0.0) as i32;
    let x1 = (sprite.x + sprite.width)
        .ceil()
        .min(frame.width as f64 - 1.0) as i32;
    let y0 = sprite.y.floor().max(0.0) as i32;
    let y1 = (sprite.y + sprite.height)
        .ceil()
        .min(frame.height as f64 - 1.0) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let sx = ((x as f64 - sprite.x + 0.5) * sprite.source_width as f64 / sprite.width
                - 0.5)
                .clamp(0.0, sprite.source_width as f64 - 1.0);
            let sy = ((y as f64 - sprite.y + 0.5) * sprite.source_height as f64 / sprite.height
                - 0.5)
                .clamp(0.0, sprite.source_height as f64 - 1.0);
            let Some(pixel) = sprite.sample(sx, sy) else {
                continue;
            };
            let alpha = (pixel.alpha * sprite.alpha as f64) as f32;
            blend_px(frame, x, y, (pixel.r, pixel.g, pixel.b, alpha));
        }
    }
}
