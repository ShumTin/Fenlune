use std::ops::Range;

use cpui::{Font, Key, Response, Shortcut, Ui};

use crate::reader::{Reader, hit};
use crate::style::{Icon, menu_row, tooltip};

use super::format::{Edit, HEADINGS, Mark};
use super::insert::Insert;
use super::link::Link;
use super::live::line_metrics;
use super::table::{Position, insert_row_shortcut};
use super::{Editor, ImageAction, View, paste, source_bounds};

#[derive(Clone, Copy)]
pub(crate) enum EditCommand {
    Format(Mark),
    Insert(Insert),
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
    label: &'static str,
    icon: Icon,
    shortcut: Shortcut,
    command: EditCommand,
}

fn code_shortcut() -> Shortcut {
    Shortcut::command('c').shift()
}

fn insertions() -> [Item; 4] {
    [
        Item {
            label: "插入表格",
            icon: Icon::TABLE,
            shortcut: Shortcut::command('t'),
            command: EditCommand::Insert(Insert::Table),
        },
        Item {
            label: "插入代码块",
            icon: Icon::BRACES,
            shortcut: code_shortcut(),
            command: EditCommand::Insert(Insert::Code),
        },
        Item {
            label: "插入公式块",
            icon: Icon::SIGMA,
            shortcut: Shortcut::command('m').shift(),
            command: EditCommand::Insert(Insert::Formula),
        },
        Item {
            label: "分隔线",
            icon: Icon::TEXT_ALIGN_CENTER,
            shortcut: Shortcut::command('-').shift(),
            command: EditCommand::Insert(Insert::Rule),
        },
    ]
}

fn formats() -> [Item; 5] {
    [
        Item {
            label: "粗体",
            icon: Icon::BOLD,
            shortcut: Shortcut::command('b'),
            command: EditCommand::Format(Mark::Inline("**")),
        },
        Item {
            label: "斜体",
            icon: Icon::ITALIC,
            shortcut: Shortcut::command('i'),
            command: EditCommand::Format(Mark::Inline("*")),
        },
        Item {
            label: "删除线",
            icon: Icon::STRIKETHROUGH,
            shortcut: Shortcut::command('k').shift(),
            command: EditCommand::Format(Mark::Inline("~~")),
        },
        Item {
            label: "行内代码",
            icon: Icon::CODE_XML,
            shortcut: Shortcut::command('`'),
            command: EditCommand::Format(Mark::Inline("`")),
        },
        Item {
            label: "高亮",
            icon: Icon::HIGHLIGHTER,
            shortcut: Shortcut::command('h').shift(),
            command: EditCommand::Format(Mark::Inline("==")),
        },
    ]
}

pub(crate) fn format_shortcuts() -> impl Iterator<Item = (&'static str, Shortcut)> {
    formats()
        .into_iter()
        .chain(insertions())
        .map(|item| (item.label, item.shortcut))
        .chain([("下方插入行（表格）", insert_row_shortcut())])
}

pub(super) const HEADING_ICONS: [Icon; 6] = [
    Icon::HEADING_1,
    Icon::HEADING_2,
    Icon::HEADING_3,
    Icon::HEADING_4,
    Icon::HEADING_5,
    Icon::HEADING_6,
];

fn paragraphs(ui: &mut Ui<'_>, context: &Context<'_>) -> Option<EditCommand> {
    let current = Mark::at(context.source, &context.selection, context.reader);
    // 混选正文和代码时仍允许处理正文，具体变换逐行跳过代码。
    let disabled = current.is_none()
        && context.reader.block_at(context.selection.start)
            == context.reader.block_at(context.selection.end);
    let mut choice = None;
    for (label, icon, mark) in [
        ("无序列表", Icon::LIST, Mark::Bullet),
        ("有序列表", Icon::LIST_ORDERED, Mark::Ordered),
        ("任务列表", Icon::SQUARE_CHECK, Mark::Task),
        ("1级标题", HEADING_ICONS[0], Mark::Heading(HEADINGS[0])),
        ("2级标题", HEADING_ICONS[1], Mark::Heading(HEADINGS[1])),
        ("3级标题", HEADING_ICONS[2], Mark::Heading(HEADINGS[2])),
        ("4级标题", HEADING_ICONS[3], Mark::Heading(HEADINGS[3])),
        ("5级标题", HEADING_ICONS[4], Mark::Heading(HEADINGS[4])),
        ("6级标题", HEADING_ICONS[5], Mark::Heading(HEADINGS[5])),
        ("正文", Icon::ALIGN_LEFT, Mark::Text),
        ("引用", Icon::QUOTE, Mark::Quote),
    ] {
        if matches!(mark, Mark::Heading("# ") | Mark::Quote) {
            ui.menu_separator();
        }
        let selected = current == Some(mark);
        if menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
            let button = icon.menu(ui, label).disabled(disabled);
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
    let mut choice = None;
    // 窄窗放大文字时将快捷键换行，给父菜单保留可点击的区域。
    let stacked = ui.window_size().0 < 400. * ui.theme().text_scale;
    for item in items {
        let button = item.icon.menu(ui, item.label);
        let button = if stacked {
            button.description(item.shortcut)
        } else {
            button.shortcut(item.shortcut)
        };
        if button.clicked() {
            choice = Some(item.command);
        }
    }
    choice
}

fn submenu<T>(
    ui: &mut Ui<'_>,
    label: &str,
    icon: Icon,
    content: impl FnOnce(&mut Ui<'_>) -> Option<T>,
) -> Option<T> {
    let theme = ui.theme();
    let image = icon.bitmap(ui, theme.foreground);
    menu_row(ui, Some(Icon::CHEVRON_RIGHT), |ui| {
        ui.submenu(label)
            .icon(&image)
            .children(|ui| ui.with_theme(theme, content))
            .flatten()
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
    paste: impl FnOnce(&Ui<'_>, &Range<usize>) -> Option<String>,
) -> Option<ClipboardEdit> {
    let empty = selection.start == selection.end;
    let l = ui.locale();
    let mut chosen = None;
    let key = Shortcut::command;
    let plain_paste = key('v').shift();
    // 主菜单和插入子菜单并排需要约 480 像素。窄窗把最长的快捷键移到提示里。
    let compact = ui.window_size().0 < 480. * ui.theme().text_scale;
    for (label, icon, shortcut, disabled, action) in [
        (l.cut, Icon::SCISSORS, key('x'), empty, Action::Cut),
        (l.copy, Icon::COPY, key('c'), empty, Action::Copy),
        (
            l.paste,
            Icon::CLIPBOARD_PASTE,
            key('v'),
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
            key('a'),
            source.is_empty(),
            Action::SelectAll,
        ),
    ] {
        let button = icon.menu(ui, label).disabled(disabled);
        let button = if compact && shortcut == plain_paste {
            let response = button.aria_description(shortcut).response();
            tooltip(ui, &response, shortcut);
            response
        } else {
            button.shortcut(shortcut).response()
        };
        if button.clicked() {
            chosen = Some(action);
        }
    }
    let range = selection.start.min(selection.end)..selection.start.max(selection.end);
    let replace = |text: Option<String>| match text {
        Some(text) if !text.is_empty() => ClipboardEdit::Replace(range.clone(), text),
        _ => ClipboardEdit::Select(selection.clone()),
    };
    let edit = match chosen? {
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
    // 菜单统一使用界面字号，不跟随标题或正文字号放大。
    let theme = ui.theme().with_font_size(13.);
    ui.with_theme(theme, |ui| ui.context_menu(field).children(items))
}

pub(super) fn title_menu(ui: &mut Ui<'_>, field: &Response, name: &str) -> bool {
    let Some(selection) = ui.text_selection(field) else {
        return false;
    };
    let range = selection.anchor..selection.caret;
    let Some(choice) = context_menu(ui, field, |ui| {
        clipboard_items(ui, name, &range, |ui, _| ui.clipboard_text())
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
        context_menu(ui, target, |ui| {
            let mut image = None;
            let edit = clipboard_items(ui, self.source, &self.selection, |ui, range| {
                let text = paste::clipboard(ui, self.source, self.reader, range);
                if text.as_deref().is_none_or(str::is_empty) {
                    image = paste::screenshot(ui, self.reader, range);
                }
                text
            });
            if image.is_some() {
                return image;
            }
            ui.menu_separator();
            let block = if let Some(position) = Position::at(self.reader, &(self.at..self.at)) {
                if let Some(edit) = position.menu(ui, self.source) {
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
        })
    }
}

// 在选区内右击时源码框保留选区，单独记住打开菜单时命中的单元格位置。
fn source_hit(ui: &mut Ui<'_>, field: &Response, source: &str, selection: &Range<usize>) -> usize {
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
            0..source.len(),
            hit::Content::Raw(Font::ui(ui.theme().font_size)),
            source_bounds(ui, field),
            point,
            line_metrics(ui).1,
        );
        ui.local_mut(key, || at, |slot| *slot = at);
        return at;
    }
    ui.local(key, || selection.end)
}

pub(super) fn splice(target: Range<usize>, text: &str) -> Edit {
    let caret = target.start + text.len();
    Edit {
        target,
        text: text.to_owned(),
        selection: caret..caret,
    }
}

impl Editor {
    // CPUI 也把 Ctrl+Shift+C 映射为复制。仅当正文持有焦点时抢先处理，保留剪贴板。
    pub(crate) fn take_code_shortcut(&self, ui: &mut Ui<'_>) -> Option<EditCommand> {
        if !self.search.focused
            && ui.input().shortcuts.contains(&code_shortcut())
            && ui.key_pressed_on(&self.editing_field()?, Key::Copy)
        {
            ui.take_key(Key::Copy);
            return Some(EditCommand::Insert(Insert::Code));
        }
        None
    }

    pub(crate) fn shortcut(&self, ui: &Ui<'_>) -> Option<EditCommand> {
        if self.search.focused
            || !self.editing_field().is_some_and(|field| field.focused())
            || !ui.input().preedit.is_empty()
            || ui.input().shortcuts.is_empty()
        {
            return None;
        }
        if ui.shortcut_pressed(Shortcut::command('k')) {
            return Some(EditCommand::Link);
        }
        insertions()
            .into_iter()
            .chain(formats())
            .find(|item| ui.shortcut_pressed(item.shortcut))
            .map(|item| item.command)
    }

    pub(crate) fn execute(&mut self, ui: &mut Ui<'_>, source: &str, command: EditCommand) {
        let selection = self.selection(ui);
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
                ui.select_text(&input, range);
                None
            }
            Request::Replace(edit) => Some(edit),
            Request::Command(command, selection) => {
                let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
                match command {
                    EditCommand::Format(mark) => mark.apply(source, selection, reader),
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
        let selection = self.selection(ui);
        let context = Context {
            source,
            reader,
            at: source_hit(ui, field, source, &selection),
            selection,
        };
        if let Some(Some(request)) = context.show(ui, field, splice) {
            self.perform(ui, source, request);
        }
    }
}
