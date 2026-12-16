use cpui::{Align, Color, IconName, Painter, Path, Response, Shortcut, StrokeStyle, Theme, Ui};

use crate::document::Document;
use crate::reader::Reader;
use crate::style::Palette;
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

const MARKS: [(IconName, &str, Mark); 5] = [
    (IconName::Bold, "加粗", Mark::Inline("**")),
    (IconName::Italic, "斜体", Mark::Inline("*")),
    (IconName::Quote, "引用", Mark::Quote),
    (IconName::List, "无序列表", Mark::Bullet),
    (IconName::Code, "行内代码", Mark::Inline("`")),
];

impl Editor {
    pub fn toolbar(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        let colors = Palette::get(ui);
        let theme = Theme {
            foreground: colors.muted,
            control_height_sm: 28.,
            font_size_sm: 13.,
            spacing: 6.,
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
                    let more = drawn_button(ui, "更多操作", dots);
                    ui.dropdown_menu(&more)
                        .align(Align::End)
                        .children(|ui| self.document_menu(ui, document))
                        .flatten()
                })
        })
    }

    fn editing_buttons(&mut self, ui: &mut Ui<'_>, source: &str, width: f32) {
        for (label, icon, hint, enabled, action) in [
            (
                "撤销",
                IconName::Undo,
                "撤销  Ctrl+Z",
                self.history.can_undo(),
                HistoryAction::Undo,
            ),
            (
                "重做",
                IconName::Redo,
                "重做  Ctrl+Y",
                self.history.can_redo(),
                HistoryAction::Redo,
            ),
        ] {
            if ui
                .button(label)
                .icon(icon)
                .icon_only()
                .ghost()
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
        let button = match next {
            View::Read => drawn_button(ui, "阅读视图", book),
            View::Split => icon_button(ui, IconName::SplitView, "分栏模式"),
            View::Live => icon_button(ui, IconName::Edit, "即时模式"),
            View::Source => icon_button(ui, IconName::Code, "源码视图"),
        };
        if button.clicked() {
            self.view = next;
        }
    }

    fn document_menu(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        for (view, label, icon) in [
            (View::Read, "阅读视图", IconName::Eye),
            (View::Source, "源码视图", IconName::Code),
            (View::Split, "分栏模式", IconName::SplitView),
        ] {
            let selected = self.view == view;
            let icon = if selected { IconName::Check } else { icon };
            if ui.menu_item(label).icon(icon).clicked() {
                self.view = if selected { View::Live } else { view };
            }
        }
        ui.menu_separator();
        let mut action = None;
        if ui
            .menu_item("导出为 PDF")
            .icon(IconName::Download)
            .clicked()
        {
            action = Some(Command::ExportPdf);
        }
        ui.menu_separator();
        for (cmd, label, icon, key) in [
            (Command::Find, "查找", IconName::Search, 'f'),
            (Command::Replace, "替换", IconName::Replace, 'h'),
        ] {
            if ui
                .menu_item(label)
                .icon(icon)
                .shortcut(Shortcut::command(key))
                .clicked()
            {
                action = Some(cmd);
            }
        }
        ui.menu_separator();
        if ui
            .menu_item("在系统资源管理器中显示")
            .icon(IconName::FolderOpen)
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

// 书页和竖向三点由 CPUI 画布绘制，悬停、按下和键盘焦点仍由原生按钮处理。
fn drawn_button(ui: &mut Ui<'_>, label: &str, draw: fn(&mut Painter<'_>, Color)) -> Response {
    ui.stack().size(28, 28).children(|ui| {
        let button = ui
            .button("")
            .aria_label(label)
            .ghost()
            .small()
            .w_fill()
            .tooltip(label)
            .response();
        let color = ui.theme().foreground;
        ui.canvas(28, 28)
            .pointer_events_none()
            .paint(|p| draw(p, color));
        button
    })
}

fn dots(p: &mut Painter<'_>, color: Color) {
    for y in [9., 14., 19.] {
        p.circle((14., y), 0.7, 1.4, color);
    }
}

fn book(p: &mut Painter<'_>, color: Color) {
    let mut outline = Path::new();
    outline
        .move_to(14., 20.)
        .cubic_to(12., 18., 10., 18., 7.5, 18.5)
        .line_to(7.5, 8.)
        .cubic_to(10., 7.5, 12., 7.5, 14., 9.)
        .cubic_to(16., 7.5, 18., 7.5, 20.5, 8.)
        .line_to(20.5, 18.5)
        .cubic_to(18., 18., 16., 18., 14., 20.)
        .close();
    p.stroke_path(&outline, StrokeStyle::new(1.3), color);
    p.line((14., 9.), (14., 20.), 1.2, color);
}

fn icon_button(ui: &mut Ui<'_>, icon: IconName, label: &str) -> Response {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .small()
        .tooltip(label)
        .response()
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
    let button = icon_button(ui, IconName::Heading1, "标题");
    let mut chosen = ui.dropdown_menu(&button).children(headings).flatten();
    for (icon, label, mark) in MARKS {
        if icon_button(ui, icon, label).clicked() {
            chosen = Some(mark);
        }
    }
    chosen
}

fn narrow_marks(ui: &mut Ui<'_>) -> Option<Mark> {
    let button = icon_button(ui, IconName::More, "更多格式");
    ui.dropdown_menu(&button)
        .children(|ui| {
            let mut chosen = ui
                .submenu("标题")
                .icon(IconName::Heading1)
                .children(headings)
                .flatten();
            for (icon, label, mark) in MARKS {
                if ui.menu_item(label).icon(icon).clicked() {
                    chosen = Some(mark);
                }
            }
            chosen
        })
        .flatten()
}
