use super::super::super::ffi::*;
use super::super::super::view::BarAction;
use super::super::super::view::{MenuItemSnapshot, MenuLayout, Palette, RectF};
use super::super::icons::{draw_icon, Icon, IconPaint};
use super::super::{
    fill_round_rect, scaled, stroke_round_rect, text, DrawContext, StrokeStyle, TextAlign,
    TextStyle,
};

pub(super) struct MenuPaint<'a> {
    pub(super) layout: &'a MenuLayout,
    pub(super) entries: &'a [MenuItemSnapshot],
}

/// 画下拉菜单面板与菜单项
pub(super) fn draw(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    menu: MenuPaint<'_>,
) {
    let panel = scaled(menu.layout.panel, context.scale);
    unsafe {
        fill_round_rect(g, &panel, 12.0 * context.scale, palette.bar_bg);
        stroke_round_rect(
            g,
            &panel,
            StrokeStyle {
                radius: 12.0 * context.scale,
                width: 1.0 * context.scale,
                color: palette.border,
            },
        );
    }
    for (index, entry) in menu.entries.iter().enumerate() {
        let Some(item) = menu.layout.items.get(index) else {
            continue;
        };
        let item = MenuItemPaint {
            rect: scaled(*item, context.scale),
            entry,
            hovered: context.hover == Some(BarAction::MenuPick(index)),
        };
        draw_menu_item(g, context, palette, item);
    }
}

struct MenuItemPaint<'a> {
    rect: RectF,
    entry: &'a MenuItemSnapshot,
    hovered: bool,
}

fn draw_menu_item(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    item: MenuItemPaint<'_>,
) {
    unsafe {
        if item.hovered {
            fill_round_rect(g, &item.rect, 8.0 * context.scale, palette.hover);
        }
    }
    // 选中项加粗并在最右侧打勾；麦克风项保留一块实时电平条区域。
    let text_width = if item.entry.level.is_some() {
        item.rect.w - 112.0 * context.scale
    } else {
        item.rect.w - 36.0 * context.scale
    };
    let text_rect = RectF::new(
        item.rect.x + 10.0 * context.scale,
        item.rect.y,
        text_width.max(40.0 * context.scale),
        item.rect.h,
    );
    text(
        g,
        &item.entry.label,
        &text_rect,
        TextStyle {
            size_px: 12.5 * context.scale,
            family: "Microsoft YaHei UI",
            bold: item.entry.checked,
            color: palette.text,
            align: TextAlign::Near,
        },
    );
    draw_menu_meter(g, context, palette, &item);
    if item.entry.checked {
        draw_icon(
            g,
            Icon::Check,
            IconPaint {
                cx: item.rect.x + item.rect.w - 14.0 * context.scale,
                cy: item.rect.cy(),
                box_size: 16.0 * context.scale,
                color: palette.accent,
            },
        );
    }
}

fn draw_menu_meter(
    g: GpGraphics,
    context: &DrawContext<'_>,
    palette: &Palette,
    item: &MenuItemPaint<'_>,
) {
    let Some(level) = item.entry.level else {
        return;
    };
    let meter = RectF::new(
        item.rect.x + item.rect.w - 76.0 * context.scale,
        item.rect.cy() - 3.0 * context.scale,
        48.0 * context.scale,
        6.0 * context.scale,
    );
    let fill = RectF::new(meter.x, meter.y, meter.w * level.clamp(0.0, 1.0), meter.h);
    unsafe {
        fill_round_rect(g, &meter, 3.0 * context.scale, palette.divider);
        if fill.w > 0.5 * context.scale {
            fill_round_rect(g, &fill, 3.0 * context.scale, palette.accent);
        }
    }
}
