use cpui::{
    Align, Color, IconName, Painter, Path, Rect, Response, Shortcut, StrokeStyle, Theme, Ui,
};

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

impl View {
    fn title(self) -> &'static str {
        match self {
            Self::Live => "编辑视图",
            Self::Read => "阅读视图",
            Self::Split => "分栏模式",
            Self::Source => "源码视图",
        }
    }

    fn draw_icon(self, p: &mut Painter<'_>, color: Color) {
        // CPUI 图标的外框包含留白，按可见笔画与书页对齐。
        let area = Rect::new(5., 5., 18., 18.);
        match self {
            Self::Read => book(p, color),
            Self::Live => p.icon(IconName::Edit, area, color),
            Self::Split => {
                let mut frame = Path::new();
                frame.rounded_rect(Rect::new(7.6, 7.8, 12.8, 12.4), 2.5);
                p.stroke_path(&frame, StrokeStyle::new(1.3), color);
                p.line((14., 7.8), (14., 20.2), 1.2, color);
            }
            Self::Source => p.icon(IconName::Code, area, color),
        }
    }
}

impl Editor {
    pub fn toolbar(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        let colors = Palette::get(ui);
        let theme = Theme {
            foreground: colors.muted,
            control_height_sm: 28.,
            font_size_sm: ui.theme().font_size,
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
                    let more = drawn_button(ui, "更多操作", dots);
                    ui.tooltip(&more, "更多操作");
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
        let label = match next {
            View::Live => "即时模式",
            _ => next.title(),
        };
        let button = drawn_button(ui, label, |p, color| next.draw_icon(p, color));
        ui.tooltip(
            &button,
            format_args!(
                "该标签页处于{}中\n点击此处切换至{}",
                self.view.title(),
                next.title()
            ),
        );
        if button.clicked() {
            self.view = next;
        }
    }

    fn document_menu(&mut self, ui: &mut Ui<'_>, document: &Document) -> Option<Command> {
        for (view, icon) in [
            (View::Read, IconName::Eye),
            (View::Source, IconName::Code),
            (View::Split, IconName::SplitView),
        ] {
            let selected = self.view == view;
            if ui
                .menu_item(view.title())
                .icon(icon)
                .checked(selected)
                .clicked()
            {
                self.view = if selected { View::Live } else { view };
                ui.close_popover();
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

// 视图和更多操作共用画布，悬停、按下和键盘焦点仍由原生按钮处理。
fn drawn_button(
    ui: &mut Ui<'_>,
    label: &str,
    draw: impl FnOnce(&mut Painter<'_>, Color),
) -> Response {
    ui.stack().size(28, 28).children(|ui| {
        let button = ui
            .button("")
            .aria_label(label)
            .ghost()
            .small()
            .w_fill()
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
