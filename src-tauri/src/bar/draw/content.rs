mod menu;

use self::menu::MenuPaint;
use super::super::ffi::*;
use super::super::view::{
    config, format_time, menu_snapshot, palette, source_text, BarAction, BarConfig, BarMode,
    Palette, RectF, ThemeKind,
};
use super::icons::{draw_icon, Icon, IconPaint};
use super::{
    fill_circle, fill_round_rect, scaled, spinner, stroke_round_rect, text, CirclePaint,
    DrawContext, StrokeStyle, TextAlign, TextStyle,
};

pub(super) fn draw_content(g: GpGraphics, context: &DrawContext<'_>) {
    let palette = palette(ThemeKind::current());
    draw_chrome(g, context, &palette);
    match context.view.mode {
        BarMode::Active { .. } => draw_active(g, context, &palette),
        BarMode::Countdown(ms) => draw_countdown(g, context, &palette, ms),
        BarMode::Stopping => draw_stopping(g, context, &palette),
        BarMode::Idle => draw_idle(g, context, &palette),
    }
}

fn draw_chrome(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    let pill = scaled(context.layout.pill, context.scale);
    let radius = pill.h / 2.0;
    unsafe {
        fill_round_rect(g, &pill, radius, palette.bar_bg);
        let paused = matches!(context.view.mode, BarMode::Active { paused: true, .. });
        let border = if paused {
            palette.warning
        } else {
            palette.border
        };
        let border_width = (if paused { 1.6 } else { 1.0 }) * context.scale;
        stroke_round_rect(
            g,
            &pill,
            StrokeStyle {
                radius,
                width: border_width,
                color: border,
            },
        );
        // 分隔线
        for dx in &context.layout.dividers {
            let rect = RectF::new(
                *dx * context.scale,
                pill.y + 14.0 * context.scale,
                context.scale.max(1.0),
                24.0 * context.scale,
            );
            fill_round_rect(g, &rect, 0.5 * context.scale, palette.divider);
        }
    }
}

fn draw_active(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    let BarMode::Active { paused, elapsed_ms } = context.view.mode else {
        return;
    };
    draw_stop(g, context, palette);
    if let Some(timer) = context.layout.timer {
        let timer_color = if paused {
            palette.warning
        } else {
            palette.danger
        };
        text(
            g,
            &format_time(elapsed_ms),
            &scaled(timer, context.scale),
            TextStyle {
                size_px: 15.0 * context.scale,
                family: "Consolas",
                bold: true,
                color: timer_color,
                align: TextAlign::Center,
            },
        );
    }
    draw_active_controls(g, context, palette, paused);
}

fn draw_stop(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    let Some(slot) = context
        .layout
        .slots
        .iter()
        .find(|slot| slot.action == BarAction::Stop)
    else {
        return;
    };
    let rect = scaled(slot.rect, context.scale);
    unsafe {
        if context.hover == Some(BarAction::Stop) {
            fill_round_rect(g, &rect, 10.0 * context.scale, palette.hover);
        }
        // 停止 = 实心圆角方块（原版用红色方块图标）
        let size = 15.0 * context.scale;
        let box_rect = RectF::new(rect.cx() - size / 2.0, rect.cy() - size / 2.0, size, size);
        fill_round_rect(g, &box_rect, 3.4 * context.scale, palette.danger);
    }
}

fn draw_active_controls(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, paused: bool) {
    let controls = [
        (
            BarAction::Pause,
            if paused { Icon::Play } else { Icon::Pause },
            palette.text,
        ),
        (BarAction::Discard, Icon::Trash, palette.text),
        (BarAction::Home, Icon::Home, palette.text),
    ];
    for (action, icon, tint) in controls {
        let Some(slot) = context
            .layout
            .slots
            .iter()
            .find(|slot| slot.action == action)
        else {
            continue;
        };
        let rect = scaled(slot.rect, context.scale);
        draw_active_control(
            g,
            context,
            palette,
            ActiveControl {
                action,
                icon,
                tint,
                rect,
            },
        );
    }
}

struct ActiveControl {
    action: BarAction,
    icon: Icon,
    tint: u32,
    rect: RectF,
}

fn draw_active_control(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    control: ActiveControl,
) {
    let hovered = context.hover == Some(control.action);
    unsafe {
        if hovered {
            let hover_bg = if control.action == BarAction::Discard {
                palette.danger_hover
            } else {
                palette.hover
            };
            fill_round_rect(g, &control.rect, 10.0 * context.scale, hover_bg);
        }
    }
    let color = if control.action == BarAction::Discard && hovered {
        palette.danger
    } else {
        control.tint
    };
    draw_icon(
        g,
        control.icon,
        IconPaint {
            cx: control.rect.cx(),
            cy: control.rect.cy(),
            box_size: 20.0 * context.scale,
            color,
        },
    );
}

fn draw_countdown(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, ms: u64) {
    let seconds = ms.div_ceil(1000).max(1) as i32;
    if let Some(glyph) = context.layout.glyph {
        let rect = scaled(glyph, context.scale);
        unsafe {
            fill_circle(
                g,
                CirclePaint {
                    cx: rect.cx(),
                    cy: rect.cy(),
                    radius: rect.w / 2.0,
                    color: palette.danger,
                },
            );
        }
        let number_rect = RectF::new(
            rect.x - 6.0 * context.scale,
            rect.y,
            rect.w + 12.0 * context.scale,
            rect.h,
        );
        text(
            g,
            &seconds.to_string(),
            &number_rect,
            TextStyle {
                size_px: 18.0 * context.scale,
                family: "Segoe UI",
                bold: true,
                color: 0xFFFF_FFFF,
                align: TextAlign::Center,
            },
        );
    }
    if let Some(hint) = context.layout.hint {
        text(
            g,
            "准备录制 · 点击取消",
            &scaled(hint, context.scale),
            TextStyle {
                size_px: 12.5 * context.scale,
                family: "Microsoft YaHei UI",
                bold: false,
                color: palette.text,
                align: TextAlign::Near,
            },
        );
    }
}

fn draw_stopping(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    if let Some(glyph) = context.layout.glyph {
        let rect = scaled(glyph, context.scale);
        unsafe {
            spinner(
                g,
                CirclePaint {
                    cx: rect.cx(),
                    cy: rect.cy(),
                    radius: rect.w / 2.0,
                    color: palette.accent,
                },
                context.scale,
            );
        }
    }
    if let Some(hint) = context.layout.hint {
        text(
            g,
            "正在封装视频…",
            &scaled(hint, context.scale),
            TextStyle {
                size_px: 12.5 * context.scale,
                family: "Microsoft YaHei UI",
                bold: false,
                color: palette.text,
                align: TextAlign::Near,
            },
        );
    }
}

fn draw_idle(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    let cfg = config().lock().unwrap().clone();
    draw_record_button(g, context, palette);
    draw_source(g, context, palette, &cfg);
    draw_idle_slots(g, context, palette, &cfg);
    // 下拉菜单（原版样式：白色圆角面板 + 选中打勾）
    if let Some(menu_layout) = &context.layout.menu {
        let entries = menu_snapshot().1;
        menu::draw(
            g,
            context,
            palette,
            MenuPaint {
                layout: menu_layout,
                entries: &entries,
            },
        );
    }
}

fn draw_record_button(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette) {
    let Some(glyph) = context.layout.glyph else {
        return;
    };
    // 录制圆钮：原版待机态的主操作，红色实心圆
    let rect = scaled(glyph, context.scale);
    unsafe {
        if context.hover == Some(BarAction::Record) {
            fill_round_rect(g, &rect, 10.0 * context.scale, palette.danger_hover);
        }
        fill_circle(
            g,
            CirclePaint {
                cx: rect.cx(),
                cy: rect.cy(),
                radius: 10.5 * context.scale,
                color: palette.danger,
            },
        );
    }
}

fn draw_source(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, cfg: &BarConfig) {
    let Some(source) = context.layout.source else {
        return;
    };
    // 录制源：文本 + 下拉箭头（悬停高亮整块）
    let rect = scaled(source, context.scale);
    unsafe {
        if context.hover == Some(BarAction::Source) {
            let background = RectF::new(
                rect.x,
                rect.y + 8.0 * context.scale,
                rect.w,
                rect.h - 16.0 * context.scale,
            );
            fill_round_rect(g, &background, 8.0 * context.scale, palette.hover);
        }
    }
    let text_rect = RectF::new(
        rect.x + 3.0 * context.scale,
        rect.y,
        rect.w - 18.0 * context.scale,
        rect.h,
    );
    text(
        g,
        &source_text(cfg),
        &text_rect,
        TextStyle {
            size_px: 12.5 * context.scale,
            family: "Microsoft YaHei UI",
            bold: false,
            color: palette.text,
            align: TextAlign::Near,
        },
    );
    draw_icon(
        g,
        Icon::ChevronDown,
        IconPaint {
            cx: rect.x + rect.w - 8.0 * context.scale,
            cy: rect.cy(),
            box_size: 14.0 * context.scale,
            color: palette.muted,
        },
    );
}

fn draw_idle_slots(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, cfg: &BarConfig) {
    for slot in &context.layout.slots {
        let idle_slot = IdleSlot {
            action: slot.action,
            rect: scaled(slot.rect, context.scale),
            cfg,
        };
        draw_idle_slot(g, context, palette, idle_slot);
    }
}

struct IdleSlot<'a> {
    action: BarAction,
    rect: RectF,
    cfg: &'a BarConfig,
}

fn draw_idle_slot(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, slot: IdleSlot<'_>) {
    if !matches!(
        slot.action,
        BarAction::Mic
            | BarAction::Camera
            | BarAction::Countdown
            | BarAction::Home
            | BarAction::Close
    ) {
        return;
    }
    if context.hover == Some(slot.action) {
        unsafe {
            fill_round_rect(g, &slot.rect, 10.0 * context.scale, palette.hover);
        }
    }
    match slot.action {
        BarAction::Mic => draw_mic_slot(g, context, palette, slot),
        BarAction::Camera => draw_camera_slot(g, context, palette, slot),
        BarAction::Countdown => draw_countdown_slot(g, context, palette, slot),
        BarAction::Home => draw_home_slot(g, context, palette, slot.rect),
        BarAction::Close => draw_close_slot(g, context, palette, slot.rect),
        _ => {}
    }
}

fn draw_mic_slot(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, slot: IdleSlot<'_>) {
    // 麦克风与系统声音共用一个入口：任一开启就算「有声音」
    let audio_on = slot.cfg.mic || slot.cfg.system_audio;
    let (icon, color) = if audio_on {
        (Icon::Mic, palette.text)
    } else {
        (Icon::MicOff, palette.muted)
    };
    draw_icon(
        g,
        icon,
        IconPaint {
            cx: slot.rect.cx(),
            cy: slot.rect.cy(),
            box_size: 20.0 * context.scale,
            color,
        },
    );
}

fn draw_camera_slot(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    slot: IdleSlot<'_>,
) {
    let color = if slot.cfg.camera {
        palette.accent
    } else {
        palette.muted
    };
    draw_icon(
        g,
        Icon::Camera,
        IconPaint {
            cx: slot.rect.cx(),
            cy: slot.rect.cy(),
            box_size: 20.0 * context.scale,
            color,
        },
    );
}

fn draw_countdown_slot(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    slot: IdleSlot<'_>,
) {
    let (label, color) = if slot.cfg.countdown == 0 {
        ("关".to_owned(), palette.muted)
    } else {
        (format!("{}s", slot.cfg.countdown), palette.text)
    };
    text(
        g,
        &label,
        &slot.rect,
        TextStyle {
            size_px: 12.0 * context.scale,
            family: "Segoe UI",
            bold: true,
            color,
            align: TextAlign::Center,
        },
    );
}

fn draw_home_slot(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, rect: RectF) {
    draw_icon(
        g,
        Icon::Home,
        IconPaint {
            cx: rect.cx(),
            cy: rect.cy(),
            box_size: 20.0 * context.scale,
            color: palette.text,
        },
    );
}

fn draw_close_slot(g: GpGraphics, context: &DrawContext<'_>, palette: &Palette, rect: RectF) {
    draw_icon(
        g,
        Icon::Close,
        IconPaint {
            cx: rect.cx(),
            cy: rect.cy(),
            box_size: 20.0 * context.scale,
            color: palette.muted,
        },
    );
}
