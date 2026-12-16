use cpui::{Align, Shortcut, Theme, Ui};

use crate::document::Document;
use crate::reader::Reader;
use crate::style::{Icon, Palette, menu_row};
use crate::workflow::Command;

use super::format::Mark;
use super::{Editor, HistoryAction, View};

const HEADINGS: [(&str, &str); 6] = [
    ("一级标题", "# "),
    ("二级标题", "## "),
    ("三级标题", "### "),
    ("四级标题", "#### "),
    ("五级标题", "##### "),
    ("六级标题", "###### "),
];

const MARKS: [(Icon, &str, Mark); 5] = [
    (Icon::BOLD, "加粗", Mark::Inline("**")),
    (Icon::ITALIC, "斜体", Mark::Inline("*")),
    (Icon::TEXT_QUOTE, "引用", Mark::Quote),
    (Icon::LIST, "无序列表", Mark::Bullet),
    (Icon::CODE_XML, "行内代码", Mark::Inline("`")),
];

impl View {
    fn title(self) -> &'static str {
        match self {
            Self::Live => "编辑视图",
            Self::Read => "阅读视图",
            Self::Split => "分栏模式",
            Self::Source => "源码视图",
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
    pub fn toolbar(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        let colors = Palette::get(ui);
        let theme = Theme {
            foreground: colors.muted,
            control_height_sm: 28.,
            spacing: 2.,
            ..ui.theme()
        };
        ui.with_theme(theme, |ui| {
            ui.row()
                .w_fill()
                .h(44)
                .px(12)
                .items_center()
                .gap(2)
                .children(|ui| {
                    let width = ui.available_width();
                    ui.row()
                        .gap(2)
                        .items_center()
                        .disabled(self.view == View::Read)
                        .children(|ui| self.editing_buttons(ui, &document.source, width));
                    ui.spacer();
                    self.view_button(ui);
                    let more = Icon::ELLIPSIS_VERTICAL
                        .button(ui, "更多操作")
                        .small()
                        .response();
                    ui.popover(&more)
                        .align(Align::End)
                        .children(|ui| {
                            ui.column()
                                .min_w(184)
                                .children(|ui| self.document_menu(ui, document))
                        })
                        .flatten()
                })
        })
    }

    fn editing_buttons(&mut self, ui: &mut Ui<'_>, source: &str, width: f32) {
        for (label, icon, hint, enabled, action) in [
            (
                "撤销",
                Icon::UNDO_2,
                "撤销  Ctrl+Z",
                self.history.can_undo(),
                HistoryAction::Undo,
            ),
            (
                "重做",
                Icon::REDO_2,
                "重做  Ctrl+Y",
                self.history.can_redo(),
                HistoryAction::Redo,
            ),
        ] {
            if icon
                .button(ui, label)
                .small()
                .disabled(!enabled)
                .tooltip(hint)
                .clicked()
            {
                self.history_action = Some(action);
            }
        }
        let line = ui.theme().border;
        ui.column().w(1).h(15).mx(6).bg(line);
        let mark = if width >= 465. {
            marks(ui)
        } else {
            narrow_marks(ui)
        };
        if let Some(mark) = mark {
            self.format(ui, source, mark);
        }
    }

    fn view_button(&mut self, ui: &mut Ui<'_>) {
        let next = self.view.next();
        let label = match next {
            View::Live => "即时模式",
            _ => next.title(),
        };
        let hint = format_args!(
            "该标签页处于{}中\n点击此处切换至{}",
            self.view.title(),
            next.title()
        );
        if next
            .icon()
            .button(ui, label)
            .small()
            .tooltip(hint)
            .clicked()
        {
            self.view = next;
        }
    }

    fn document_menu(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        for view in [View::Read, View::Source, View::Split] {
            let selected = self.view == view;
            if menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
                view.icon()
                    .menu(ui, view.title())
                    .checked(selected)
                    .clicked()
            }) {
                self.view = if selected { View::Live } else { view };
                ui.close_popover();
            }
        }
        ui.menu_separator();
        let mut action = None;
        if Icon::FILE_DOWN.menu(ui, "导出为 PDF").clicked() {
            action = Some(Command::ExportPdf);
        }
        ui.menu_separator();
        for (cmd, label, icon, key) in [
            (Command::Find, "查找", Icon::SEARCH, 'f'),
            (Command::Replace, "替换", Icon::REPLACE, 'h'),
        ] {
            if icon
                .menu(ui, label)
                .shortcut(Shortcut::command(key))
                .clicked()
            {
                action = Some(cmd);
            }
        }
        ui.menu_separator();
        if Icon::FOLDER_OPEN
            .menu(ui, "在系统资源管理器中显示")
            .disabled(document.path.is_none())
            .clicked()
        {
            action = Some(Command::Reveal);
        }
        action
    }

    fn format(&mut self, ui: &mut Ui<'_>, source: &str, mark: Mark) {
        let Some(field) = self.input else { return };
        let Some(selection) = ui.text_selection(&field) else {
            return;
        };
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        if let Some(mut edit) = mark.apply(source, selection.range(), reader) {
            if selection.caret < selection.anchor {
                std::mem::swap(&mut edit.selection.start, &mut edit.selection.end);
            }
            self.apply_edit(ui, edit);
        }
        self.activate();
    }
}

fn headings(ui: &mut Ui<'_>) -> Option<Mark> {
    let mut chosen = None;
    for (label, prefix) in HEADINGS {
        if ui.menu_item(label).clicked() {
            chosen = Some(Mark::Heading(prefix));
        }
    }
    chosen
}

fn marks(ui: &mut Ui<'_>) -> Option<Mark> {
    let button = Icon::HEADING_1.button(ui, "标题").small().response();
    let mut chosen = ui.dropdown_menu(&button).children(headings).flatten();
    for (icon, label, mark) in MARKS {
        if icon.button(ui, label).small().clicked() {
            chosen = Some(mark);
        }
    }
    chosen
}

fn narrow_marks(ui: &mut Ui<'_>) -> Option<Mark> {
    let button = Icon::ELLIPSIS.button(ui, "更多格式").small().response();
    ui.dropdown_menu(&button)
        .children(|ui| {
            let mut chosen = menu_row(ui, Some(Icon::CHEVRON_RIGHT), |ui| {
                let image = Icon::HEADING_1.bitmap(ui, ui.theme().foreground);
                ui.submenu("标题").icon(&image).children(headings).flatten()
            });
            for (icon, label, mark) in MARKS {
                if icon.menu(ui, label).clicked() {
                    chosen = Some(mark);
                }
            }
            chosen
        })
        .flatten()
}
