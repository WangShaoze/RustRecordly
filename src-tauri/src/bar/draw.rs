// ---------------- GDI+ 渲染：胶囊 HUD ----------------
//
// 为什么用 GDI+ 而不是纯 GDI：
//   纯 GDI 的 RoundRect/文字都没有抗锯齿，圆角胶囊会有明显锯齿；GDI+ 支持
//   SmoothingModeAntiAlias，配合 32 位 DIB 双缓冲可以画出干净的圆角、
//   矢量图标与平滑文本，最后一次性 BitBlt 到窗口 DC。

use super::ffi::*;
use super::view::{
    config, format_time, menu_snapshot, palette, source_text, BarAction, BarMode, BarView, Layout,
    MenuItemSnapshot, MenuLayout, Palette, RectF, ThemeKind,
};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

/// 把一帧画到窗口 DC。
///
/// 窗口是不透明窗口 + `SetWindowRgn` 圆角区域（这是本项目验证过
/// 「能被 WDA_EXCLUDEFROMCAPTURE 真正从录屏剔除」的窗口形态，
/// 分层窗口在本机不会被合成到桌面，故不再使用）。
pub(crate) fn paint(
    target: HDC,
    layout: &Layout,
    view: BarView,
    scale: f32,
    hover: Option<BarAction>,
) {
    let w = (layout.width * scale).round().max(1.0) as i32;
    let h = (layout.height * scale).round().max(1.0) as i32;
    unsafe {
        let mem = CreateCompatibleDC(target);
        let info = BITMAPINFO {
            header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w,
                bi_height: -h, // 负数 = 顶向下扫描行
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            colors: [0],
        };
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let bmp = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(mem);
            return;
        }
        let old = SelectObject(mem, bmp);

        let mut g: GpGraphics = ptr::null_mut();
        if GdipCreateFromHDC(mem, &mut g) == 0 && !g.is_null() {
            GdipSetSmoothingMode(g, SMOOTHING_MODE_ANTIALIAS);
            GdipSetTextRenderingHint(g, TEXT_RENDERING_ANTIALIAS);
            GdipSetPixelOffsetMode(g, PIXEL_OFFSET_HIGH_QUALITY);
            // 先用底色铺满，避免圆角边缘的抗锯齿像素与黑色背景混合出现暗边
            GdipGraphicsClear(g, palette(ThemeKind::current()).bar_bg);
            draw_content(g, layout, view, scale, hover);
            GdipDeleteGraphics(g);
        }

        // 双缓冲：内存 DIB 画完再一次 BitBlt 到窗口 DC，避免闪烁
        BitBlt(target, 0, 0, w, h, mem, 0, 0, 0x00CC_0020); // SRCCOPY
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}

fn draw_content(
    g: GpGraphics,
    layout: &Layout,
    view: BarView,
    scale: f32,
    hover: Option<BarAction>,
) {
    let pal = palette(ThemeKind::current());
    let pill = scaled(layout.pill, scale);
    let radius = pill.h / 2.0;

    unsafe {
        fill_round_rect(g, &pill, radius, pal.bar_bg);

        let paused = matches!(view.mode, BarMode::Active { paused: true, .. });
        let border = if paused { pal.warning } else { pal.border };
        let border_width = (if paused { 1.6 } else { 1.0 }) * scale;
        stroke_round_rect(g, &pill, radius, border_width, border);

        // 分隔线
        for dx in &layout.dividers {
            let r = RectF::new(
                *dx * scale,
                pill.y + 14.0 * scale,
                scale.max(1.0),
                24.0 * scale,
            );
            fill_round_rect(g, &r, 0.5 * scale, pal.divider);
        }

        match view.mode {
            BarMode::Active { paused, elapsed_ms } => {
                let timer_color = if paused { pal.warning } else { pal.danger };
                if let Some(slot) = layout.slots.iter().find(|s| s.action == BarAction::Stop) {
                    let r = scaled(slot.rect, scale);
                    if hover == Some(BarAction::Stop) {
                        fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                    }
                    // 停止 = 实心圆角方块（原版用红色方块图标）
                    let sq = 15.0 * scale;
                    let box_rect = RectF::new(r.cx() - sq / 2.0, r.cy() - sq / 2.0, sq, sq);
                    fill_round_rect(g, &box_rect, 3.4 * scale, pal.danger);
                }
                if let Some(t) = layout.timer {
                    let r = scaled(t, scale);
                    text(
                        g,
                        &format_time(elapsed_ms),
                        &r,
                        15.0 * scale,
                        "Consolas",
                        true,
                        timer_color,
                        TextAlign::Center,
                    );
                }
                for (action, icon, tint) in [
                    (
                        BarAction::Pause,
                        if paused { Icon::Play } else { Icon::Pause },
                        pal.text,
                    ),
                    (BarAction::Discard, Icon::Trash, pal.text),
                    (BarAction::Home, Icon::Home, pal.text),
                ] {
                    let Some(slot) = layout.slots.iter().find(|s| s.action == action) else {
                        continue;
                    };
                    let r = scaled(slot.rect, scale);
                    if hover == Some(action) {
                        let hover_bg = if action == BarAction::Discard {
                            pal.danger_hover
                        } else {
                            pal.hover
                        };
                        fill_round_rect(g, &r, 10.0 * scale, hover_bg);
                    }
                    let color = if action == BarAction::Discard && hover == Some(action) {
                        pal.danger
                    } else {
                        tint
                    };
                    draw_icon(g, icon, r.cx(), r.cy(), 20.0 * scale, color);
                }
            }
            BarMode::Countdown(ms) => {
                let secs = ((ms + 999) / 1000).max(1) as i32;
                if let Some(gl) = layout.glyph {
                    let r = scaled(gl, scale);
                    fill_circle(g, r.cx(), r.cy(), r.w / 2.0, pal.danger);
                    let num_rect = RectF::new(r.x - 6.0 * scale, r.y, r.w + 12.0 * scale, r.h);
                    text(
                        g,
                        &secs.to_string(),
                        &num_rect,
                        18.0 * scale,
                        "Segoe UI",
                        true,
                        0xFFFF_FFFF,
                        TextAlign::Center,
                    );
                }
                if let Some(hint) = layout.hint {
                    let r = scaled(hint, scale);
                    text(
                        g,
                        "准备录制 · 点击取消",
                        &r,
                        12.5 * scale,
                        "Microsoft YaHei UI",
                        false,
                        pal.text,
                        TextAlign::Near,
                    );
                }
            }
            BarMode::Stopping => {
                if let Some(gl) = layout.glyph {
                    let r = scaled(gl, scale);
                    spinner(g, r.cx(), r.cy(), r.w / 2.0, pal.accent, scale);
                }
                if let Some(hint) = layout.hint {
                    let r = scaled(hint, scale);
                    text(
                        g,
                        "正在封装视频…",
                        &r,
                        12.5 * scale,
                        "Microsoft YaHei UI",
                        false,
                        pal.text,
                        TextAlign::Near,
                    );
                }
            }
            BarMode::Idle => {
                let cfg = config().lock().unwrap().clone();
                // 录制圆钮：原版待机态的主操作，红色实心圆
                if let Some(gl) = layout.glyph {
                    let r = scaled(gl, scale);
                    if hover == Some(BarAction::Record) {
                        fill_round_rect(g, &r, 10.0 * scale, pal.danger_hover);
                    }
                    fill_circle(g, r.cx(), r.cy(), 10.5 * scale, pal.danger);
                }
                // 录制源：文本 + 下拉箭头（悬停高亮整块）
                if let Some(src) = layout.source {
                    let r = scaled(src, scale);
                    if hover == Some(BarAction::Source) {
                        let bg = RectF::new(r.x, r.y + 8.0 * scale, r.w, r.h - 16.0 * scale);
                        fill_round_rect(g, &bg, 8.0 * scale, pal.hover);
                    }
                    let tr = RectF::new(r.x + 3.0 * scale, r.y, r.w - 18.0 * scale, r.h);
                    text(
                        g,
                        &source_text(&cfg),
                        &tr,
                        12.5 * scale,
                        "Microsoft YaHei UI",
                        false,
                        pal.text,
                        TextAlign::Near,
                    );
                    draw_icon(
                        g,
                        Icon::ChevronDown,
                        r.x + r.w - 8.0 * scale,
                        r.cy(),
                        14.0 * scale,
                        pal.muted,
                    );
                }
                for slot in &layout.slots {
                    let r = scaled(slot.rect, scale);
                    let hovered = hover == Some(slot.action);
                    match slot.action {
                        BarAction::Mic => {
                            if hovered {
                                fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                            }
                            // 麦克风与系统声音共用一个入口：任一开启就算「有声音」
                            let audio_on = cfg.mic || cfg.system_audio;
                            let (icon, color) = if audio_on {
                                (Icon::Mic, pal.text)
                            } else {
                                (Icon::MicOff, pal.muted)
                            };
                            draw_icon(g, icon, r.cx(), r.cy(), 20.0 * scale, color);
                        }
                        BarAction::Camera => {
                            if hovered {
                                fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                            }
                            let color = if cfg.camera { pal.accent } else { pal.muted };
                            draw_icon(g, Icon::Camera, r.cx(), r.cy(), 20.0 * scale, color);
                        }
                        BarAction::Countdown => {
                            if hovered {
                                fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                            }
                            let (label, color) = if cfg.countdown == 0 {
                                ("关".to_owned(), pal.muted)
                            } else {
                                (format!("{}s", cfg.countdown), pal.text)
                            };
                            text(
                                g,
                                &label,
                                &r,
                                12.0 * scale,
                                "Segoe UI",
                                true,
                                color,
                                TextAlign::Center,
                            );
                        }
                        BarAction::Home => {
                            if hovered {
                                fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                            }
                            draw_icon(g, Icon::Home, r.cx(), r.cy(), 20.0 * scale, pal.text);
                        }
                        BarAction::Close => {
                            if hovered {
                                fill_round_rect(g, &r, 10.0 * scale, pal.hover);
                            }
                            draw_icon(g, Icon::Close, r.cx(), r.cy(), 20.0 * scale, pal.muted);
                        }
                        _ => {}
                    }
                }
                // 下拉菜单（原版样式：白色圆角面板 + 选中打勾）
                if let Some(menu) = &layout.menu {
                    let entries = menu_snapshot().1;
                    draw_menu(g, menu, &entries, scale, hover, &pal);
                }
            }
        }
    }
}

/// 画下拉菜单面板与菜单项
fn draw_menu(
    g: GpGraphics,
    menu: &MenuLayout,
    entries: &[MenuItemSnapshot],
    scale: f32,
    hover: Option<BarAction>,
    pal: &Palette,
) {
    let panel = scaled(menu.panel, scale);
    unsafe {
        fill_round_rect(g, &panel, 12.0 * scale, pal.bar_bg);
        stroke_round_rect(g, &panel, 12.0 * scale, 1.0 * scale, pal.border);
        for (i, entry) in entries.iter().enumerate() {
            let Some(item) = menu.items.get(i) else {
                continue;
            };
            let r = scaled(*item, scale);
            if hover == Some(BarAction::MenuPick(i)) {
                fill_round_rect(g, &r, 8.0 * scale, pal.hover);
            }
            // 选中项加粗并在最右侧打勾；麦克风项保留一块实时电平条区域。
            let text_width = if entry.level.is_some() {
                r.w - 112.0 * scale
            } else {
                r.w - 36.0 * scale
            };
            let tr = RectF::new(r.x + 10.0 * scale, r.y, text_width.max(40.0 * scale), r.h);
            text(
                g,
                &entry.label,
                &tr,
                12.5 * scale,
                "Microsoft YaHei UI",
                entry.checked,
                pal.text,
                TextAlign::Near,
            );
            if let Some(level) = entry.level {
                let meter = RectF::new(
                    r.x + r.w - 76.0 * scale,
                    r.cy() - 3.0 * scale,
                    48.0 * scale,
                    6.0 * scale,
                );
                fill_round_rect(g, &meter, 3.0 * scale, pal.divider);
                let fill = RectF::new(meter.x, meter.y, meter.w * level.clamp(0.0, 1.0), meter.h);
                if fill.w > 0.5 * scale {
                    fill_round_rect(g, &fill, 3.0 * scale, pal.accent);
                }
            }
            if entry.checked {
                let cx = r.x + r.w - 14.0 * scale;
                draw_icon(g, Icon::Check, cx, r.cy(), 16.0 * scale, pal.accent);
            }
        }
    }
}

// ---------------- 基础图元 ----------------

fn scaled(r: RectF, scale: f32) -> RectF {
    RectF::new(r.x * scale, r.y * scale, r.w * scale, r.h * scale)
}

unsafe fn make_brush(color: u32) -> GpBrush {
    let mut b: GpBrush = ptr::null_mut();
    GdipCreateSolidFill(color, &mut b);
    b
}

unsafe fn make_pen(color: u32, width: f32) -> GpPen {
    let mut p: GpPen = ptr::null_mut();
    GdipCreatePen1(color, width, UNIT_PIXEL, &mut p);
    if !p.is_null() {
        GdipSetPenStartCap(p, LINE_CAP_ROUND);
        GdipSetPenEndCap(p, LINE_CAP_ROUND);
        GdipSetPenLineJoin(p, LINE_JOIN_ROUND);
    }
    p
}

unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> GpPath {
    let mut p: GpPath = ptr::null_mut();
    if GdipCreatePath(FILL_MODE_WINDING, &mut p) != 0 || p.is_null() {
        return ptr::null_mut();
    }
    let d = (r * 2.0).min(w).min(h);
    let (l, t, rr, b) = (x, y, x + w, y + h);
    GdipAddPathArc(p, l, t, d, d, 180.0, 90.0);
    GdipAddPathArc(p, rr - d, t, d, d, 270.0, 90.0);
    GdipAddPathArc(p, rr - d, b - d, d, d, 0.0, 90.0);
    GdipAddPathArc(p, l, b - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(p);
    p
}

unsafe fn fill_round_rect(g: GpGraphics, r: &RectF, radius: f32, color: u32) {
    let path = round_path(r.x, r.y, r.w, r.h, radius);
    if path.is_null() {
        return;
    }
    let brush = make_brush(color);
    GdipFillPath(g, brush, path);
    GdipDeleteBrush(brush);
    GdipDeletePath(path);
}

unsafe fn stroke_round_rect(g: GpGraphics, r: &RectF, radius: f32, width: f32, color: u32) {
    let path = round_path(r.x, r.y, r.w, r.h, radius);
    if path.is_null() {
        return;
    }
    let pen = make_pen(color, width);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

unsafe fn fill_circle(g: GpGraphics, cx: f32, cy: f32, radius: f32, color: u32) {
    let path = round_path(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius);
    if path.is_null() {
        return;
    }
    let brush = make_brush(color);
    GdipFillPath(g, brush, path);
    GdipDeleteBrush(brush);
    GdipDeletePath(path);
}

// ---------------- 图标 ----------------

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Pause,
    Play,
    Trash,
    Home,
    Mic,
    MicOff,
    Close,
    ChevronDown,
    Camera,
    Check,
}

fn draw_icon(g: GpGraphics, icon: Icon, cx: f32, cy: f32, box_size: f32, color: u32) {
    let u = box_size / 20.0; // 以 20px 网格为设计基准
    unsafe {
        match icon {
            Icon::Pause => {
                let bar_w = 3.6 * u;
                let bar_h = 13.0 * u;
                fill_round_rect(
                    g,
                    &RectF::new(cx - 5.4 * u, cy - bar_h / 2.0, bar_w, bar_h),
                    1.6 * u,
                    color,
                );
                fill_round_rect(
                    g,
                    &RectF::new(cx + 1.8 * u, cy - bar_h / 2.0, bar_w, bar_h),
                    1.6 * u,
                    color,
                );
            }
            Icon::Play => {
                let path = polygon(&[
                    (cx - 4.6 * u, cy - 7.0 * u),
                    (cx + 6.8 * u, cy),
                    (cx - 4.6 * u, cy + 7.0 * u),
                ]);
                if !path.is_null() {
                    let brush = make_brush(color);
                    GdipFillPath(g, brush, path);
                    GdipDeleteBrush(brush);
                    GdipDeletePath(path);
                }
            }
            Icon::Trash => {
                let pen_w = 1.6 * u;
                let pen = make_pen(color, pen_w);
                // 桶盖
                GdipDrawLine(
                    g,
                    pen,
                    cx - 7.0 * u,
                    cy - 4.6 * u,
                    cx + 7.0 * u,
                    cy - 4.6 * u,
                );
                // 提手
                let handle = round_path(cx - 2.4 * u, cy - 7.6 * u, 4.8 * u, 4.0 * u, 1.4 * u);
                if !handle.is_null() {
                    GdipDrawPath(g, pen, handle);
                    GdipDeletePath(handle);
                }
                // 桶身
                let body = polyline(&[
                    (cx - 4.8 * u, cy - 2.6 * u),
                    (cx - 4.0 * u, cy + 7.0 * u),
                    (cx + 4.0 * u, cy + 7.0 * u),
                    (cx + 4.8 * u, cy - 2.6 * u),
                ]);
                if !body.is_null() {
                    GdipDrawPath(g, pen, body);
                    GdipDeletePath(body);
                }
                // 内部两条竖线
                GdipDrawLine(
                    g,
                    pen,
                    cx - 1.8 * u,
                    cy - 0.6 * u,
                    cx - 1.4 * u,
                    cy + 4.8 * u,
                );
                GdipDrawLine(
                    g,
                    pen,
                    cx + 1.8 * u,
                    cy - 0.6 * u,
                    cx + 1.4 * u,
                    cy + 4.8 * u,
                );
                GdipDeletePen(pen);
            }
            Icon::Home => {
                let pen = make_pen(color, 1.7 * u);
                let roof = polyline(&[
                    (cx - 7.6 * u, cy - 0.4 * u),
                    (cx, cy - 7.2 * u),
                    (cx + 7.6 * u, cy - 0.4 * u),
                ]);
                if !roof.is_null() {
                    GdipDrawPath(g, pen, roof);
                    GdipDeletePath(roof);
                }
                let body = polyline(&[
                    (cx - 5.4 * u, cy + 0.6 * u),
                    (cx - 5.4 * u, cy + 7.0 * u),
                    (cx + 5.4 * u, cy + 7.0 * u),
                    (cx + 5.4 * u, cy + 0.6 * u),
                ]);
                if !body.is_null() {
                    GdipDrawPath(g, pen, body);
                    GdipDeletePath(body);
                }
                GdipDeletePen(pen);
            }
            Icon::Mic | Icon::MicOff => {
                let off = icon == Icon::MicOff;
                // 话筒本体：圆角胶囊
                fill_round_rect(
                    g,
                    &RectF::new(cx - 2.9 * u, cy - 7.4 * u, 5.8 * u, 9.4 * u),
                    2.9 * u,
                    color,
                );
                let pen = make_pen(color, 1.6 * u);
                // 拾音外框（下半圆弧）
                GdipDrawArc(
                    g,
                    pen,
                    cx - 5.4 * u,
                    cy - 4.2 * u,
                    10.8 * u,
                    10.8 * u,
                    0.0,
                    180.0,
                );
                // 支架与底座
                GdipDrawLine(g, pen, cx, cy + 6.4 * u, cx, cy + 8.4 * u);
                GdipDrawLine(
                    g,
                    pen,
                    cx - 2.6 * u,
                    cy + 8.4 * u,
                    cx + 2.6 * u,
                    cy + 8.4 * u,
                );
                if off {
                    // 静音：一条斜线贯穿
                    let bg = make_pen(color, 1.8 * u);
                    GdipDrawLine(
                        g,
                        bg,
                        cx - 7.2 * u,
                        cy + 7.2 * u,
                        cx + 7.2 * u,
                        cy - 7.2 * u,
                    );
                    GdipDeletePen(bg);
                }
                GdipDeletePen(pen);
            }
            Icon::Close => {
                let pen = make_pen(color, 1.7 * u);
                GdipDrawLine(
                    g,
                    pen,
                    cx - 5.2 * u,
                    cy - 5.2 * u,
                    cx + 5.2 * u,
                    cy + 5.2 * u,
                );
                GdipDrawLine(
                    g,
                    pen,
                    cx - 5.2 * u,
                    cy + 5.2 * u,
                    cx + 5.2 * u,
                    cy - 5.2 * u,
                );
                GdipDeletePen(pen);
            }
            Icon::ChevronDown => {
                let pen = make_pen(color, 1.7 * u);
                let chev = polyline(&[
                    (cx - 4.0 * u, cy - 1.8 * u),
                    (cx, cy + 2.0 * u),
                    (cx + 4.0 * u, cy - 1.8 * u),
                ]);
                if !chev.is_null() {
                    GdipDrawPath(g, pen, chev);
                    GdipDeletePath(chev);
                }
                GdipDeletePen(pen);
            }
            Icon::Camera => {
                let pen = make_pen(color, 1.6 * u);
                // 机身
                stroke_round_rect(
                    g,
                    &RectF::new(cx - 8.0 * u, cy - 4.6 * u, 12.6 * u, 9.2 * u),
                    2.4 * u,
                    1.6 * u,
                    color,
                );
                // 镜头
                fill_circle(g, cx - 1.6 * u, cy, 2.6 * u, color);
                // 取景器凸起
                let bump = polyline(&[
                    (cx + 4.6 * u, cy - 3.0 * u),
                    (cx + 7.8 * u, cy - 3.0 * u),
                    (cx + 7.8 * u, cy + 3.0 * u),
                ]);
                if !bump.is_null() {
                    GdipDrawPath(g, pen, bump);
                    GdipDeletePath(bump);
                }
                GdipDeletePen(pen);
            }
            Icon::Check => {
                let pen = make_pen(color, 2.0 * u);
                let path = polyline(&[
                    (cx - 4.6 * u, cy + 0.4 * u),
                    (cx - 1.2 * u, cy + 3.8 * u),
                    (cx + 4.8 * u, cy - 3.6 * u),
                ]);
                if !path.is_null() {
                    GdipDrawPath(g, pen, path);
                    GdipDeletePath(path);
                }
                GdipDeletePen(pen);
            }
        }
    }
}

unsafe fn polyline(points: &[(f32, f32)]) -> GpPath {
    let mut p: GpPath = ptr::null_mut();
    if GdipCreatePath(FILL_MODE_WINDING, &mut p) != 0 || p.is_null() || points.is_empty() {
        return ptr::null_mut();
    }
    for w in points.windows(2) {
        GdipAddPathLine(p, w[0].0, w[0].1, w[1].0, w[1].1);
    }
    p
}

unsafe fn polygon(points: &[(f32, f32)]) -> GpPath {
    let p = polyline(points);
    if p.is_null() {
        return p;
    }
    GdipClosePathFigure(p);
    p
}

/// 封装中的转圈指示器（300° 圆弧 + 圆头）
unsafe fn spinner(g: GpGraphics, cx: f32, cy: f32, radius: f32, color: u32, scale: f32) {
    let angle = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() % 1200)
        .unwrap_or(0) as f32)
        / 1200.0
        * 360.0;
    let pen = make_pen(color, 2.2 * scale);
    let r = radius - 1.2 * scale;
    GdipDrawArc(g, pen, cx - r, cy - r, r * 2.0, r * 2.0, angle, 280.0);
    GdipDeletePen(pen);
}

// ---------------- 文本 ----------------

#[derive(Clone, Copy, PartialEq)]
enum TextAlign {
    Near,
    Center,
}

/// 用 GDI+ 绘制单行文本（垂直居中，可选水平居中）
fn text(
    g: GpGraphics,
    content: &str,
    rect: &RectF,
    size_px: f32,
    family: &str,
    bold: bool,
    color: u32,
    align: TextAlign,
) {
    unsafe {
        let mut fam: GpFontFamily = ptr::null_mut();
        if GdipCreateFontFamilyFromName(wide(family).as_ptr(), ptr::null_mut(), &mut fam) != 0
            || fam.is_null()
        {
            // 字体缺失时退回系统 UI 字体，保证文字一定能画出来
            if GdipCreateFontFamilyFromName(wide("Segoe UI").as_ptr(), ptr::null_mut(), &mut fam)
                != 0
                || fam.is_null()
            {
                return;
            }
        }
        let mut font: GpFont = ptr::null_mut();
        let style = if bold {
            FONT_STYLE_BOLD
        } else {
            FONT_STYLE_REGULAR
        };
        if GdipCreateFont(fam, size_px, style, UNIT_PIXEL, &mut font) != 0 || font.is_null() {
            GdipDeleteFontFamily(fam);
            return;
        }
        let mut fmt: GpStringFormat = ptr::null_mut();
        GdipCreateStringFormat(0, 0, &mut fmt);
        if !fmt.is_null() {
            GdipSetStringFormatAlign(
                fmt,
                if align == TextAlign::Center {
                    STRING_ALIGN_CENTER
                } else {
                    STRING_ALIGN_NEAR
                },
            );
            GdipSetStringFormatLineAlign(fmt, STRING_ALIGN_CENTER);
            GdipSetStringFormatTrimming(fmt, STRING_TRIMMING_ELLIPSIS_CHAR);
        }
        let layout = GDIP_RECTF::new(rect.x, rect.y, rect.w, rect.h);
        let brush = make_brush(color);
        let text_w: Vec<u16> = content.encode_utf16().collect();
        GdipDrawString(
            g,
            text_w.as_ptr(),
            text_w.len() as i32,
            font,
            &layout,
            fmt,
            brush,
        );
        GdipDeleteBrush(brush);
        if !fmt.is_null() {
            GdipDeleteStringFormat(fmt);
        }
        GdipDeleteFont(font);
        GdipDeleteFontFamily(fam);
    }
}
