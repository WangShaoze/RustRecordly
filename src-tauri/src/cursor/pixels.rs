// ---------------- 软件像素绘制（ARGB） ----------------

/// ARGB 像素缓冲上的 src-over 混合
pub(crate) fn blend_px(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x: i32,
    y: i32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || a <= 0.001 {
        return;
    }
    let sa = a.clamp(0.0, 1.0);
    let i = ((y as u32 * w + x as u32) * 4) as usize;
    let da = buf[i] as f32 / 255.0;
    let (dr, dg, db) = (buf[i + 1] as f32, buf[i + 2] as f32, buf[i + 3] as f32);
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0001 {
        return;
    }
    let or = (r * sa + dr * da * (1.0 - sa)) / out_a;
    let og = (g * sa + dg * da * (1.0 - sa)) / out_a;
    let ob = (b * sa + db * da * (1.0 - sa)) / out_a;
    buf[i] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    buf[i + 1] = or.round().clamp(0.0, 255.0) as u8;
    buf[i + 2] = og.round().clamp(0.0, 255.0) as u8;
    buf[i + 3] = ob.round().clamp(0.0, 255.0) as u8;
}

pub(crate) fn fill_disc(
    buf: &mut [u8],
    w: u32,
    h: u32,
    cx: f64,
    cy: f64,
    r: f64,
    rgb: (f32, f32, f32),
    alpha: f32,
) {
    let r = r.max(0.5);
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for y in y0.max(0)..=y1.min(h as i32 - 1) {
        for x in x0.max(0)..=x1.min(w as i32 - 1) {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(buf, w, h, x, y, rgb.0, rgb.1, rgb.2, alpha * cov as f32);
            }
        }
    }
}

pub(crate) fn draw_ring(
    buf: &mut [u8],
    w: u32,
    h: u32,
    cx: f64,
    cy: f64,
    r: f64,
    thickness: f64,
    rgb: (f32, f32, f32),
    alpha: f32,
) {
    let half = (thickness / 2.0).max(0.5);
    let outer = r + half + 1.0;
    let (x0, x1) = ((cx - outer).floor() as i32, (cx + outer).ceil() as i32);
    let (y0, y1) = ((cy - outer).floor() as i32, (cy + outer).ceil() as i32);
    for y in y0.max(0)..=y1.min(h as i32 - 1) {
        for x in x0.max(0)..=x1.min(w as i32 - 1) {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            let cov = (half + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(buf, w, h, x, y, rgb.0, rgb.1, rgb.2, alpha * cov as f32);
            }
        }
    }
}

pub(crate) fn draw_segment(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    thickness: f64,
    rgb: (f32, f32, f32),
    alpha: f32,
) {
    let half = (thickness / 2.0).max(0.5);
    let pad = half + 2.0;
    let minx = (x1.min(x2) - pad).floor() as i32;
    let maxx = (x1.max(x2) + pad).ceil() as i32;
    let miny = (y1.min(y2) - pad).floor() as i32;
    let maxy = (y1.max(y2) + pad).ceil() as i32;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len2 = (dx * dx + dy * dy).max(1e-6);
    for y in miny.max(0)..=maxy.min(h as i32 - 1) {
        for x in minx.max(0)..=maxx.min(w as i32 - 1) {
            let u = (((x as f64 - x1) * dx + (y as f64 - y1) * dy) / len2).clamp(0.0, 1.0);
            let px = x1 + u * dx;
            let py = y1 + u * dy;
            let d = ((x as f64 - px).powi(2) + (y as f64 - py).powi(2)).sqrt();
            let cov = (half + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_px(buf, w, h, x, y, rgb.0, rgb.1, rgb.2, alpha * cov as f32);
            }
        }
    }
}

/// 把 RGBA 精灵图按目标框双线性缩放绘制到 ARGB 缓冲（预乘 alpha 采样避免黑边）
pub fn blit_sprite(
    dst: &mut [u8],
    dw: u32,
    dh: u32,
    sprite: &[u8],
    sw: u32,
    sh: u32,
    dx0: f64,
    dy0: f64,
    box_w: f64,
    box_h: f64,
    global_alpha: f32,
) {
    if sw == 0 || sh == 0 || box_w < 1.0 || box_h < 1.0 || global_alpha <= 0.003 {
        return;
    }
    let x0 = dx0.floor().max(0.0) as i32;
    let x1 = (dx0 + box_w).ceil().min(dw as f64 - 1.0) as i32;
    let y0 = dy0.floor().max(0.0) as i32;
    let y1 = (dy0 + box_h).ceil().min(dh as f64 - 1.0) as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let sx = ((x as f64 - dx0 + 0.5) * sw as f64 / box_w - 0.5).clamp(0.0, sw as f64 - 1.0);
            let sy = ((y as f64 - dy0 + 0.5) * sh as f64 / box_h - 0.5).clamp(0.0, sh as f64 - 1.0);
            let ix = sx.floor() as u32;
            let iy = sy.floor() as u32;
            let fx = sx - ix as f64;
            let fy = sy - iy as f64;
            let ix1 = (ix + 1).min(sw - 1);
            let iy1 = (iy + 1).min(sh - 1);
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
                let idx = ((coords[k].1 * sw + coords[k].0) * 4) as usize;
                let a = sprite[idx + 3] as f64 / 255.0;
                let wa = wts[k] * a;
                a_acc += wts[k] * a;
                r_acc += wa * sprite[idx] as f64;
                g_acc += wa * sprite[idx + 1] as f64;
                b_acc += wa * sprite[idx + 2] as f64;
            }
            if a_acc <= 0.002 {
                continue;
            }
            let r = r_acc / a_acc;
            let g = g_acc / a_acc;
            let b = b_acc / a_acc;
            let alpha = (a_acc * global_alpha as f64) as f32;
            blend_px(dst, dw, dh, x, y, r as f32, g as f32, b as f32, alpha);
        }
    }
}
