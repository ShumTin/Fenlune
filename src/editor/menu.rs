use std::ops::Range;

use cpui::{Action as _, Font, Key, KeyCode, Response, Shortcut, Ui};
use fenlune_editor::{Edit, splice};

use crate::app::shortcuts::Binding;
use crate::reader::{Block, Reader, hit};
use crate::style::{Icon, fit_row, interface_theme, menu_row, popup, tooltip};

use super::commands::LineAction;
use super::format::{HEADINGS, Mark};
use super::insert::Insert;
use super::link::Link;
use super::live::line_metrics;
use super::table::{Position, TableAction};
use super::{Editor, ImageAction, PendingEdit, View, paste, source_bounds};

#[derive(Clone, Copy)]
pub(crate) enum EditCommand {
    Format(Mark),
    Insert(Insert),
    Lines(LineAction),
    Table(TableAction),
    Link,
}

pub(super) enum Request {
    Select(Range<usize>),
    Replace(Edit),
    Command(EditCommand, Range<usize>),
    Image(ImageAction),
    OpenLink(String),
}

#[derive(Clone, Copy)]
enum Action {
    Cut,
    Copy,
    Paste,
    PastePlain,
    SelectAll,
}

struct Item {
    icon: Icon,
    binding: Binding,
    command: EditCommand,
}

fn insertions() -> [Item; 5] {
    [
        Item {
            icon: Icon::TABLE,
            binding: Binding::Table,
            command: EditCommand::Insert(Insert::Table),
        },
        Item {
            icon: Icon::BRACES,
            binding: Binding::Code,
            command: EditCommand::Insert(Insert::Code),
        },
        Item {
            icon: Icon::SIGMA,
            binding: Binding::InlineFormula,
            command: EditCommand::Format(Mark::Inline("$")),
        },
        Item {
            icon: Icon::SIGMA,
            binding: Binding::Formula,
            command: EditCommand::Insert(Insert::Formula),
        },
        Item {
            icon: Icon::TEXT_ALIGN_CENTER,
            binding: Binding::Rule,
            command: EditCommand::Insert(Insert::Rule),
        },
    ]
}

fn formats() -> [Item; 5] {
    [
        Item {
            icon: Icon::BOLD,
            binding: Binding::Bold,
            command: EditCommand::Format(Mark::Inline("**")),
        },
        Item {
            icon: Icon::ITALIC,
            binding: Binding::Italic,
            command: EditCommand::Format(Mark::Inline("*")),
        },
        Item {
            icon: Icon::STRIKETHROUGH,
            binding: Binding::Strike,
            command: EditCommand::Format(Mark::Inline("~~")),
        },
        Item {
            icon: Icon::CODE_XML,
            binding: Binding::InlineCode,
            command: EditCommand::Format(Mark::Inline("`")),
        },
        Item {
            icon: Icon::HIGHLIGHTER,
            binding: Binding::Highlight,
            command: EditCommand::Format(Mark::Inline("==")),
        },
    ]
}

pub(super) const HEADING_ITEMS: [(Icon, Mark, Binding); 6] = [
    (
        Icon::HEADING_1,
        Mark::Heading(HEADINGS[0]),
        Binding::Heading1,
    ),
    (
        Icon::HEADING_2,
        Mark::Heading(HEADINGS[1]),
        Binding::Heading2,
    ),
    (
        Icon::HEADING_3,
        Mark::Heading(HEADINGS[2]),
        Binding::Heading3,
    ),
    (
        Icon::HEADING_4,
        Mark::Heading(HEADINGS[3]),
        Binding::Heading4,
    ),
    (
        Icon::HEADING_5,
        Mark::Heading(HEADINGS[4]),
        Binding::Heading5,
    ),
    (
        Icon::HEADING_6,
        Mark::Heading(HEADINGS[5]),
        Binding::Heading6,
    ),
];

fn paragraph_items() -> impl Iterator<Item = (Icon, Mark, Binding)> {
    [
        (Icon::LIST, Mark::Bullet, Binding::Bullet),
        (Icon::LIST_ORDERED, Mark::Ordered, Binding::Ordered),
        (Icon::SQUARE_CHECK, Mark::Task, Binding::Task),
    ]
    .into_iter()
    .chain(HEADING_ITEMS)
    .chain([
        (Icon::ALIGN_LEFT, Mark::Text, Binding::Paragraph),
        (Icon::QUOTE, Mark::Quote, Binding::Quote),
    ])
}

fn paragraphs(ui: &mut Ui<'_>, context: &Context<'_>) -> Option<EditCommand> {
    // 除去窗口和面板边距，以及两条分隔线，让末尾的正文和引用也能直接点到。
    let height = (ui.window_size().1 - 36.) / paragraph_items().count() as f32;
    ui.with_theme(fit_row(ui, height), |ui| paragraph_choices(ui, context))
}

fn paragraph_choices(ui: &mut Ui<'_>, context: &Context<'_>) -> Option<EditCommand> {
    let current = Mark::at(context.source, &context.selection, context.reader);
    // 混选正文和代码时仍允许处理正文，具体变换逐行跳过代码。
    let disabled = current.is_none()
        && context.reader.block_at(context.selection.start)
            == context.reader.block_at(context.selection.end);
    let mut choice = None;
    for (icon, mark, binding) in paragraph_items() {
        if matches!(mark, Mark::Heading("# ") | Mark::Quote) {
            ui.menu_separator();
        }
        let selected = current == Some(mark);
        if menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
            let label = match binding {
                Binding::Paragraph => "正文",
                _ => binding.label(),
            };
            let button = binding.labeled_menu(ui, icon, label).disabled(disabled);
            if selected {
                button.aria_description("当前段落类型").clicked()
            } else {
                button.clicked()
            }
        }) {
            choice = Some(EditCommand::Format(mark));
        }
    }
    choice
}

fn commands(ui: &mut Ui<'_>, items: &[Item]) -> Option<EditCommand> {
    // 窄窗放大文字时将快捷键换行，给父菜单保留可点击的区域。
    let stacked = ui.window_size().0 < 400. * ui.theme().text_scale;
    let row = (ui.window_size().1 - 18.) / items.len() as f32;
    // 双行菜单项上下各有 6 像素内边距，两行间隔 1 像素。
    let line = if stacked { (row - 13.) / 2. } else { row };
    ui.with_theme(fit_row(ui, line), |ui| {
        let mut choice = None;
        for item in items {
            let shortcut = item.binding.key(ui);
            let label = match item.binding {
                Binding::Table => "插入表格",
                binding => binding.label(),
            };
            let button = item.icon.menu(ui, label);
            let button = match shortcut {
                Some(key) if stacked => button.description(key),
                Some(key) => button.shortcut(key),
                None => button,
            };
            if button.clicked() {
                choice = Some(item.command);
            }
        }
        choice
    })
}

pub(super) fn submenu<T>(
    ui: &mut Ui<'_>,
    label: &str,
    icon: Icon,
    content: impl FnOnce(&mut Ui<'_>) -> Option<T>,
) -> Option<T> {
    let theme = ui.theme();
    let image = icon.bitmap(ui, theme.foreground);
    menu_row(ui, Some(Icon::CHEVRON_RIGHT), |ui| {
        popup::submenu(ui, label, &image, |ui| ui.with_theme(theme, content)).flatten()
    })
}

pub(super) struct Context<'a> {
    pub source: &'a str,
    pub reader: &'a Reader,
    pub selection: Range<usize>,
    pub at: usize,
}

enum ClipboardEdit {
    Select(Range<usize>),
    Replace(Range<usize>, String),
}

fn clipboard_items(
    ui: &mut Ui<'_>,
    source: &str,
    selection: &Range<usize>,
    shortcut: impl Fn(Binding, &Ui<'_>) -> Option<Shortcut>,
    paste: impl FnOnce(&Ui<'_>, &Range<usize>) -> Option<String>,
) -> Option<ClipboardEdit> {
    let empty = selection.start == selection.end;
    let l = ui.locale();
    let mut chosen = None;
    let plain_paste = shortcut(Binding::PastePlain, ui);
    // 主菜单和插入子菜单并排需要约 480 像素。窄窗把最长的快捷键移到提示里。
    let compact = ui.window_size().0 < 480. * ui.theme().text_scale;
    for (label, icon, shortcut, disabled, action) in [
        (
            l.cut,
            Icon::SCISSORS,
            shortcut(Binding::Cut, ui),
            empty,
            Action::Cut,
        ),
        (
            l.copy,
            Icon::COPY,
            shortcut(Binding::Copy, ui),
            empty,
            Action::Copy,
        ),
        (
            l.paste,
            Icon::CLIPBOARD_PASTE,
            shortcut(Binding::Paste, ui),
            false,
            Action::Paste,
        ),
        (
            "粘贴为纯文本",
            Icon::CLIPBOARD_TYPE,
            plain_paste,
            false,
            Action::PastePlain,
        ),
        (
            l.select_all,
            Icon::SQUARE_DASHED,
            shortcut(Binding::SelectAll, ui),
            source.is_empty(),
            Action::SelectAll,
        ),
    ] {
        let button = icon.menu(ui, label).disabled(disabled);
        let button = match shortcut {
            Some(key) if compact && shortcut == plain_paste => {
                let response = button.aria_description(key).response();
                tooltip(ui, &response, key);
                response
            }
            Some(key) => button.shortcut(key).response(),
            None => button.response(),
        };
        if button.clicked() {
            chosen = Some(action);
        }
    }
    clipboard_edit(ui, source, selection, chosen?, paste)
}

fn clipboard_edit(
    ui: &mut Ui<'_>,
    source: &str,
    selection: &Range<usize>,
    action: Action,
    paste: impl FnOnce(&Ui<'_>, &Range<usize>) -> Option<String>,
) -> Option<ClipboardEdit> {
    let range = selection.start.min(selection.end)..selection.start.max(selection.end);
    let replace = |text: Option<String>| match text {
        Some(text) if !text.is_empty() => ClipboardEdit::Replace(range.clone(), text),
        _ => ClipboardEdit::Select(selection.clone()),
    };
    let edit = match action {
        Action::SelectAll => ClipboardEdit::Select(0..source.len()),
        Action::Copy => {
            ui.copy_text(source.get(range)?);
            ClipboardEdit::Select(selection.clone())
        }
        Action::Cut => {
            ui.copy_text(source.get(range.clone())?);
            ClipboardEdit::Replace(range, String::new())
        }
        Action::Paste => replace(paste(ui, &range)),
        Action::PastePlain => replace(ui.clipboard_text()),
    };
    Some(edit)
}

fn context_menu<R>(
    ui: &mut Ui<'_>,
    field: &Response,
    items: impl FnOnce(&mut Ui<'_>) -> R,
) -> Option<R> {
    let theme = interface_theme(ui.theme());
    ui.with_theme(theme, |ui| popup::context_menu(ui, field, items))
}

pub(super) fn title_menu(ui: &mut Ui<'_>, field: &Response, name: &str) -> bool {
    let Some(selection) = ui.text_selection(field) else {
        return false;
    };
    let range = selection.anchor..selection.caret;
    let Some(choice) = context_menu(ui, field, |ui| {
        clipboard_items(
            ui,
            name,
            &range,
            |binding, _| binding.default_key(),
            |ui, _| ui.clipboard_text(),
        )
    }) else {
        return false;
    };
    if let Some(edit) = choice {
        match edit {
            ClipboardEdit::Select(range) => ui.select_text(field, range),
            ClipboardEdit::Replace(range, text) => {
                // 与单行输入框的键盘粘贴一致，换行变为空格。
                ui.replace_text(field, range, &text.replace(['\r', '\n'], " "));
            }
        }
        ui.focus(field);
    }
    true
}

impl Context<'_> {
    pub fn show(
        self,
        ui: &mut Ui<'_>,
        target: &Response,
        splice: impl FnOnce(Range<usize>, &str) -> Edit,
    ) -> Option<Option<Request>> {
        let theme = interface_theme(ui.theme());
        ui.with_theme(theme, |ui| {
            popup::cascading_menu(ui, target, |ui| {
                let clicked = &self.reader.blocks[self.reader.block_at(self.at)];
                // 代码块多一项复制操作。更长的表格菜单仍按行列操作分组滚动。
                let rows = if clicked.is_code() { 9. } else { 8. };
                let theme = fit_row(ui, (ui.window_size().1 - 28.) / rows);
                ui.with_theme(theme, |ui| self.items(ui, clicked, splice))
            })
        })
    }

    fn items(
        self,
        ui: &mut Ui<'_>,
        clicked: &Block,
        splice: impl FnOnce(Range<usize>, &str) -> Edit,
    ) -> Option<Request> {
        let mut image = None;
        let edit = clipboard_items(
            ui,
            self.source,
            &self.selection,
            Binding::key,
            |ui, range| {
                let text = paste::clipboard(ui, self.source, self.reader, range);
                if text.as_deref().is_none_or(str::is_empty) {
                    image = paste::screenshot(ui, self.reader, range);
                }
                text
            },
        );
        if image.is_some() {
            return image;
        }
        if self.at <= clicked.range.end && clicked.copy_code_item(ui) {
            return Some(Request::Select(self.selection));
        }
        ui.menu_separator();
        let block = if let Some(position) = Position::at(self.reader, &(self.at..self.at)) {
            if let Some(edit) = position.menu(ui, self.source, &self.selection) {
                return Some(Request::Replace(edit));
            }
            ui.menu_separator();
            None
        } else {
            let paragraph = submenu(ui, "段落", Icon::PILCROW, |ui| paragraphs(ui, &self));
            let insert = submenu(ui, "插入", Icon::SQUARE_PLUS, |ui| {
                commands(ui, &insertions())
            });
            paragraph.or(insert)
        };
        let format = submenu(ui, "格式", Icon::TYPE, |ui| commands(ui, &formats()));
        if let Some(command) = block.or(format) {
            return Some(Request::Command(command, self.selection));
        }
        edit.map(|edit| match edit {
            ClipboardEdit::Select(range) => Request::Select(range),
            ClipboardEdit::Replace(range, text) => Request::Replace(splice(range, &text)),
        })
    }
}

// 在选区内右击时源码框保留选区，单独记住打开菜单时命中的单元格位置。
fn source_hit(
    ui: &mut Ui<'_>,
    field: &Response,
    source: &str,
    range: Range<usize>,
    selection: &Range<usize>,
) -> usize {
    if selection.start == selection.end {
        return selection.end;
    }
    let key = (field.id(), "source-menu-hit");
    if field.secondary_clicked()
        && let Some(point) = ui.pointer()
    {
        let at = hit::offset_at(
            ui,
            source,
            range,
            hit::Content::Raw(Font::mono(ui.theme().font_size)),
            source_bounds(ui, field),
            point,
            line_metrics(ui).1,
        );
        ui.local_mut(key, || at, |slot| *slot = at);
        return at;
    }
    ui.local(key, || selection.end)
}

impl Editor {
    pub(super) fn text_shortcuts(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let &[chord] = input.shortcuts.as_slice() else {
            return;
        };
        if !input.preedit.is_empty() || !self.editing_field().is_some_and(|r| r.focused()) {
            return;
        }
        // 保留原生的文本操作和辅助功能按键，只截住已经改过的字符组合。
        if let KeyCode::Char(_) = chord.key
            && let &[key @ (Key::Undo | Key::Redo | Key::Copy | Key::Cut | Key::SelectAll)] =
                input.keys.as_slice()
        {
            let original = match key {
                Key::Undo => Binding::Undo,
                Key::Redo => Binding::Redo,
                Key::Copy => Binding::Copy,
                Key::Cut => Binding::Cut,
                _ => Binding::SelectAll,
            };
            if original.key(ui) == Some(chord)
                || chord == Shortcut::command('z').shift()
                    && Binding::Redo.key(ui) == Binding::Redo.default_key()
                    && !Binding::all().iter().any(|b| ui.key_for(*b) == Some(chord))
            {
                return;
            }
            ui.take_key(key);
        }
        let Some(binding) = [
            Binding::Undo,
            Binding::Redo,
            Binding::Cut,
            Binding::Copy,
            Binding::SelectAll,
        ]
        .into_iter()
        .find(|&b| ui.key_for(b) == Some(chord)) else {
            return;
        };
        let action = match binding {
            Binding::Undo => {
                self.pending_edit = Some(PendingEdit::Undo);
                return;
            }
            Binding::Redo => {
                self.pending_edit = Some(PendingEdit::Redo);
                return;
            }
            Binding::Cut => Action::Cut,
            Binding::Copy => Action::Copy,
            _ => Action::SelectAll,
        };
        let selection = self.selection();
        if selection.start == selection.end && !matches!(action, Action::SelectAll) {
            return;
        }
        match clipboard_edit(ui, source, &selection, action, |_, _| None) {
            Some(ClipboardEdit::Select(range)) => self.perform(ui, source, Request::Select(range)),
            Some(ClipboardEdit::Replace(range, text)) => {
                self.replace_clipboard(ui, source, range, &text)
            }
            None => {}
        }
    }

    // 先取出会被原生方向键、复制或粘贴占用的命令，保留选区与剪贴板。
    pub(crate) fn take_input_shortcut(&self, ui: &mut Ui<'_>) -> Option<EditCommand> {
        if !self.accepts_shortcut(ui) {
            return None;
        }
        if let &[chord] = ui.input().shortcuts.as_slice()
            && let KeyCode::Named(key @ (Key::Up | Key::Down)) = chord.key
            && let Some(action) = LineAction::shortcut(ui)
        {
            ui.take_key(key);
            return Some(EditCommand::Lines(action));
        }
        if super::paste::displaced_text(ui) {
            return Self::shortcut(ui);
        }
        if ui.input().shortcuts.contains(&Binding::Code.key(ui)?)
            && ui.key_pressed_on(&self.editing_field()?, Key::Copy)
        {
            ui.take_key(Key::Copy);
            return Some(EditCommand::Insert(Insert::Code));
        }
        None
    }

    pub(crate) fn accepts_shortcut(&self, ui: &Ui<'_>) -> bool {
        !ui.input().shortcuts.is_empty()
            && ui.input().preedit.is_empty()
            && !self.search.focused
            && self.editing_field().is_some_and(|field| field.focused())
    }

    pub(crate) fn shortcut(ui: &Ui<'_>) -> Option<EditCommand> {
        if Binding::Link.pressed(ui) {
            return Some(EditCommand::Link);
        }
        if let Some(action) = LineAction::shortcut(ui) {
            return Some(EditCommand::Lines(action));
        }
        if let Some(action) = TableAction::shortcut(ui) {
            return Some(EditCommand::Table(action));
        }
        if let Some((_, mark, _)) = paragraph_items().find(|(_, _, binding)| binding.pressed(ui)) {
            return Some(EditCommand::Format(mark));
        }
        insertions()
            .into_iter()
            .chain(formats())
            .find(|item| item.binding.pressed(ui))
            .map(|item| item.command)
    }

    pub(crate) fn execute(&mut self, ui: &mut Ui<'_>, source: &str, command: EditCommand) {
        let selection = self.selection();
        self.perform(ui, source, Request::Command(command, selection));
    }

    pub(super) fn perform(&mut self, ui: &mut Ui<'_>, source: &str, request: Request) {
        let Some(input) = self.input else { return };
        let edit = match request {
            Request::OpenLink(address) => {
                self.open_link = Some(address);
                self.drag = None;
                return;
            }
            Request::Image(action) => {
                self.image_action = Some(action);
                return;
            }
            Request::Select(range) => {
                self.select_document(ui, &input, range);
                None
            }
            Request::Replace(edit) => Some(edit),
            Request::Command(command, selection) => {
                let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
                match command {
                    EditCommand::Format(mark) => mark.apply(source, selection, reader),
                    EditCommand::Lines(action) => action.apply(source, selection, reader),
                    EditCommand::Table(action) => Position::at(reader, &selection)
                        .and_then(|pos| pos.edit(source, &selection, action)),
                    EditCommand::Insert(insert) => {
                        // 表头和分隔行必须相邻，块级内容统一插到整张表下方。
                        let target = Position::at(reader, &selection)
                            .map_or(selection, |p| p.end()..p.end());
                        Some(insert.apply(source, target))
                    }
                    EditCommand::Link => {
                        self.link = Some(Link::new(source, selection, reader));
                        return;
                    }
                }
            }
        };
        if let Some(edit) = edit {
            self.apply_edit(ui, edit);
        }
        self.activate();
        ui.request_repaint();
    }

    pub(super) fn source_menu(&mut self, ui: &mut Ui<'_>, source: &str, field: &Response) {
        if !matches!(self.view, View::Source | View::Split) {
            return;
        }
        if field.secondary_clicked() && self.reader.is_none() {
            self.reader = Some(Reader::parse(source));
        }
        let Some(reader) = &self.reader else { return };
        let selection = self.selection();
        let context = Context {
            source,
            reader,
            at: source_hit(ui, field, source, self.input_range(source), &selection),
            selection,
        };
        match context.show(ui, field, splice) {
            Some(Some(request)) => self.perform(ui, source, request),
            // 源码视图的菜单和链接会按需解析 Markdown，关闭后不常驻整篇预览。
            None if self.view == View::Source && self.window.is_some() => self.release_preview(),
            _ => {}
        }
    }
}
