use super::super::ffi::*;
use super::super::view::RectF;
use super::{
    fill_circle, fill_round_rect, make_brush, make_pen, polygon, polyline, round_path,
    stroke_round_rect, CirclePaint, StrokeStyle,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icon {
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

#[derive(Clone, Copy)]
pub(super) struct IconPaint {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) box_size: f32,
    pub(super) color: u32,
}

pub(super) fn draw_icon(g: GpGraphics, icon: Icon, paint: IconPaint) {
    let unit = paint.box_size / 20.0; // 以 20px 网格为设计基准
    unsafe {
        match icon {
            Icon::Pause => draw_pause(g, paint, unit),
            Icon::Play => draw_play(g, paint, unit),
            Icon::Trash => draw_trash(g, paint, unit),
            Icon::Home => draw_home(g, paint, unit),
            Icon::Mic => draw_mic(g, paint, unit),
            Icon::MicOff => draw_mic_off(g, paint, unit),
            Icon::Close => draw_close(g, paint, unit),
            Icon::ChevronDown => draw_chevron_down(g, paint, unit),
            Icon::Camera => draw_camera(g, paint, unit),
            Icon::Check => draw_check(g, paint, unit),
        }
    }
}

unsafe fn draw_pause(g: GpGraphics, paint: IconPaint, unit: f32) {
    let bar_w = 3.6 * unit;
    let bar_h = 13.0 * unit;
    fill_round_rect(
        g,
        &RectF::new(paint.cx - 5.4 * unit, paint.cy - bar_h / 2.0, bar_w, bar_h),
        1.6 * unit,
        paint.color,
    );
    fill_round_rect(
        g,
        &RectF::new(paint.cx + 1.8 * unit, paint.cy - bar_h / 2.0, bar_w, bar_h),
        1.6 * unit,
        paint.color,
    );
}

unsafe fn draw_play(g: GpGraphics, paint: IconPaint, unit: f32) {
    let path = polygon(&[
        (paint.cx - 4.6 * unit, paint.cy - 7.0 * unit),
        (paint.cx + 6.8 * unit, paint.cy),
        (paint.cx - 4.6 * unit, paint.cy + 7.0 * unit),
    ]);
    if !path.is_null() {
        let brush = make_brush(paint.color);
        GdipFillPath(g, brush, path);
        GdipDeleteBrush(brush);
        GdipDeletePath(path);
    }
}

unsafe fn draw_trash(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 1.6 * unit);
    // 桶盖
    GdipDrawLine(
        g,
        pen,
        paint.cx - 7.0 * unit,
        paint.cy - 4.6 * unit,
        paint.cx + 7.0 * unit,
        paint.cy - 4.6 * unit,
    );
    // 提手
    let handle = round_path(
        &RectF::new(
            paint.cx - 2.4 * unit,
            paint.cy - 7.6 * unit,
            4.8 * unit,
            4.0 * unit,
        ),
        1.4 * unit,
    );
    if !handle.is_null() {
        GdipDrawPath(g, pen, handle);
        GdipDeletePath(handle);
    }
    // 桶身
    let body = polyline(&[
        (paint.cx - 4.8 * unit, paint.cy - 2.6 * unit),
        (paint.cx - 4.0 * unit, paint.cy + 7.0 * unit),
        (paint.cx + 4.0 * unit, paint.cy + 7.0 * unit),
        (paint.cx + 4.8 * unit, paint.cy - 2.6 * unit),
    ]);
    if !body.is_null() {
        GdipDrawPath(g, pen, body);
        GdipDeletePath(body);
    }
    // 内部两条竖线
    GdipDrawLine(
        g,
        pen,
        paint.cx - 1.8 * unit,
        paint.cy - 0.6 * unit,
        paint.cx - 1.4 * unit,
        paint.cy + 4.8 * unit,
    );
    GdipDrawLine(
        g,
        pen,
        paint.cx + 1.8 * unit,
        paint.cy - 0.6 * unit,
        paint.cx + 1.4 * unit,
        paint.cy + 4.8 * unit,
    );
    GdipDeletePen(pen);
}

unsafe fn draw_home(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 1.7 * unit);
    let roof = polyline(&[
        (paint.cx - 7.6 * unit, paint.cy - 0.4 * unit),
        (paint.cx, paint.cy - 7.2 * unit),
        (paint.cx + 7.6 * unit, paint.cy - 0.4 * unit),
    ]);
    if !roof.is_null() {
        GdipDrawPath(g, pen, roof);
        GdipDeletePath(roof);
    }
    let body = polyline(&[
        (paint.cx - 5.4 * unit, paint.cy + 0.6 * unit),
        (paint.cx - 5.4 * unit, paint.cy + 7.0 * unit),
        (paint.cx + 5.4 * unit, paint.cy + 7.0 * unit),
        (paint.cx + 5.4 * unit, paint.cy + 0.6 * unit),
    ]);
    if !body.is_null() {
        GdipDrawPath(g, pen, body);
        GdipDeletePath(body);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_mic(g: GpGraphics, paint: IconPaint, unit: f32) {
    draw_mic_body(g, paint, unit);
}

unsafe fn draw_mic_off(g: GpGraphics, paint: IconPaint, unit: f32) {
    draw_mic_body(g, paint, unit);
    // 静音：一条斜线贯穿
    let pen = make_pen(paint.color, 1.8 * unit);
    GdipDrawLine(
        g,
        pen,
        paint.cx - 7.2 * unit,
        paint.cy + 7.2 * unit,
        paint.cx + 7.2 * unit,
        paint.cy - 7.2 * unit,
    );
    GdipDeletePen(pen);
}

unsafe fn draw_mic_body(g: GpGraphics, paint: IconPaint, unit: f32) {
    // 话筒本体：圆角胶囊
    fill_round_rect(
        g,
        &RectF::new(
            paint.cx - 2.9 * unit,
            paint.cy - 7.4 * unit,
            5.8 * unit,
            9.4 * unit,
        ),
        2.9 * unit,
        paint.color,
    );
    let pen = make_pen(paint.color, 1.6 * unit);
    // 拾音外框（下半圆弧）
    GdipDrawArc(
        g,
        pen,
        paint.cx - 5.4 * unit,
        paint.cy - 4.2 * unit,
        10.8 * unit,
        10.8 * unit,
        0.0,
        180.0,
    );
    // 支架与底座
    GdipDrawLine(
        g,
        pen,
        paint.cx,
        paint.cy + 6.4 * unit,
        paint.cx,
        paint.cy + 8.4 * unit,
    );
    GdipDrawLine(
        g,
        pen,
        paint.cx - 2.6 * unit,
        paint.cy + 8.4 * unit,
        paint.cx + 2.6 * unit,
        paint.cy + 8.4 * unit,
    );
    GdipDeletePen(pen);
}

unsafe fn draw_close(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 1.7 * unit);
    GdipDrawLine(
        g,
        pen,
        paint.cx - 5.2 * unit,
        paint.cy - 5.2 * unit,
        paint.cx + 5.2 * unit,
        paint.cy + 5.2 * unit,
    );
    GdipDrawLine(
        g,
        pen,
        paint.cx - 5.2 * unit,
        paint.cy + 5.2 * unit,
        paint.cx + 5.2 * unit,
        paint.cy - 5.2 * unit,
    );
    GdipDeletePen(pen);
}

unsafe fn draw_chevron_down(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 1.7 * unit);
    let chevron = polyline(&[
        (paint.cx - 4.0 * unit, paint.cy - 1.8 * unit),
        (paint.cx, paint.cy + 2.0 * unit),
        (paint.cx + 4.0 * unit, paint.cy - 1.8 * unit),
    ]);
    if !chevron.is_null() {
        GdipDrawPath(g, pen, chevron);
        GdipDeletePath(chevron);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_camera(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 1.6 * unit);
    // 机身
    stroke_round_rect(
        g,
        &RectF::new(
            paint.cx - 8.0 * unit,
            paint.cy - 4.6 * unit,
            12.6 * unit,
            9.2 * unit,
        ),
        StrokeStyle {
            radius: 2.4 * unit,
            width: 1.6 * unit,
            color: paint.color,
        },
    );
    // 镜头
    fill_circle(
        g,
        CirclePaint {
            cx: paint.cx - 1.6 * unit,
            cy: paint.cy,
            radius: 2.6 * unit,
            color: paint.color,
        },
    );
    // 取景器凸起
    let bump = polyline(&[
        (paint.cx + 4.6 * unit, paint.cy - 3.0 * unit),
        (paint.cx + 7.8 * unit, paint.cy - 3.0 * unit),
        (paint.cx + 7.8 * unit, paint.cy + 3.0 * unit),
    ]);
    if !bump.is_null() {
        GdipDrawPath(g, pen, bump);
        GdipDeletePath(bump);
    }
    GdipDeletePen(pen);
}

unsafe fn draw_check(g: GpGraphics, paint: IconPaint, unit: f32) {
    let pen = make_pen(paint.color, 2.0 * unit);
    let path = polyline(&[
        (paint.cx - 4.6 * unit, paint.cy + 0.4 * unit),
        (paint.cx - 1.2 * unit, paint.cy + 3.8 * unit),
        (paint.cx + 4.8 * unit, paint.cy - 3.6 * unit),
    ]);
    if !path.is_null() {
        GdipDrawPath(g, pen, path);
        GdipDeletePath(path);
    }
    GdipDeletePen(pen);
}
