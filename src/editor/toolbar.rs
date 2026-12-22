use cpui::{Align, Font, Side, Theme, Ui};

use crate::app::Directions;
use crate::app::shortcuts::Binding;
use crate::document::Document;
use crate::reader::html::Html;
use crate::style::{Icon, fit_row, menu_row, metrics, popup, tooltip};
use crate::workflow::{Command, ExportFormat};

use super::format::Mark;
use super::insert::Insert;
use super::menu::HEADING_ITEMS;
use super::{EditCommand, Editor, PendingEdit, View};

const EMPHASIS: [(Icon, &str, Mark, Binding); 2] = [
    (Icon::BOLD, "加粗", Mark::Inline("**"), Binding::Bold),
    (Icon::ITALIC, "斜体", Mark::Inline("*"), Binding::Italic),
];

const MORE_MARKS: [(Icon, &str, Mark, Binding); 4] = [
    (Icon::LIST, "无序列表", Mark::Bullet, Binding::Bullet),
    (
        Icon::LIST_ORDERED,
        "有序列表",
        Mark::Ordered,
        Binding::Ordered,
    ),
    (
        Icon::CODE_XML,
        "行内代码",
        Mark::Inline("`"),
        Binding::InlineCode,
    ),
    (Icon::QUOTE, "引用", Mark::Quote, Binding::Quote),
];

impl View {
    fn binding(self) -> Binding {
        match self {
            Self::Live => Binding::LiveView,
            Self::Read => Binding::ReadView,
            Self::Split => Binding::SplitView,
            Self::Source => Binding::SourceView,
        }
    }

    pub(crate) fn shortcut(self, ui: &Ui<'_>) -> Option<Self> {
        if Binding::View.pressed(ui) {
            return Some(self.next());
        }
        [Self::Live, Self::Read, Self::Split, Self::Source]
            .into_iter()
            .find(|&view| view != self && view.binding().pressed(ui))
    }

    fn title(self) -> &'static str {
        match self {
            Self::Live => "编辑视图",
            _ => self.binding().label(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Read => Icon::BOOK_OPEN,
            Self::Live => Icon::PENCIL,
            Self::Split => Icon::COLUMNS_2,
            Self::Source => Icon::CODE_XML,
        }
    }
}

impl Editor {
    pub fn toolbar(
        &mut self,
        ui: &mut Ui<'_>,
        document: &Document,
        directions: Directions,
    ) -> Option<Command> {
        let theme = Theme {
            control_height_sm: 28.,
            spacing: 2.,
            ..ui.theme()
        };
        ui.with_theme(theme, |ui| {
            ui.row().fill().px(12).items_center().gap(2).children(|ui| {
                let width = ui.available_width();
                let action = ui
                    .row()
                    .gap(2)
                    .items_center()
                    .disabled(self.view == View::Read)
                    .children(|ui| self.editing_buttons(ui, &document.source, width));
                ui.spacer();
                self.view_button(ui);
                let more = Icon::ELLIPSIS_VERTICAL
                    .small_button(ui, "更多操作")
                    .response();
                // 短窗在按钮左侧使用完整的垂直空间，避免末项被下方的滚动视口截断。
                let extra = if directions.back || directions.forward {
                    38.
                } else {
                    0.
                };
                let height = ui.window_size().1 - 56. - extra;
                let side = if height < more.rect().bottom() + ui.theme().row_height * 10. {
                    Side::Left
                } else {
                    Side::Bottom
                };
                popup::popover(ui, &more, side, |ui| {
                    let menu = fit_row(ui, height / 10.);
                    ui.with_theme(menu, |ui| {
                        ui.column()
                            .min_w(184)
                            .children(|ui| self.document_menu(ui, document, directions))
                    })
                })
                .flatten()
                .or(action)
            })
        })
    }

    fn editing_buttons(&mut self, ui: &mut Ui<'_>, source: &str, width: f32) -> Option<Command> {
        for (label, icon, binding, enabled, action) in [
            (
                "撤销",
                Icon::UNDO_2,
                Binding::Undo,
                self.core.can_undo(),
                PendingEdit::Undo,
            ),
            (
                "重做",
                Icon::REDO_2,
                Binding::Redo,
                self.core.can_redo(),
                PendingEdit::Redo,
            ),
        ] {
            if icon
                .small_button(ui, binding.hint(ui, label))
                .aria_label(label)
                .disabled(!enabled)
                .clicked()
            {
                self.pending_edit = Some(action);
            }
        }
        let line = ui.theme().border;
        ui.column().w(1).h(15).mx(6).bg(line);
        let mark = if width >= 495. {
            marks(ui)
        } else {
            narrow_marks(ui).or(highlight(ui))
        };
        if let Some(mark) = mark {
            self.execute(ui, source, EditCommand::Format(mark));
        }
        if Icon::LINK
            .small_button(ui, Binding::Link.hint(ui, "插入链接"))
            .aria_label("插入链接")
            .clicked()
        {
            self.execute(ui, source, EditCommand::Link);
        }
        let image = Icon::IMAGE
            .small_button(ui, Binding::Image.hint(ui, "插入图片"))
            .aria_label("插入图片")
            .clicked()
            .then_some(Command::InsertImage);
        if Icon::TABLE
            .small_button(ui, Binding::Table.hint(ui, "插入表格"))
            .aria_label("插入表格")
            .clicked()
        {
            self.execute(ui, source, EditCommand::Insert(Insert::Table));
        }
        image
    }

    fn view_button(&mut self, ui: &mut Ui<'_>) {
        let next = self.view.next();
        let hint = format_args!(
            "该标签页处于{}中\n点击此处切换至{}",
            self.view.title(),
            next.title()
        );
        if next
            .icon()
            .small_button(ui, hint)
            .aria_label(next.binding().label())
            .clicked()
        {
            self.view = next;
        }
    }

    fn document_menu(
        &mut self,
        ui: &mut Ui<'_>,
        document: &Document,
        directions: Directions,
    ) -> Option<Command> {
        let mut action = None;
        if directions.back || directions.forward {
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                for (command, binding, label, enabled) in [
                    (Command::Back, Binding::Back, "后退", directions.back),
                    (
                        Command::Forward,
                        Binding::Forward,
                        "前进",
                        directions.forward,
                    ),
                ] {
                    let hint = binding.hint(ui, label);
                    let button = ui
                        .button(label)
                        .small()
                        .ghost()
                        .w_fill()
                        .disabled(!enabled)
                        .response();
                    tooltip(ui, &button, hint);
                    if button.clicked() {
                        action = Some(command);
                        ui.close_popover();
                    }
                }
            });
            ui.menu_separator();
        }
        for view in [View::Read, View::Source, View::Split] {
            let selected = self.view == view;
            if menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
                view.binding()
                    .menu(ui, view.icon())
                    .checked(selected)
                    .clicked()
            }) {
                self.view = if selected { View::Live } else { view };
                ui.close_popover();
            }
        }
        ui.menu_separator();
        if Binding::CheckDocument
            .menu(ui, Icon::SQUARE_CHECK)
            .clicked()
        {
            action = Some(Command::CheckDocument);
        }
        for format in ExportFormat::ALL {
            let hint = match format {
                ExportFormat::Html(Html::Standard) => Some("打开页面时浏览器可能加载网络图片"),
                ExportFormat::Html(Html::Offline) => Some("嵌入本地图片，网络图片保留为链接"),
                ExportFormat::Pdf => None,
            };
            let button = format
                .binding()
                .menu(ui, Icon::FILE_DOWN)
                .when_some(hint, |item, hint| item.aria_description(hint))
                .response();
            if let Some(hint) = hint {
                tooltip(ui, &button, hint);
            }
            if button.clicked() {
                action = Some(Command::Export(format));
            }
        }
        ui.menu_separator();
        for (cmd, icon, binding) in [
            (Command::Find, Icon::SEARCH, Binding::Find),
            (Command::Replace, Icon::REPLACE, Binding::Replace),
        ] {
            if binding.menu(ui, icon).clicked() {
                action = Some(cmd);
            }
        }
        ui.menu_separator();
        if Binding::Reveal
            .menu(ui, Icon::FOLDER_OPEN)
            .disabled(document.path.is_none())
            .clicked()
        {
            action = Some(Command::Reveal);
        }
        action
    }
}

fn headings(ui: &mut Ui<'_>) -> Option<Mark> {
    let mut chosen = None;
    for (icon, mark, binding) in HEADING_ITEMS {
        if binding.menu(ui, icon).clicked() {
            chosen = Some(mark);
        }
    }
    chosen
}

fn highlight(ui: &mut Ui<'_>) -> Option<Mark> {
    Icon::HIGHLIGHTER
        .small_button(ui, Binding::Highlight.hint(ui, "高亮"))
        .aria_label("高亮")
        .clicked()
        .then_some(Mark::Inline("=="))
}

fn mark_buttons(ui: &mut Ui<'_>, items: &[(Icon, &str, Mark, Binding)]) -> Option<Mark> {
    let mut chosen = None;
    for &(icon, label, mark, binding) in items {
        if icon
            .small_button(ui, binding.hint(ui, label))
            .aria_label(label)
            .clicked()
        {
            chosen = Some(mark);
        }
    }
    chosen
}

fn heading_menu(ui: &mut Ui<'_>) -> Option<Mark> {
    let button = Icon::HEADING_1.small_button(ui, "标题").response();
    let rows = HEADING_ITEMS.len();
    // 短窗下改从按钮右侧展开，给菜单留出整窗高度和上下边距。
    let height = ui.window_size().1 - 24.;
    let theme = ui.theme();
    let (line, _) = metrics(ui, Font::ui(theme.font_size));
    let side = if button.rect().bottom() + rows as f32 * theme.row_height.max(line) > height {
        Side::Right
    } else {
        Side::Bottom
    };
    let theme = fit_row(ui, height / rows as f32);
    ui.with_theme(theme, |ui| {
        popup::dropdown(ui, &button, side, Align::Start, headings).flatten()
    })
}

fn marks(ui: &mut Ui<'_>) -> Option<Mark> {
    heading_menu(ui)
        .or(mark_buttons(ui, &EMPHASIS))
        .or(highlight(ui))
        .or(mark_buttons(ui, &MORE_MARKS))
}

fn narrow_marks(ui: &mut Ui<'_>) -> Option<Mark> {
    let button = Icon::ELLIPSIS.small_button(ui, "更多格式").response();
    // 在按钮下方居中展开，让标题子菜单能并排显示，短窗按实际剩余高度分配行高。
    let rows = 1 + EMPHASIS.len() + MORE_MARKS.len();
    let height = ui.window_size().1 - button.rect().bottom() - 24.;
    let theme = fit_row(ui, height / rows as f32);
    ui.with_theme(theme, |ui| {
        popup::dropdown(ui, &button, Side::Bottom, Align::Center, compact_items).flatten()
    })
}

fn compact_items(ui: &mut Ui<'_>) -> Option<Mark> {
    let mut chosen = menu_row(ui, Some(Icon::CHEVRON_RIGHT), |ui| {
        let image = Icon::HEADING_1.bitmap(ui, ui.theme().foreground);
        popup::submenu(ui, "标题", &image, headings).flatten()
    });
    for (icon, label, mark, binding) in EMPHASIS.into_iter().chain(MORE_MARKS) {
        if binding.labeled_menu(ui, icon, label).clicked() {
            chosen = Some(mark);
        }
    }
    chosen
}
