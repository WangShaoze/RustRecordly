use super::{menu_snapshot, BarMode, BarView};

const BAR_HEIGHT: f32 = 52.0;
const BTN: f32 = 36.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const DIVIDER_SPACE: f32 = 8.0;
/// 下拉菜单：与胶囊的间距 / 每项高度 / 上下内边距 / 左右内边距 / 最小宽度
const MENU_GAP: f32 = 6.0;
const MENU_ITEM_H: f32 = 34.0;
const MENU_PAD_V: f32 = 6.0;
const MENU_PAD_H: f32 = 6.0;
const MENU_MIN_W: f32 = 260.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarAction {
    Pause,
    Home,
    Discard,
    Stop,
    /// 待机态红色录制圆钮：直接开始录制
    Record,
    /// 待机态录制源：展开显示器 / 窗口菜单
    Source,
    /// 待机态麦克风：展开音频设备菜单（麦克风 + 电脑音频同一入口）
    Mic,
    /// 待机态摄像头：展开摄像头设备菜单
    Camera,
    /// 待机态倒计时切换
    Countdown,
    /// 待机态关闭悬浮条（回到主窗口）
    Close,
    /// 下拉菜单项（索引对应 MenuState.entries）
    MenuPick(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct RectF {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) w: f32,
    pub(crate) h: f32,
}

impl RectF {
    pub(crate) const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub(crate) fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub(crate) fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub(crate) fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

pub(crate) struct Slot {
    pub(crate) action: BarAction,
    pub(crate) rect: RectF,
}

/// 展开的菜单：面板矩形 + 每一项的矩形（与 MenuState.entries 一一对应）
pub(crate) struct MenuLayout {
    pub(crate) panel: RectF,
    pub(crate) items: Vec<RectF>,
}

pub(crate) struct Layout {
    /// 窗口宽高（含阴影留白，逻辑像素）
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// 胶囊本体矩形
    pub(crate) pill: RectF,
    pub(crate) slots: Vec<Slot>,
    pub(crate) dividers: Vec<f32>,
    pub(crate) timer: Option<RectF>,
    pub(crate) hint: Option<RectF>,
    pub(crate) source: Option<RectF>,
    /// 倒计时圆/待机红点/封装转圈共用的方形区域
    pub(crate) glyph: Option<RectF>,
    /// 展开中的下拉菜单（胶囊上方）
    pub(crate) menu: Option<MenuLayout>,
}

struct PillBuilder {
    x: f32,
    slots: Vec<Slot>,
    dividers: Vec<f32>,
    timer: Option<RectF>,
    hint: Option<RectF>,
    source: Option<RectF>,
    glyph: Option<RectF>,
}

impl PillBuilder {
    fn new() -> Self {
        Self {
            x: PAD,
            slots: Vec::new(),
            dividers: Vec::new(),
            timer: None,
            hint: None,
            source: None,
            glyph: None,
        }
    }

    fn push_button(&mut self, action: BarAction) {
        let btn_top = (BAR_HEIGHT - BTN) / 2.0;
        self.slots.push(Slot {
            action,
            rect: RectF::new(self.x, btn_top, BTN, BTN),
        });
        self.x += BTN + GAP;
    }

    fn push_divider(&mut self) {
        self.x += DIVIDER_SPACE;
        self.dividers.push(self.x + 0.5);
        self.x += 1.0 + DIVIDER_SPACE;
    }

    fn finish(self) -> Layout {
        let pill_w = self.x + PAD;
        Layout {
            width: pill_w,
            height: BAR_HEIGHT,
            pill: RectF::new(0.0, 0.0, pill_w, BAR_HEIGHT),
            slots: self.slots,
            dividers: self.dividers,
            timer: self.timer,
            hint: self.hint,
            source: self.source,
            glyph: self.glyph,
            menu: None,
        }
    }
}

/// 按状态生成胶囊布局（逻辑像素，原点为窗口左上角）
pub(crate) fn layout_for(view: BarView) -> Layout {
    let mut builder = PillBuilder::new();
    match view.mode {
        BarMode::Active { .. } => layout_active(&mut builder),
        BarMode::Countdown(_) => layout_countdown(&mut builder),
        BarMode::Stopping => layout_stopping(&mut builder),
        BarMode::Idle => layout_idle(&mut builder),
    }
    let mut layout = builder.finish();
    attach_menu(view, &mut layout);
    layout
}

fn layout_active(builder: &mut PillBuilder) {
    // [停止] [计时] | [暂停] [丢弃] | [主界面]
    builder.push_button(BarAction::Stop);
    builder.timer = Some(RectF::new(builder.x, 0.0, 56.0, BAR_HEIGHT));
    builder.x += 56.0 + GAP;
    builder.push_divider();
    builder.push_button(BarAction::Pause);
    builder.push_button(BarAction::Discard);
    builder.push_divider();
    builder.push_button(BarAction::Home);
    builder.x -= GAP;
}

fn layout_countdown(builder: &mut PillBuilder) {
    let btn_top = (BAR_HEIGHT - BTN) / 2.0;
    builder.glyph = Some(RectF::new(builder.x, btn_top, BTN, BTN));
    builder.x += BTN + 10.0;
    builder.hint = Some(RectF::new(builder.x, 0.0, 158.0, BAR_HEIGHT));
    builder.x += 158.0;
}

fn layout_stopping(builder: &mut PillBuilder) {
    builder.glyph = Some(RectF::new(
        builder.x + 2.0,
        (BAR_HEIGHT - 18.0) / 2.0,
        18.0,
        18.0,
    ));
    builder.x += 20.0 + 10.0;
    builder.hint = Some(RectF::new(builder.x, 0.0, 132.0, BAR_HEIGHT));
    builder.x += 132.0;
}

fn layout_idle(builder: &mut PillBuilder) {
    // 对齐原版 HUD：
    // [录制圆钮][选择录制来源 ▾] │ [音频][摄像头] │ [倒计时] │ [主页][关闭]
    let btn_top = (BAR_HEIGHT - BTN) / 2.0;
    let record = RectF::new(builder.x, btn_top, BTN, BTN);
    builder.glyph = Some(record);
    builder.slots.push(Slot {
        action: BarAction::Record,
        rect: record,
    });
    builder.x += BTN + GAP;
    let source = RectF::new(builder.x, 0.0, 132.0, BAR_HEIGHT);
    builder.source = Some(source);
    builder.slots.push(Slot {
        action: BarAction::Source,
        rect: source,
    });
    builder.x += 132.0 + GAP;
    builder.push_divider();
    // 麦克风与系统声音共用一个入口（菜单里同时有设备列表和「电脑音频」）
    builder.push_button(BarAction::Mic);
    builder.push_button(BarAction::Camera);
    builder.push_divider();
    let countdown = RectF::new(builder.x, btn_top, 46.0, BTN);
    builder.slots.push(Slot {
        action: BarAction::Countdown,
        rect: countdown,
    });
    builder.x += 46.0;
    builder.push_divider();
    builder.push_button(BarAction::Home);
    builder.push_button(BarAction::Close);
    builder.x -= GAP;
}

fn attach_menu(view: BarView, layout: &mut Layout) {
    // 下拉菜单在胶囊上方展开（原版 HUD 贴屏幕底部，向上弹出不会出屏）
    let (kind, entries) = menu_snapshot();
    if kind.is_none() || entries.is_empty() || !matches!(view.mode, BarMode::Idle) {
        return;
    }
    let panel_h = entries.len() as f32 * MENU_ITEM_H + MENU_PAD_V * 2.0;
    let panel_w = layout.width.max(MENU_MIN_W);
    let shift = panel_h + MENU_GAP;
    shift_pill(layout, shift);
    layout.menu = Some(MenuLayout {
        panel: RectF::new(0.0, 0.0, panel_w, panel_h),
        items: menu_items(entries.len(), panel_w),
    });
    layout.width = panel_w.max(layout.width);
    layout.height = shift + BAR_HEIGHT;
}

fn shift_pill(layout: &mut Layout, shift: f32) {
    layout.pill.y += shift;
    for slot in &mut layout.slots {
        slot.rect.y += shift;
    }
    for rect in [
        &mut layout.timer,
        &mut layout.hint,
        &mut layout.source,
        &mut layout.glyph,
    ] {
        if let Some(rect) = rect.as_mut() {
            rect.y += shift;
        }
    }
}

fn menu_items(count: usize, panel_w: f32) -> Vec<RectF> {
    (0..count)
        .map(|i| {
            RectF::new(
                MENU_PAD_H,
                MENU_PAD_V + i as f32 * MENU_ITEM_H,
                panel_w - MENU_PAD_H * 2.0,
                MENU_ITEM_H,
            )
        })
        .collect()
}

/// 命中测试：返回被点中的按钮或菜单项（逻辑像素坐标）
pub(crate) fn hit_test(layout: &Layout, px: f32, py: f32) -> Option<BarAction> {
    if let Some(menu) = &layout.menu {
        for (i, rect) in menu.items.iter().enumerate() {
            if rect.contains(px, py) {
                return Some(BarAction::MenuPick(i));
            }
        }
    }
    layout
        .slots
        .iter()
        .find(|slot| slot.rect.contains(px, py))
        .map(|slot| slot.action)
}
