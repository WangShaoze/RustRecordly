// ---------------- GDI+ 渲染：胶囊 HUD ----------------
//
// 为什么用 GDI+ 而不是纯 GDI：
//   纯 GDI 的 RoundRect/文字都没有抗锯齿，圆角胶囊会有明显锯齿；GDI+ 支持
//   SmoothingModeAntiAlias，配合 32 位 DIB 双缓冲可以画出干净的圆角、
//   矢量图标与平滑文本，最后一次性 BitBlt 到窗口 DC。

mod content;
mod icons;

use super::ffi::*;
use super::view::{palette, BarAction, BarView, Layout, RectF, ThemeKind};
use std::ptr;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub(crate) struct DrawContext<'a> {
    pub(crate) target: HDC,
    pub(crate) layout: &'a Layout,
    pub(crate) view: BarView,
    pub(crate) scale: f32,
    pub(crate) hover: Option<BarAction>,
}

/// 把一帧画到窗口 DC。
///
/// 窗口是不透明窗口 + `SetWindowRgn` 圆角区域（这是本项目验证过
/// 「能被 WDA_EXCLUDEFROMCAPTURE 真正从录屏剔除」的窗口形态，
/// 分层窗口在本机不会被合成到桌面，故不再使用）。
pub(crate) fn paint(context: DrawContext<'_>) {
    let target = context.target;
    let w = (context.layout.width * context.scale).round().max(1.0) as i32;
    let h = (context.layout.height * context.scale).round().max(1.0) as i32;
    unsafe {
        let mem = CreateCompatibleDC(target);
        let info = bitmap_info(w, h);
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let bmp = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(mem);
            return;
        }
        let old = SelectObject(mem, bmp);
        let mut graphics: GpGraphics = ptr::null_mut();
        if GdipCreateFromHDC(mem, &mut graphics) == 0 && !graphics.is_null() {
            GdipSetSmoothingMode(graphics, SMOOTHING_MODE_ANTIALIAS);
            GdipSetTextRenderingHint(graphics, TEXT_RENDERING_ANTIALIAS);
            GdipSetPixelOffsetMode(graphics, PIXEL_OFFSET_HIGH_QUALITY);
            // 先用底色铺满，避免圆角边缘的抗锯齿像素与黑色背景混合出现暗边
            GdipGraphicsClear(graphics, palette(ThemeKind::current()).bar_bg);
            content::draw_content(graphics, &context);
            GdipDeleteGraphics(graphics);
        }
        // 双缓冲：内存 DIB 画完再一次 BitBlt 到窗口 DC，避免闪烁
        BitBlt(target, 0, 0, w, h, mem, 0, 0, 0x00CC_0020); // SRCCOPY
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}

fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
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
    }
}

// ---------------- 基础图元 ----------------

pub(super) fn scaled(rect: RectF, scale: f32) -> RectF {
    RectF::new(
        rect.x * scale,
        rect.y * scale,
        rect.w * scale,
        rect.h * scale,
    )
}

pub(super) unsafe fn make_brush(color: u32) -> GpBrush {
    let mut brush: GpBrush = ptr::null_mut();
    GdipCreateSolidFill(color, &mut brush);
    brush
}

pub(super) unsafe fn make_pen(color: u32, width: f32) -> GpPen {
    let mut pen: GpPen = ptr::null_mut();
    GdipCreatePen1(color, width, UNIT_PIXEL, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LINE_CAP_ROUND);
        GdipSetPenEndCap(pen, LINE_CAP_ROUND);
        GdipSetPenLineJoin(pen, LINE_JOIN_ROUND);
    }
    pen
}

pub(super) unsafe fn round_path(rect: &RectF, radius: f32) -> GpPath {
    let mut path: GpPath = ptr::null_mut();
    if GdipCreatePath(FILL_MODE_WINDING, &mut path) != 0 || path.is_null() {
        return ptr::null_mut();
    }
    let diameter = (radius * 2.0).min(rect.w).min(rect.h);
    let (left, top, right, bottom) = (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h);
    GdipAddPathArc(path, left, top, diameter, diameter, 180.0, 90.0);
    GdipAddPathArc(path, right - diameter, top, diameter, diameter, 270.0, 90.0);
    GdipAddPathArc(
        path,
        right - diameter,
        bottom - diameter,
        diameter,
        diameter,
        0.0,
        90.0,
    );
    GdipAddPathArc(
        path,
        left,
        bottom - diameter,
        diameter,
        diameter,
        90.0,
        90.0,
    );
    GdipClosePathFigure(path);
    path
}

pub(super) unsafe fn fill_round_rect(g: GpGraphics, rect: &RectF, radius: f32, color: u32) {
    let path = round_path(rect, radius);
    if path.is_null() {
        return;
    }
    let brush = make_brush(color);
    GdipFillPath(g, brush, path);
    GdipDeleteBrush(brush);
    GdipDeletePath(path);
}

pub(super) struct StrokeStyle {
    pub(super) radius: f32,
    pub(super) width: f32,
    pub(super) color: u32,
}

pub(super) unsafe fn stroke_round_rect(g: GpGraphics, rect: &RectF, style: StrokeStyle) {
    let path = round_path(rect, style.radius);
    if path.is_null() {
        return;
    }
    let pen = make_pen(style.color, style.width);
    GdipDrawPath(g, pen, path);
    GdipDeletePen(pen);
    GdipDeletePath(path);
}

pub(super) struct CirclePaint {
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) radius: f32,
    pub(super) color: u32,
}

pub(super) unsafe fn fill_circle(g: GpGraphics, circle: CirclePaint) {
    let rect = RectF::new(
        circle.cx - circle.radius,
        circle.cy - circle.radius,
        circle.radius * 2.0,
        circle.radius * 2.0,
    );
    let path = round_path(&rect, circle.radius);
    if path.is_null() {
        return;
    }
    let brush = make_brush(circle.color);
    GdipFillPath(g, brush, path);
    GdipDeleteBrush(brush);
    GdipDeletePath(path);
}

pub(super) unsafe fn polyline(points: &[(f32, f32)]) -> GpPath {
    let mut path: GpPath = ptr::null_mut();
    if GdipCreatePath(FILL_MODE_WINDING, &mut path) != 0 || path.is_null() || points.is_empty() {
        return ptr::null_mut();
    }
    for pair in points.windows(2) {
        GdipAddPathLine(path, pair[0].0, pair[0].1, pair[1].0, pair[1].1);
    }
    path
}

pub(super) unsafe fn polygon(points: &[(f32, f32)]) -> GpPath {
    let path = polyline(points);
    if path.is_null() {
        return path;
    }
    GdipClosePathFigure(path);
    path
}

/// 封装中的转圈指示器（300° 圆弧 + 圆头）
pub(super) unsafe fn spinner(g: GpGraphics, circle: CirclePaint, scale: f32) {
    let angle = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() % 1200)
        .unwrap_or(0) as f32)
        / 1200.0
        * 360.0;
    let pen = make_pen(circle.color, 2.2 * scale);
    let radius = circle.radius - 1.2 * scale;
    GdipDrawArc(
        g,
        pen,
        circle.cx - radius,
        circle.cy - radius,
        radius * 2.0,
        radius * 2.0,
        angle,
        280.0,
    );
    GdipDeletePen(pen);
}

// ---------------- 文本 ----------------

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TextAlign {
    Near,
    Center,
}

pub(super) struct TextStyle<'a> {
    pub(super) size_px: f32,
    pub(super) family: &'a str,
    pub(super) bold: bool,
    pub(super) color: u32,
    pub(super) align: TextAlign,
}

/// 用 GDI+ 绘制单行文本（垂直居中，可选水平居中）
pub(super) fn text(g: GpGraphics, content: &str, rect: &RectF, style: TextStyle<'_>) {
    unsafe {
        let family = create_font_family(style.family);
        if family.is_null() {
            return;
        }
        let font = create_font(family, style.size_px, style.bold);
        if font.is_null() {
            GdipDeleteFontFamily(family);
            return;
        }
        let format = create_string_format(style.align);
        let layout = GDIP_RECTF::new(rect.x, rect.y, rect.w, rect.h);
        let brush = make_brush(style.color);
        let text_w: Vec<u16> = content.encode_utf16().collect();
        GdipDrawString(
            g,
            text_w.as_ptr(),
            text_w.len() as i32,
            font,
            &layout,
            format,
            brush,
        );
        GdipDeleteBrush(brush);
        if !format.is_null() {
            GdipDeleteStringFormat(format);
        }
        GdipDeleteFont(font);
        GdipDeleteFontFamily(family);
    }
}

unsafe fn create_font_family(requested: &str) -> GpFontFamily {
    let mut family: GpFontFamily = ptr::null_mut();
    if GdipCreateFontFamilyFromName(wide(requested).as_ptr(), ptr::null_mut(), &mut family) != 0
        || family.is_null()
    {
        // 字体缺失时退回系统 UI 字体，保证文字一定能画出来
        if GdipCreateFontFamilyFromName(wide("Segoe UI").as_ptr(), ptr::null_mut(), &mut family)
            != 0
            || family.is_null()
        {
            return ptr::null_mut();
        }
    }
    family
}

unsafe fn create_font(family: GpFontFamily, size_px: f32, bold: bool) -> GpFont {
    let mut font: GpFont = ptr::null_mut();
    let style = if bold {
        FONT_STYLE_BOLD
    } else {
        FONT_STYLE_REGULAR
    };
    if GdipCreateFont(family, size_px, style, UNIT_PIXEL, &mut font) != 0 || font.is_null() {
        return ptr::null_mut();
    }
    font
}

unsafe fn create_string_format(align: TextAlign) -> GpStringFormat {
    let mut format: GpStringFormat = ptr::null_mut();
    GdipCreateStringFormat(0, 0, &mut format);
    if !format.is_null() {
        let horizontal = if align == TextAlign::Center {
            STRING_ALIGN_CENTER
        } else {
            STRING_ALIGN_NEAR
        };
        GdipSetStringFormatAlign(format, horizontal);
        GdipSetStringFormatLineAlign(format, STRING_ALIGN_CENTER);
        GdipSetStringFormatTrimming(format, STRING_TRIMMING_ELLIPSIS_CHAR);
    }
    format
}
