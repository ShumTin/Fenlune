use std::path::Path;

use cpui::{
    Align, Button, Element, FillRule, IconName, Painter, Path as Curve, Response, Scrollbar,
    StrokeStyle, Theme, Ui, accesskit::Role,
};

use crate::style::Palette;
use crate::workflow::{Command, file_menu};

pub(crate) const HEIGHT: f32 = 41.0;
const TAB_HEIGHT: f32 = 35.0;
const FLARE: f32 = 10.0;
const BUTTON: f32 = 30.0;
const CAPTION: f32 = 40.0;

pub(crate) struct TabInfo<'a> {
    pub id: u64,
    pub name: &'a str,
    pub path: Option<&'a Path>,
    pub dirty: bool,
    pub start: bool,
}

pub(crate) enum TitleAction {
    File(Command),
    NewTab,
    Activate(u64),
    Close(u64),
    CloseAll,
    Move(u64, u64),
    ToggleSidebar,
}

struct DragTab(u64);

pub(crate) fn title_bar(
    ui: &mut Ui<'_>,
    tabs: &[TabInfo<'_>],
    active: u64,
    sidebar_width: f32,
) -> Option<TitleAction> {
    let palette = Palette::get(ui);
    let width = ui.window_size().0;
    let compact = width < 600.0;
    let left = if compact {
        76.0
    } else {
        sidebar_width.max(156.0)
    };
    let room = width - left - 2.0 * BUTTON - 3.0 * CAPTION - 12.0;

    ui.stack()
        .w_fill()
        .h(HEIGHT)
        .bg(palette.chrome)
        .children(|ui| {
            ui.column().fill().justify_end().children(|ui| {
                ui.row().w_fill().h(1).bg(palette.edge);
            });
            if sidebar_width > 0. {
                ui.column()
                    .absolute()
                    .left(sidebar_width - 1.)
                    .inset_y(0)
                    .w(1)
                    .bg(palette.line);
            }
            ui.row().fill().items_center().drag_window().children(|ui| {
                let selected = tabs.iter().position(|tab| tab.id == active)?;
                let action = file_controls(ui, left, &tabs[selected]);
                let strip = tab_strip(ui, tabs, selected, room);
                let chosen = tab_controls(ui, tabs, active);
                ui.spacer();
                window_controls(ui);
                action.or(strip).or(chosen)
            })
        })
}

fn icon<'u, 'a>(ui: &'u mut Ui<'a>, label: &str, icon: IconName) -> Element<'u, 'a, Button> {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .tooltip(label)
}

fn controls(ui: &Ui<'_>) -> Theme {
    let palette = Palette::get(ui);
    Theme {
        foreground: palette.muted,
        muted: palette.mist,
        control_height: BUTTON,
        font_size: 16.0,
        ..ui.theme()
    }
}

fn file_controls(ui: &mut Ui<'_>, width: f32, tab: &TabInfo<'_>) -> Option<TitleAction> {
    let compact = width < 156.0;
    ui.row()
        .w(width)
        .h_fill()
        .items_center()
        .px(if compact { 8 } else { 12 })
        .gap(if compact { 0 } else { 4 })
        .children(|ui| {
            let mut action = file_menu(ui, tab).map(TitleAction::File);
            ui.with_theme(controls(ui), |ui| {
                if !compact {
                    if icon(ui, "打开  Ctrl+O", IconName::FolderOpen)
                        .aria_label("打开文稿")
                        .clicked()
                    {
                        action = Some(TitleAction::File(Command::Open));
                    }
                    if icon(ui, "保存  Ctrl+S", IconName::Save)
                        .aria_label("保存当前文稿")
                        .disabled(tab.start)
                        .clicked()
                    {
                        action = Some(TitleAction::File(Command::Save));
                    }
                }
                ui.spacer();
                if icon(ui, "切换侧栏", IconName::Sidebar).clicked() {
                    action = Some(TitleAction::ToggleSidebar);
                }
            });
            action
        })
}

fn tab_controls(ui: &mut Ui<'_>, tabs: &[TabInfo<'_>], active: u64) -> Option<TitleAction> {
    let (new, menu) = ui.with_theme(controls(ui), |ui| {
        (
            icon(ui, "新建标签页  Ctrl+T", IconName::Plus)
                .aria_label("新建标签页")
                .clicked(),
            icon(ui, "所有文稿", IconName::ChevronDown).response(),
        )
    });
    let colors = Palette::get(ui);
    let theme = Theme {
        surface: colors.chrome,
        muted: colors.mist,
        accent: colors.muted,
        spacing: 2.,
        row_height: ui.theme().row_height - 2.,
        ..ui.theme()
    };
    let chosen = ui.with_theme(theme, |ui| {
        ui.popover(&menu)
            .align(Align::End)
            .children(|ui| all_tabs(ui, tabs, active))
            .flatten()
    });
    chosen.or(new.then_some(TitleAction::NewTab))
}

fn window_controls(ui: &mut Ui<'_>) {
    let theme = Theme {
        control_height: CAPTION,
        font_size: 13.0,
        radius: 0.0,
        ..controls(ui)
    };
    ui.with_theme(theme, |ui| {
        if icon(ui, "最小化", IconName::Minus)
            .tab_stop(false)
            .clicked()
        {
            ui.minimize_window();
        }
        let maximized = ui.window_maximized();
        let (label, symbol) = if maximized {
            ("还原", IconName::WindowRestore)
        } else {
            ("最大化", IconName::WindowMaximize)
        };
        if icon(ui, label, symbol)
            .tab_stop(false)
            .maximize_button()
            .clicked()
        {
            ui.set_window_maximized(!maximized);
        }
        if icon(ui, "关闭窗口", IconName::Close)
            .tab_stop(false)
            .clicked()
        {
            ui.request_close();
        }
    });
}

fn tab_strip(
    ui: &mut Ui<'_>,
    tabs: &[TabInfo<'_>],
    selected: usize,
    room: f32,
) -> Option<TitleAction> {
    // 让可见标签尽量占满整格，滚动区首尾各空出一个反圆弧。
    let space = (room - 2.0 * FLARE).max(1.0);
    let count = (space / 128.0).floor().clamp(1.0, tabs.len() as f32);
    let width = (space / count).floor().min(196.0);
    let viewport = count * width + 2.0 * FLARE;
    let left = selected as f32 * width;
    let (action, area) = ui
        .scroll()
        .flex_row()
        .size(viewport, HEIGHT)
        .scrollbar(Scrollbar::Never)
        .children_with_response(|ui| {
            ui.stack()
                .size(width * tabs.len() as f32 + 2.0 * FLARE, HEIGHT)
                .children(|ui| {
                    // 轮廓作为底层装饰，伸入相邻标签的圆弧不参与命中测试。
                    let palette = Palette::get(ui);
                    ui.row().fill().pl(left).children(|ui| {
                        ui.canvas(width + 2.0 * FLARE, HEIGHT)
                            .pointer_events_none()
                            .paint(|p| outline(p, palette));
                    });
                    ui.row()
                        .fill()
                        .px(FLARE)
                        .pt(HEIGHT - TAB_HEIGHT)
                        .children(|ui| tab_row(ui, tabs, selected, width))
                })
        });
    // 仅在选中页、排序或可见宽度变化时跟随，用户可以手动滚动到其他标签。
    let current = (tabs[selected].id, selected, width, viewport);
    if ui.local_mut("shown-tab", || None, |last| last.replace(current)) != Some(current) {
        let right = left + width + 2.0 * FLARE;
        let offset = ui
            .scroll_offset(&area)
            .clamp((right - viewport).max(0.0), left);
        ui.set_scroll_offset(&area, offset);
    }
    if let Some(&DragTab(id)) = ui.drag_payload::<DragTab>()
        && let Some(tab) = tabs.iter().find(|t| t.id == id)
    {
        ui.drag_preview(|ui| {
            ui.text(tab.name).truncate();
        });
    }
    action
}

fn tab_row(
    ui: &mut Ui<'_>,
    tabs: &[TabInfo<'_>],
    selected: usize,
    width: f32,
) -> Option<TitleAction> {
    let mut action = None;
    let palette = Palette::get(ui);
    for (index, tab) in tabs.iter().enumerate() {
        if index > 0 && index != selected && index != selected + 1 {
            ui.column()
                .absolute()
                .left(index as f32 * width + FLARE)
                .top(16)
                .size(1, 16)
                .bg(palette.edge);
        }
        let result = ui.key(tab.id, |ui| document_tab(ui, tab, tabs[selected].id, width));
        action = action.or(result);
    }
    action
}

fn outline(p: &mut Painter<'_>, palette: Palette) {
    let (w, h) = p.size();
    let (l, r) = (FLARE + 0.5, w - FLARE - 0.5);
    let (top, bottom) = (h - TAB_HEIGHT + 0.5, h - 0.5);
    // 用三次贝塞尔曲线近似四分之一圆，反弧与横线、侧边相切。
    let radius = 11.0;
    let k = 0.552_284_8;
    let a = FLARE * k;
    let b = radius * k;
    let mut path = Curve::new();
    path.move_to(l - FLARE, bottom)
        .cubic_to(
            l - FLARE + a,
            bottom,
            l,
            bottom - FLARE + a,
            l,
            bottom - FLARE,
        )
        .line_to(l, top + radius)
        .cubic_to(l, top + radius - b, l + radius - b, top, l + radius, top)
        .line_to(r - radius, top)
        .cubic_to(r - radius + b, top, r, top + radius - b, r, top + radius)
        .line_to(r, bottom - FLARE)
        .cubic_to(
            r,
            bottom - FLARE + a,
            r + FLARE - a,
            bottom,
            r + FLARE,
            bottom,
        );
    let mut fill = path.clone();
    fill.line_to(w, h).line_to(0.0, h).close();
    p.fill_path(&fill, FillRule::NonZero, palette.paper);
    p.stroke_path(&path, StrokeStyle::new(1.0), palette.edge);
}

impl TabInfo<'_> {
    fn caption(&self, ui: &mut Ui<'_>, active: u64) {
        let palette = Palette::get(ui);
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(self.name)
                .truncate()
                .when(self.id == active, |t| t.text_color(palette.accent));
            if self.dirty {
                ui.column().size(6, 6).rounded_full().bg(palette.dirty);
            }
        });
    }

    fn label(&self, ui: &mut Ui<'_>, mut active: u64) -> Response {
        let palette = Palette::get(ui);
        let theme = Theme {
            muted: if self.id == active {
                palette.paper
            } else {
                palette.mist
            },
            row_height: 28.0,
            ..ui.theme()
        };
        let status = match (self.dirty, self.path) {
            _ if self.start => "起始页",
            (true, _) => "未保存",
            (false, None) => "新文稿",
            (false, Some(_)) => "已保存",
        };
        // 复用单选导航项的当前页语义和键盘交互，文字与状态点在上层排版。
        let response = ui.with_theme(theme, |ui| {
            ui.sidebar_item(&mut active, self.id, "")
                .aria_role(Role::Tab)
                .aria_label(self.name)
                .aria_description(status)
                .m(3)
                .response()
        });
        if let Some(path) = self.path {
            ui.tooltip(&response, path.display());
        } else {
            ui.tooltip(&response, self.name);
        }
        response
    }

    fn close(&self, ui: &mut Ui<'_>) -> Response {
        let theme = Theme {
            control_height_sm: 22.0,
            font_size_sm: ui.theme().font_size,
            ..controls(ui)
        };
        ui.with_theme(theme, |ui| {
            icon(ui, "关闭文稿", IconName::Close)
                .aria_label(format_args!("关闭 {}", self.name))
                .small()
                .absolute()
                .right(6)
                .top(6)
                .response()
        })
    }

    fn menu_item(&self, ui: &mut Ui<'_>, active: u64) -> bool {
        ui.stack().w_fill().children(|ui| {
            let chosen = ui
                .menu_item("")
                .icon(IconName::File)
                .checked(self.id == active)
                .aria_role(Role::MenuItemRadio)
                .aria_label(self.name)
                .when_some(self.path, |m, path| {
                    m.aria_description(path.display()).tooltip(path.display())
                })
                .clicked();
            // 文件名与未保存标记共用一行，两侧为菜单自带的图标和勾选留位。
            let icon = ui.theme().font_size + 2.;
            ui.row()
                .fill()
                .items_center()
                .pl(16. + icon)
                .pr(26)
                .children(|ui| self.caption(ui, active));
            chosen
        })
    }
}

fn document_tab(
    ui: &mut Ui<'_>,
    tab: &TabInfo<'_>,
    active: u64,
    width: f32,
) -> Option<TitleAction> {
    let ((label, close), whole) = ui
        .stack()
        .size(width, TAB_HEIGHT)
        .children_with_response(|ui| {
            let label = tab.label(ui, active);
            ui.row()
                .fill()
                .items_center()
                .pl(11)
                .pr(34)
                .children(|ui| tab.caption(ui, active));
            (label, tab.close(ui))
        });
    ui.drag_source(&label, || DragTab(tab.id));
    ui.drag_source(&whole, || DragTab(tab.id));
    let mut target = ui.drop_target::<DragTab>(&whole);
    if let Some(DragTab(source)) = target.drop()
        && source != tab.id
    {
        return Some(TitleAction::Move(source, tab.id));
    }
    if close.clicked() || close.middle_clicked() || whole.middle_clicked() || label.middle_clicked()
    {
        return Some(TitleAction::Close(tab.id));
    }
    (label.changed() || label.clicked() || whole.clicked()).then_some(TitleAction::Activate(tab.id))
}

fn all_tabs(ui: &mut Ui<'_>, tabs: &[TabInfo<'_>], active: u64) -> Option<TitleAction> {
    let (width, height) = ui.window_size();
    let row = ui.theme().row_height;
    // 为顶部操作、分隔线和边距留空，列表高度取整行，打开时不截断末行。
    let rows = ((height - HEIGHT - row - 44.) / row).floor().max(1.);
    ui.column()
        .min_w(120)
        .max_w((width - 32.).min(320.))
        .children(|ui| {
            let mut action = ui
                .menu_item("全部关闭")
                .icon(IconName::Close)
                .my(2)
                .clicked()
                .then_some(TitleAction::CloseAll);
            ui.menu_separator();
            ui.scroll().w_fill().max_h(rows * row).children(|ui| {
                for tab in tabs {
                    if tab.menu_item(ui, active) {
                        action = Some(TitleAction::Activate(tab.id));
                        ui.close_popover();
                    }
                }
            });
            action
        })
}
