use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::hash::Hash;
use std::rc::Rc;

use cpui::{Align, Bitmap, Color, Frame, Id, Rect, Response, Side, Sizing, Theme, Ui, Widget};
use cpui_render::Capture;

use super::ease_out;

const BACK: u32 = 1;
const FRONT: u32 = 2;
const SUB_BACK: u32 = 3;
const SUB_FRONT: u32 = 4;

#[derive(Clone, Copy)]
enum Kind {
    Dialog,
    Menu,
    Popover,
    Submenu,
}

struct Motion {
    open: f32,
    close: f32,
    initial_scale: f32,
    shrink: f32,
}

// 弹窗沿用 Winc 的卡片曲线。菜单采用小浮窗的时长，缩放幅度更小。
const DIALOG: Motion = Motion {
    open: 0.22,
    close: 0.15,
    initial_scale: 0.95,
    shrink: 0.02,
};
const MENU: Motion = Motion {
    open: 0.15,
    close: 0.11,
    initial_scale: 0.975,
    shrink: 0.012,
};

#[derive(Clone, Copy)]
struct Panel {
    id: Id,
    rect: Rect,
    radius: f32,
    shadow: Color,
    scrim: Option<Color>,
    motion: &'static Motion,
}

impl Panel {
    fn overlaps(&self, other: &Panel) -> bool {
        let overlap = self.rect.intersect(other.rect);
        overlap.w > 0. && overlap.h > 0.
    }
}

#[derive(Clone, Copy, Default)]
struct Layers<T> {
    main: T,
    submenu: T,
}

// 菜单可能来自任意深度的编辑块或文件行。只在本轮声明期间收集位置，
// 动画和像素保存在窗口自己的局部状态中，主窗口和设置窗口互不影响。
thread_local! {
    static PANELS: Cell<Option<Layers<Option<Panel>>>> = const { Cell::new(None) };
}

#[derive(Clone, Default)]
pub(crate) struct Popups(Rc<RefCell<Layers<Option<Card>>>>);

pub(crate) fn show(ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>)) -> Popups {
    let outer = PANELS.replace(Some(Layers::default()));
    draw(ui);
    let panels = PANELS.replace(outer).unwrap_or_default();
    let popups = ui.local("popup-motion", Popups::default);
    popups.0.borrow_mut().update(ui, panels);
    popups
}

// CPUI 继续负责定位、模态拦截、焦点和按键。只关掉面板自身的逐项淡入，
// 内容恢复原主题，文字、边框和图标最后作为一张卡片合成。
fn panel<'a, R>(
    ui: &mut Ui<'a>,
    declare: impl FnOnce(&mut Ui<'a>, Option<Theme>) -> Option<R>,
) -> Option<R> {
    let theme = ui.theme();
    if theme.motion <= 0. || PANELS.get().is_none() {
        return declare(ui, None);
    }
    let plain = Theme {
        motion: 0.,
        scrim: theme.scrim.alpha(0.),
        shadow: theme.shadow.alpha(0.),
        ..theme
    };
    ui.with_theme(plain, |ui| declare(ui, Some(theme)))
}

fn content<'a, R>(
    ui: &mut Ui<'a>,
    theme: Option<Theme>,
    kind: Kind,
    key: impl Hash,
    body: impl FnOnce(&mut Ui<'a>) -> R,
) -> R {
    let Some(theme) = theme else {
        return body(ui);
    };
    let result = ui.with_theme(theme, body);
    let tag = match kind {
        Kind::Submenu => SUB_FRONT,
        _ => FRONT,
    };
    let area = ui.key(("popup", key), |ui| {
        // 触发首帧测量，在同一帧内得到包含内边距的完整面板边界。
        let _ = ui.available_width();
        ui.custom_area(tag, Sizing::FILL, Sizing::FILL)
            .absolute()
            .inset(0)
            .pointer_events_none()
            .response()
    });
    let panel = Panel {
        id: area.id(),
        rect: area.rect(),
        radius: match kind {
            Kind::Dialog | Kind::Popover => theme.radius_lg,
            Kind::Menu | Kind::Submenu => theme.radius,
        },
        shadow: theme.shadow,
        scrim: matches!(kind, Kind::Dialog).then_some(theme.scrim),
        motion: match kind {
            Kind::Dialog => &DIALOG,
            _ => &MENU,
        },
    };
    let mut layers = PANELS.get().unwrap_or_default();
    match kind {
        Kind::Submenu => layers.submenu = Some(panel),
        _ => layers.main = Some(panel),
    }
    PANELS.set(Some(layers));
    result
}

pub(crate) struct Dialog<'u, 'a, T> {
    ui: &'u mut Ui<'a>,
    key: &'static str,
    title: T,
}

pub(crate) fn dialog<'u, 'a, T: Display>(
    ui: &'u mut Ui<'a>,
    key: &'static str,
    title: T,
) -> Dialog<'u, 'a, T> {
    Dialog { ui, key, title }
}

impl<'a, T: Display> Dialog<'_, 'a, T> {
    pub(crate) fn children<R>(self, body: impl FnOnce(&mut Ui<'a>) -> R) -> Option<R> {
        let Self { ui, key, title } = self;
        let mut body = Some(body);
        let mut result = None;
        draw_dialog(ui, key, &title, &mut |ui| {
            result = body.take().map(|draw| draw(ui));
        });
        result
    }
}

// 所有弹窗共用一份布局和动画代码，避免按每个闭包的类型重复编译进单文件程序。
fn draw_dialog<'a>(
    ui: &mut Ui<'a>,
    key: &'static str,
    title: &dyn Display,
    body: &mut dyn FnMut(&mut Ui<'a>),
) {
    panel(ui, |ui, theme| {
        ui.dialog(key)
            .title(title)
            .children(|ui| content(ui, theme, Kind::Dialog, key, body))
    });
}

pub(crate) fn context_menu<'a, R>(
    ui: &mut Ui<'a>,
    target: &Response,
    body: impl FnOnce(&mut Ui<'a>) -> R,
) -> Option<R> {
    panel(ui, |ui, theme| {
        ui.context_menu(target).children(|ui| {
            // 同一段落连续右击时重新测量锚点，不能把旧菜单留在新菜单下方。
            let at = ui.pointer().map(|(x, y)| (x.to_bits(), y.to_bits()));
            let origin = ui.local_mut(
                ("popup-origin", target.id()),
                || at,
                |origin| {
                    if target.secondary_clicked() {
                        *origin = at;
                    }
                    *origin
                },
            );
            content(ui, theme, Kind::Menu, (target.id(), origin), body)
        })
    })
}

// 让偏移作用于右键菜单本身，绘制、命中和无障碍区域一同移动。
struct CascadingMenu<'a, F, R> {
    target: &'a Response,
    body: F,
    choice: &'a mut Option<R>,
    width: &'a mut f32,
}

impl<F, R> Widget for CascadingMenu<'_, F, R>
where
    F: FnOnce(&mut Ui<'_>) -> R,
{
    fn show(self, ui: &mut Ui<'_>) -> Response {
        *self.choice = context_menu(ui, self.target, |ui| {
            let choice = (self.body)(ui);
            // 尚未测量时返回的是窗口宽度。菜单内边距左右各 4 像素。
            let width = ui.available_width() + 8.;
            if width <= ui.window_size().0 && width != *self.width {
                *self.width = width;
                // 放大字体或快捷键加宽菜单时，在同一帧按实测宽度重新定位。
                ui.key(("menu-width", width.to_bits()), |ui| ui.available_width());
            }
            choice
        });
        *self.target
    }
}

pub(crate) fn cascading_menu<R>(
    ui: &mut Ui<'_>,
    target: &Response,
    body: impl FnOnce(&mut Ui<'_>) -> R,
) -> Option<R> {
    let key = ("cascading-menu", target.id());
    let (mut x, mut width) = ui.local(key, || (0., 192.));
    if target.secondary_clicked()
        && let Some(point) = ui.pointer()
    {
        x = point.0;
    }
    let window = ui.window_size().0;
    let dx = menu_offset(x, width, window, ui.theme().text_scale);
    let mut choice = None;
    ui.add(CascadingMenu {
        target,
        body,
        choice: &mut choice,
        width: &mut width,
    })
    .offset(dx, 0.);
    if choice.is_some() {
        ui.local_mut(key, || (x, width), |last| *last = (x, width));
    }
    choice
}

// CPUI 优先在指针右侧展开，放不下时翻到左侧。只补足较宽一侧缺少的空间。
fn menu_offset(x: f32, width: f32, window: f32, scale: f32) -> f32 {
    let gap = 4.;
    let max = window - gap - width;
    if max <= gap {
        return 0.;
    }
    let start = if x > max && x - width >= gap {
        x - width
    } else {
        x
    };
    let left = start.clamp(gap, max);
    // 标准字号下最宽的插入子菜单约 228 像素，另留出面板间距和窗边距。
    let room = (236. * scale).min(max - gap);
    if left - gap > max - left {
        (room - (left - gap)).max(0.)
    } else {
        ((max - left) - room).min(0.)
    }
}

pub(crate) fn dropdown<'a, R>(
    ui: &mut Ui<'a>,
    target: &Response,
    side: Side,
    align: Align,
    body: impl FnOnce(&mut Ui<'a>) -> R,
) -> Option<R> {
    panel(ui, |ui, theme| {
        ui.dropdown_menu(target)
            .side(side)
            .align(align)
            .children(|ui| content(ui, theme, Kind::Menu, target.id(), body))
    })
}

pub(crate) fn popover<'a, R>(
    ui: &mut Ui<'a>,
    target: &Response,
    side: Side,
    body: impl FnOnce(&mut Ui<'a>) -> R,
) -> Option<R> {
    panel(ui, |ui, theme| {
        ui.popover(target)
            .side(side)
            .align(Align::End)
            .children(|ui| content(ui, theme, Kind::Popover, target.id(), body))
    })
}

pub(crate) fn submenu<'a, R>(
    ui: &mut Ui<'a>,
    label: &str,
    icon: &Bitmap,
    body: impl FnOnce(&mut Ui<'a>) -> R,
) -> Option<R> {
    panel(ui, |ui, theme| {
        ui.submenu(label)
            .icon(icon)
            .children(|ui| content(ui, theme, Kind::Submenu, label, body))
    })
}

impl Layers<Option<Card>> {
    fn update(&mut self, ui: &mut Ui<'_>, panels: Layers<Option<Panel>>) {
        if let Some(main) = panels.main
            && self.main.as_ref().is_none_or(|c| c.panel.id != main.id)
        {
            self.submenu = None;
        }
        update(ui, &mut self.main, panels.main, BACK);
        if self.main.is_some() {
            update(ui, &mut self.submenu, panels.submenu, SUB_BACK);
        } else {
            self.submenu = None;
        }
    }
}

fn update(ui: &mut Ui<'_>, slot: &mut Option<Card>, panel: Option<Panel>, tag: u32) {
    if let Some(panel) = panel {
        if slot.as_ref().is_some_and(|card| card.panel.id != panel.id) {
            *slot = None;
        }
        let card = slot.get_or_insert_with(|| Card::new(ui, panel));
        card.open(ui, panel);
    } else if let Some(card) = slot
        && !card.close(ui)
    {
        *slot = None;
    }
    if let Some(card) = slot {
        card.backdrop(ui, tag);
    }
}

struct Card {
    panel: Panel,
    size: (f32, f32),
    shown: f32,
    scale: f32,
    closing: Option<(f32, f32)>,
    base: Capture,
    image: Capture,
}

impl Card {
    fn new(ui: &mut Ui<'_>, panel: Panel) -> Self {
        ui.animate_with(panel.id, 0., ease_out(0.));
        Self {
            panel,
            size: ui.window_size(),
            shown: 0.,
            scale: panel.motion.initial_scale,
            closing: None,
            base: Capture::default(),
            image: Capture::default(),
        }
    }

    fn open(&mut self, ui: &mut Ui<'_>, panel: Panel) {
        self.panel = panel;
        self.size = ui.window_size();
        self.closing = None;
        let shown = ui.animate_with(panel.id, 1., ease_out(panel.motion.open));
        // 反向打开时从当前缩放比例继续，避免重置到入场起点。
        if self.shown < 1. {
            self.scale = 1. - (1. - self.scale) * (1. - shown) / (1. - self.shown);
            if shown == 1. {
                self.base = Capture::default();
            }
        }
        self.shown = shown;
    }

    fn close(&mut self, ui: &mut Ui<'_>) -> bool {
        if ui.theme().motion <= 0.
            || self.size != ui.window_size()
            || !self.image.covers(self.panel.rect, ui.scale_factor())
        {
            return false;
        }
        let (alpha, scale) = *self.closing.get_or_insert((self.shown, self.scale));
        let motion = self.panel.motion;
        self.shown = ui.animate_with(self.panel.id, 0., ease_out(motion.close));
        if self.shown <= 0. {
            return false;
        }
        self.scale = scale - motion.shrink * (1. - self.shown / alpha);
        true
    }

    fn backdrop(&self, ui: &mut Ui<'_>, tag: u32) {
        let Panel {
            rect,
            radius,
            shadow,
            scrim,
            ..
        } = self.panel;
        let (blur, offset, alpha) = if let Some(scrim) = scrim {
            // 对齐渲染器的八位透明度，避免缓出末尾为相同的颜色重绘整扇窗口。
            let opacity = (scrim.a * self.shown * 255.).round() / 255.;
            ui.stack().absolute().inset(0).bg(scrim.alpha(opacity));
            (40, 16, (shadow.a * 2.5).min(1.))
        } else {
            (16, 4, shadow.a)
        };
        let pad = (1. - self.scale) * 0.5;
        let r = rect.inset(rect.w * pad, rect.h * pad);
        ui.stack()
            .absolute()
            .left(r.x)
            .top(r.y)
            .w(r.w)
            .h(r.h)
            .rounded(radius * self.scale)
            .shadow(blur, offset, shadow.alpha(alpha * self.shown));
        if self.closing.is_some() || self.shown < 1. {
            ui.custom_area(tag, rect.w, rect.h)
                .absolute()
                .left(rect.x)
                .top(rect.y)
                .pointer_events_none();
        }
    }

    fn blend(&self, frame: &mut Frame<'_>) {
        frame.blend(&self.image, self.panel.radius, self.shown, self.scale);
    }

    fn behind(&mut self, frame: &mut Frame<'_>) {
        if self.closing.is_some() {
            self.blend(frame);
        } else if self.shown < 1. {
            frame.capture_into(self.panel.rect, &mut self.base);
        }
    }

    fn compose(&mut self, frame: &mut Frame<'_>, rect: Rect) {
        frame.capture_into(rect, &mut self.image);
        if self.shown < 1.
            && self.base.covers(rect, frame.scale())
            && self.image.covers(rect, frame.scale())
        {
            frame.restore(&self.base, Color::hex(0).alpha(0.));
            self.blend(frame);
        }
    }
}

impl Popups {
    pub(crate) fn paint(&self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        let Layers { main, submenu } = &mut *self.0.borrow_mut();
        let Some(main) = main else { return };
        match tag {
            BACK => main.behind(frame),
            FRONT => main.compose(frame, rect),
            _ => {}
        }
        let Some(submenu) = submenu else { return };
        // 窄窗的子菜单会盖住父菜单。必须等父菜单画完再取底图或叠加退场图，
        // 否则重叠部分会露出编辑器，关闭时又被父菜单截断。
        let behind = if main.closing.is_none() && main.panel.overlaps(&submenu.panel) {
            FRONT
        } else {
            SUB_BACK
        };
        if tag == behind {
            submenu.behind(frame);
        } else if tag == SUB_FRONT {
            submenu.compose(frame, rect);
        }
    }
}
