use std::path::Path;
use std::time::Duration;

use cpui::{
    Color, FillRule, Painter, Path as Curve, Response, Scrollbar, Side, StrokeStyle, Theme, Ui,
    accesskit::Role,
};

use crate::app::shortcuts::Binding;
use crate::file;
use crate::style::{Icon, Palette, ease_out, fit_row, menu_row, popup, reveal_opacity, tooltip};
use crate::workflow::{Command, file_menu};

pub(crate) const HEIGHT: f32 = 41.0;
const TAB_HEIGHT: f32 = 35.0;
const FLARE: f32 = 10.0;
const BUTTON: f32 = 30.0;
const TOGGLE_WIDTH: f32 = BUTTON + 9.;
const COMPACT_FILES: f32 = 76.0;
const FILE_BUTTONS: f32 = 194.0;
pub(crate) const CAPTION: f32 = 40.0;
pub(crate) const WINDOW_CONTROLS_WIDTH: f32 = 3.0 * CAPTION;

pub(crate) enum SidebarLayout {
    Floating,
    Docked(f32),
}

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

struct SelectionSlide {
    from: f32,
    to: f32,
    start: Duration,
}

// 文稿标签按格、设置导航按像素移动。距离不影响时长，目标超出视口时直接定位。
pub(crate) fn selection_position(ui: &mut Ui<'_>, target: f32, visible: f32) -> f32 {
    if ui.theme().motion <= 0. || visible <= 1. {
        return target;
    }
    let now = ui.elapsed();
    let motion = ease_out(0.15);
    let rest = || SelectionSlide {
        from: target,
        to: target,
        start: now,
    };
    let slot = ui.local_mut("selection-slide", rest, |slide| {
        let elapsed = (now - slide.start).as_secs_f32();
        let t = motion.easing.at(elapsed / motion.seconds);
        let current = if t < 1. {
            slide.from + (slide.to - slide.from) * t
        } else {
            slide.to
        };
        if (target - current).abs() >= visible {
            *slide = rest();
            return target;
        }
        if slide.to != target {
            *slide = SelectionSlide {
                from: current,
                ..rest()
            };
        }
        current
    });
    if slot != target {
        ui.request_repaint();
    }
    slot
}

pub(crate) fn title_bar(
    ui: &mut Ui<'_>,
    tabs: &[TabInfo<'_>],
    active: u64,
    sidebar: SidebarLayout,
    reveal: f32,
) -> Option<TitleAction> {
    let palette = Palette::get(ui);
    let width = ui.window_size().0;
    let full = match sidebar {
        SidebarLayout::Floating if width < 600. => COMPACT_FILES,
        SidebarLayout::Floating => FILE_BUTTONS,
        SidebarLayout::Docked(width) => width,
    };
    let edge = (full * reveal).round();
    let left = edge.max(TOGGLE_WIDTH);
    let room = width - left - 2.0 * BUTTON - WINDOW_CONTROLS_WIDTH - 12.0;

    ui.stack()
        .w_fill()
        .h(HEIGHT)
        .bg(palette.chrome)
        .children(|ui| {
            ui.column().fill().justify_end().children(|ui| {
                ui.row().w_fill().h(1).bg(palette.edge);
            });
            if matches!(sidebar, SidebarLayout::Docked(_)) && edge > 0. {
                ui.column()
                    .absolute()
                    .left(edge - 1.)
                    .inset_y(0)
                    .w(1)
                    .bg(palette.line);
            }
            ui.row().fill().items_center().drag_window().children(|ui| {
                let selected = tabs.iter().position(|tab| tab.id == active)?;
                let action = file_controls(ui, full, left, &tabs[selected]);
                let strip = tab_strip(ui, tabs, selected, room);
                let chosen = tab_controls(ui, tabs, active);
                ui.spacer();
                // 标题栏底部还有一像素分隔线。按钮顶对齐，最大化后屏幕右上角也能命中。
                ui.row()
                    .size(WINDOW_CONTROLS_WIDTH, CAPTION)
                    .self_start()
                    .children(window_controls);
                action.or(strip).or(chosen)
            })
        })
}

fn controls(ui: &Ui<'_>) -> Theme {
    let palette = Palette::get(ui);
    Theme {
        foreground: palette.muted,
        muted: palette.mist,
        control_height: BUTTON,
        ..ui.theme()
    }
}

fn sidebar_button(ui: &mut Ui<'_>) -> Option<TitleAction> {
    Icon::PANEL_LEFT
        .button(ui, Binding::Sidebar.hint(ui, "切换侧栏"))
        .aria_label("切换侧栏")
        .with(|b| b.sidebar_size())
        .clicked()
        .then_some(TitleAction::ToggleSidebar)
}

fn file_controls(ui: &mut Ui<'_>, width: f32, left: f32, tab: &TabInfo<'_>) -> Option<TitleAction> {
    let compact = width == COMPACT_FILES;
    // 侧栏拖窄后先收紧按钮间距，避免侧栏开关压到第一个标签。
    let (padding, gap) = if compact {
        (8, 0)
    } else if width < FILE_BUTTONS {
        (6, 0)
    } else {
        (12, 4)
    };
    // 开关始终可以反向点击，其他按钮随侧栏从窗口左侧进出。
    let share = (left - TOGGLE_WIDTH) / (width - TOGGLE_WIDTH);
    ui.row().w(left).h_fill().overflow_hidden().children(|ui| {
        ui.row()
            .absolute()
            .right(0)
            .inset_y(0)
            .w(width)
            .items_center()
            .pl(padding)
            .pr((padding as f32 * share).round())
            .gap(gap)
            .children(|ui| {
                let opacity = reveal_opacity(share);
                let action = if opacity > 0. {
                    ui.row()
                        .items_center()
                        .gap(gap)
                        .opacity(opacity)
                        .children(|ui| {
                            let menu = file_menu(ui, tab).map(TitleAction::File);
                            if compact {
                                return menu;
                            }
                            ui.with_theme(controls(ui), |ui| file_buttons(ui, tab))
                                .or(menu)
                        })
                } else {
                    None
                };
                ui.spacer();
                ui.with_theme(controls(ui), sidebar_button).or(action)
            })
    })
}

fn file_buttons(ui: &mut Ui<'_>, tab: &TabInfo<'_>) -> Option<TitleAction> {
    let mut action = None;
    if Icon::FILE_PLUS
        .button(ui, Binding::New.hint(ui, "新建"))
        .with(|b| b.sidebar_size())
        .aria_label("新建文稿")
        .clicked()
    {
        action = Some(TitleAction::File(Command::New));
    }
    if Icon::FOLDER_OPEN
        .button(ui, Binding::Open.hint(ui, "打开"))
        .with(|b| b.sidebar_size())
        .aria_label("打开文稿")
        .clicked()
    {
        action = Some(TitleAction::File(Command::Open));
    }
    if Icon::SAVE
        .button(ui, Binding::Save.hint(ui, "保存"))
        .with(|b| b.sidebar_size())
        .aria_label("保存当前文稿")
        .disabled(tab.start)
        .clicked()
    {
        action = Some(TitleAction::File(Command::Save));
    }
    action
}

fn tab_controls(ui: &mut Ui<'_>, tabs: &[TabInfo<'_>], active: u64) -> Option<TitleAction> {
    let (new, menu) = ui.with_theme(controls(ui), |ui| {
        (
            Icon::PLUS
                .button(ui, Binding::NewTab.hint(ui, "新建标签页"))
                .aria_label("新建标签页")
                .clicked(),
            Icon::CHEVRON_DOWN.button(ui, "所有文稿").response(),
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
        popup::popover(ui, &menu, Side::Bottom, |ui| all_tabs(ui, tabs, active)).flatten()
    });
    chosen.or(new.then_some(TitleAction::NewTab))
}

pub(crate) fn window_controls(ui: &mut Ui<'_>) {
    let theme = Theme {
        control_height: CAPTION,
        radius: 0.0,
        ..controls(ui)
    };
    ui.with_theme(theme, |ui| {
        if Icon::MINUS.button(ui, "最小化").tab_stop(false).clicked() {
            ui.minimize_window();
        }
        let maximized = ui.window_maximized();
        let (label, symbol) = if maximized {
            ("还原", Icon::COPY)
        } else {
            ("最大化", Icon::SQUARE)
        };
        if symbol
            .button(ui, label)
            .tab_stop(false)
            .maximize_button()
            .clicked()
        {
            ui.set_window_maximized(!maximized);
        }
        if close_window_button(ui) {
            ui.request_close();
        }
    });
}

fn close_window_button(ui: &mut Ui<'_>) -> bool {
    let theme = Theme {
        muted: ui.theme().danger,
        ..ui.theme()
    };
    ui.stack().size(CAPTION, CAPTION).children(|ui| {
        let close = ui.with_theme(theme, |ui| {
            ui.button("")
                .ghost()
                .w_fill()
                .aria_label("关闭窗口")
                .tab_stop(false)
                .response()
        });
        // 叉号和按钮底色同步过渡，仍由 CPUI 按钮处理悬停与点击。
        let hover = ui.animate("close-ink", f32::from(close.hovered()));
        let ink = theme.foreground.mix(Color::hex(0xffffff), hover);
        ui.row()
            .fill()
            .center()
            .children(|ui| Icon::X.show(ui, ink));
        tooltip(ui, &close, "关闭窗口");
        close.clicked()
    })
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
    let indicator = (selection_position(ui, selected as f32, count) * width).round();
    let theme = fit_row(ui, TAB_HEIGHT - 3.);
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
                    ui.row().fill().pl(indicator).children(|ui| {
                        ui.canvas(width + 2.0 * FLARE, HEIGHT)
                            .pointer_events_none()
                            .paint(|p| outline(p, palette));
                    });
                    ui.row()
                        .fill()
                        .px(FLARE)
                        .pt(HEIGHT - TAB_HEIGHT)
                        .children(|ui| {
                            ui.with_theme(theme, |ui| tab_row(ui, tabs, selected, width, indicator))
                        })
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
    indicator: f32,
) -> Option<TitleAction> {
    let mut action = None;
    let palette = Palette::get(ui);
    // 滑动中的轮廓经过哪一格，就让开该处的分隔线。到位后再显出导航项的悬停底色。
    let center = indicator + width / 2.;
    let shade = reveal_opacity(1. - (indicator - selected as f32 * width).abs() / width);
    for (index, tab) in tabs.iter().enumerate() {
        let distance = (index as f32 * width - center).abs() - width / 2.;
        if index > 0 && distance > 0. {
            ui.column()
                .absolute()
                .left(index as f32 * width + FLARE)
                .top(16)
                .size(1, 16)
                .opacity((distance / FLARE).min(1.))
                .bg(palette.edge);
        }
        let result = ui.key(tab.id, |ui| {
            document_tab(ui, tab, tabs[selected].id, width, shade)
        });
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
    fn caption(&self, ui: &mut Ui<'_>, active: u64, label: &str) {
        let palette = Palette::get(ui);
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(label)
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
            tooltip(ui, &response, path.display());
        } else {
            tooltip(ui, &response, self.name);
        }
        response
    }

    fn close(&self, ui: &mut Ui<'_>) -> Response {
        let theme = Theme {
            control_height_sm: 22.0,
            ..controls(ui)
        };
        ui.with_theme(theme, |ui| {
            Icon::X
                .small_button(ui, "关闭文稿")
                .aria_label(format_args!("关闭 {}", self.name))
                .absolute()
                .right(6)
                .top(6)
                .response()
        })
    }

    fn menu_item(&self, ui: &mut Ui<'_>, active: u64, label: &str) -> bool {
        let selected = self.id == active;
        menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
            let item = Icon::FILE
                .menu(ui, "")
                .checked(selected)
                .aria_role(Role::MenuItemRadio)
                .aria_label(label)
                .when_some(self.path, |m, path| m.aria_description(path.display()))
                .response();
            if let Some(path) = self.path {
                tooltip(ui, &item, path.display());
            }
            // 文件名与未保存标记共用一行，两侧为图标和勾选留位。
            let icon = ui.theme().font_size + 2.;
            ui.row()
                .fill()
                .items_center()
                .pl(16. + icon)
                .pr(12. + icon)
                .children(|ui| self.caption(ui, active, label));
            item.clicked()
        })
    }
}

fn document_tab(
    ui: &mut Ui<'_>,
    tab: &TabInfo<'_>,
    active: u64,
    width: f32,
    shade: f32,
) -> Option<TitleAction> {
    let ((label, close), whole) = ui
        .stack()
        .size(width, TAB_HEIGHT)
        .children_with_response(|ui| {
            let label = ui
                .stack()
                .fill()
                .opacity(shade)
                .children(|ui| tab.label(ui, active));
            ui.row()
                .fill()
                .items_center()
                .pl(11)
                .pr(34)
                .children(|ui| tab.caption(ui, active, tab.name));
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
            let mut action = Binding::CloseAll
                .labeled_menu(ui, Icon::X, "全部关闭")
                .my(2)
                .clicked()
                .then_some(TitleAction::CloseAll);
            ui.menu_separator();
            ui.scroll().w_fill().max_h(rows * row).children(|ui| {
                for tab in tabs {
                    let label = tab
                        .path
                        .and_then(|path| {
                            file::list_path(path, tabs.iter().filter_map(|t| t.path)).to_str()
                        })
                        .unwrap_or(tab.name);
                    if tab.menu_item(ui, active, label) {
                        action = Some(TitleAction::Activate(tab.id));
                        ui.close_popover();
                    }
                }
            });
            action
        })
}
