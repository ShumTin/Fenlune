use cpui::{IconName, Response, Theme, Ui};

use crate::style::Palette;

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
    (IconName::Quote, "引用", Mark::Line("> ")),
    (IconName::List, "无序列表", Mark::Line("- ")),
    (IconName::Code, "行内代码", Mark::Inline("`")),
];

impl Editor {
    pub fn toolbar(&mut self, ui: &mut Ui<'_>, source: &str) -> bool {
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
                        .children(|ui| self.editing_buttons(ui, source, width));
                    ui.spacer();
                    let modes = Theme {
                        foreground: colors.jade,
                        ..theme
                    };
                    ui.with_theme(modes, |ui| self.view_buttons(ui, width));
                    icon_button(ui, IconName::Expand, "专注模式").clicked()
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

    fn view_buttons(&mut self, ui: &mut Ui<'_>, width: f32) {
        ui.segmented(&mut self.view)
            .small()
            .aria_label("视图")
            .children(|group| {
                for (view, label, icon) in [
                    (View::Source, "源码", IconName::Code),
                    (View::Live, "即时", IconName::Edit),
                    (View::Read, "阅读", IconName::Eye),
                ] {
                    let item = group.item(view, label);
                    if width >= 535. {
                        item.icon(icon);
                    }
                }
            });
    }

    fn format(&mut self, ui: &mut Ui<'_>, source: &str, mark: Mark) {
        let Some(field) = self.input else { return };
        let Some(selection) = ui.text_selection(&field) else {
            return;
        };
        let mut edit = mark.apply(source, selection.range());
        if selection.caret < selection.anchor {
            std::mem::swap(&mut edit.selection.start, &mut edit.selection.end);
        }
        ui.replace_text(&field, edit.target, &edit.text);
        ui.select_text(&field, edit.selection);
        self.activate();
    }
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
