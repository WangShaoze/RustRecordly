// ---------------- GDI DC 辅助与悬浮条绘制 ----------------

use super::ffi::*;
use super::view::{format_time, BarMode, BarView, Layout};
use std::time::{SystemTime, UNIX_EPOCH};

/// GDI 绘制辅助：把字体/颜色/画刷临时选入 DC，绘制完成后恢复并释放
struct Dc<'a> {
    hdc: HDC,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> Dc<'a> {
    fn text(&self, text: &str, rect: RECT, size: i32, weight: i32, color: u32, format: u32) {
        unsafe {
            let face = wide("Microsoft YaHei UI");
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                face.as_ptr(),
            );
            let old_font = SelectObject(self.hdc, font);
            SetBkMode(self.hdc, TRANSPARENT_BK);
            SetTextColor(self.hdc, color);
            let wtxt = wide(text);
            let mut rc = rect;
            DrawTextW(
                self.hdc,
                wtxt.as_ptr(),
                (wtxt.len() - 1) as i32,
                &mut rc,
                format | DT_SINGLELINE,
            );
            SelectObject(self.hdc, old_font);
            DeleteObject(font);
        }
    }

    fn round_rect(&self, rect: RECT, radius: i32, fill: u32, border: u32) {
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(0, 0, border);
            let old_brush = SelectObject(self.hdc, brush);
            let old_pen = SelectObject(self.hdc, pen);
            RoundRect(
                self.hdc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    fn dot(&self, cx: i32, cy: i32, r: i32, color: u32) {
        unsafe {
            let brush = CreateSolidBrush(color);
            let old_brush = SelectObject(self.hdc, brush);
            // 实心圆点：必须把画笔换成 NULL_PEN，否则会被默认黑色描边盖住
            let old_pen = SelectObject(self.hdc, GetStockObject(NULL_PEN));
            Ellipse(self.hdc, cx - r, cy - r, cx + r, cy + r);
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
            DeleteObject(brush);
        }
    }

    fn ring(&self, cx: i32, cy: i32, r: i32, width: i32, color: u32) {
        unsafe {
            let old_brush = SelectObject(self.hdc, GetStockObject(NULL_BRUSH));
            let pen = CreatePen(0, width, color);
            let old_pen = SelectObject(self.hdc, pen);
            Ellipse(self.hdc, cx - r, cy - r, cx + r, cy + r);
            SelectObject(self.hdc, old_pen);
            SelectObject(self.hdc, old_brush);
            DeleteObject(pen);
        }
    }
}

pub(crate) fn draw_bar(hdc: HDC, w: i32, h: i32, view: BarView, hover: Option<usize>) {
    unsafe {
        // 双缓冲，避免逐帧闪烁
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem, bmp);

        // 深色 HUD 底
        let bg = CreateSolidBrush(rgb(21, 24, 32));
        // Rectangle 用当前画刷填充、当前画笔描边；先选 NULL_BRUSH 避免默认描边
        let old_pen = SelectObject(mem, GetStockObject(NULL_BRUSH));
        SelectObject(mem, bg);
        Rectangle(mem, 0, 0, w + 1, h + 1);
        SelectObject(mem, old_pen);
        DeleteObject(bg);

        let scale = (w as f32) / 400.0;
        let s = |v: f32| (v * scale).round() as i32;
        let d = Dc { hdc: mem, _marker: std::marker::PhantomData };

        // 顶部高光与描边
        d.round_rect(
            RECT::new(s(1.0), s(1.0), w - s(1.0), h - s(1.0)),
            s(18.0),
            rgb(23, 26, 35),
            rgb(52, 59, 74),
        );

        match view.mode {
            BarMode::Countdown(ms) => {
                let secs = ((ms + 999) / 1000).max(1) as i32;
                let cx = s(42.0);
                let cy = h / 2;
                d.ring(cx, cy, s(20.0), s(2.5).max(2), rgb(235, 238, 246));
                d.text(
                    &secs.to_string(),
                    RECT::new(cx - s(20.0), cy - s(16.0), cx + s(20.0), cy + s(16.0)),
                    s(22.0),
                    600,
                    rgb(245, 247, 252),
                    DT_CENTER | DT_VCENTER,
                );
                d.text(
                    "准备录制 · 点击取消",
                    RECT::new(s(76.0), 0, w - s(14.0), h),
                    s(16.0),
                    500,
                    rgb(232, 236, 244),
                    0x0000 | DT_VCENTER, // DT_LEFT|DT_VCENTER
                );
            }
            BarMode::Active { paused, elapsed_ms } => {
                let accent = if paused { rgb(255, 176, 32) } else { rgb(255, 59, 71) };
                let cy = h / 2;
                d.dot(s(26.0), cy, s(5.0), accent);
                d.text(
                    &format_time(elapsed_ms),
                    RECT::new(s(38.0), 0, s(130.0), h),
                    s(17.0),
                    600,
                    if paused { rgb(255, 198, 92) } else { rgb(242, 244, 248) },
                    0x0000 | DT_VCENTER,
                );

                let lay = Layout::new(scale);
                let btn = |rect: &RECT, label: &str, fill: u32, text_color: u32, hovered: bool| {
                    let bgc = if hovered {
                        if fill == rgb(38, 43, 54) { rgb(52, 59, 74) } else { rgb(255, 90, 96) }
                    } else {
                        fill
                    };
                    d.round_rect(
                        RECT::new(rect.left, rect.top, rect.right, rect.bottom),
                        s(10.0),
                        bgc,
                        bgc,
                    );
                    d.text(
                        label,
                        RECT::new(rect.left, rect.top, rect.right, rect.bottom),
                        s(15.0),
                        600,
                        text_color,
                        DT_CENTER | DT_VCENTER,
                    );
                };
                btn(
                    &lay.pause,
                    if paused { "继续" } else { "暂停" },
                    rgb(38, 43, 54),
                    if paused { rgb(255, 198, 92) } else { rgb(238, 241, 246) },
                    hover == Some(0),
                );
                btn(
                    &lay.open_main,
                    "主窗",
                    rgb(38, 43, 54),
                    rgb(238, 241, 246),
                    hover == Some(1),
                );
                btn(
                    &lay.discard,
                    "丢弃",
                    rgb(38, 43, 54),
                    rgb(255, 107, 112),
                    hover == Some(2),
                );
                btn(&lay.stop, "停止", rgb(229, 72, 77), rgb(255, 255, 255), hover == Some(3));
            }
            BarMode::Stopping => {
                let dots = (SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() / 350)
                    .unwrap_or(0)
                    % 4) as usize;
                let suffix = ".".repeat(dots);
                d.text(
                    &format!("正在封装视频{suffix}"),
                    RECT::new(0, 0, w, h),
                    s(16.0),
                    500,
                    rgb(232, 236, 244),
                    DT_CENTER | DT_VCENTER,
                );
            }
            BarMode::Idle => {
                d.text(
                    "准备录制",
                    RECT::new(0, 0, w, h),
                    s(16.0),
                    500,
                    rgb(160, 168, 182),
                    DT_CENTER | DT_VCENTER,
                );
            }
        }

        BitBlt(hdc, 0, 0, w, h, mem, 0, 0, 0x00CC_0020); // SRCCOPY
        SelectObject(mem, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}
