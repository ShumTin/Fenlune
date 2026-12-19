use std::ops::Range;

use cpui::{Key, Shortcut, Ui};
use fenlune_editor::{Edit, splice};
use pulldown_cmark::Alignment;

use crate::app::shortcuts::Binding;
use crate::reader::table::{Cell, TableRow};
use crate::reader::{Block, Reader};
use crate::style::{Icon, menu_row};

use super::Editor;
use super::live::at_vertical_edge;
use super::menu::{Request, submenu};
use super::pairs::escaped;

mod scroll;
pub(super) use scroll::Viewports;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TableAction {
    Above,
    Below,
    Left,
    Right,
    RemoveRow,
    RemoveColumn,
    Align(Alignment),
}

impl TableAction {
    const ROWS: [(Self, Binding, Icon); 6] = [
        (Self::Above, Binding::InsertAbove, Icon::ARROW_UP),
        (Self::Below, Binding::InsertRow, Icon::ARROW_DOWN),
        (Self::Left, Binding::InsertLeft, Icon::INDENT_DECREASE),
        (Self::Right, Binding::InsertRight, Icon::INDENT_INCREASE),
        (Self::RemoveRow, Binding::RemoveRow, Icon::TABLE_ROWS_SPLIT),
        (
            Self::RemoveColumn,
            Binding::RemoveColumn,
            Icon::TABLE_COLUMNS_SPLIT,
        ),
    ];

    const ALIGNMENTS: [(&str, Alignment, Binding); 4] = [
        ("左对齐", Alignment::Left, Binding::AlignLeft),
        ("居中", Alignment::Center, Binding::AlignCenter),
        ("右对齐", Alignment::Right, Binding::AlignRight),
        ("恢复默认", Alignment::None, Binding::AlignDefault),
    ];

    pub(super) fn shortcut(ui: &Ui<'_>) -> Option<Self> {
        // 下方插入行的原生回车键已在输入框处理前接管。
        for (action, binding, _) in Self::ROWS {
            if action != Self::Below && binding.pressed(ui) {
                return Some(action);
            }
        }
        Self::ALIGNMENTS
            .into_iter()
            .find(|item| item.2.pressed(ui))
            .map(|(_, value, _)| Self::Align(value))
    }
}

pub(super) struct Position<'a> {
    blocks: &'a [Block],
    row: usize,
    col: usize,
}

impl<'a> Position<'a> {
    pub fn at(reader: &'a Reader, selection: &Range<usize>) -> Option<Self> {
        let target = selection.start.min(selection.end)..selection.start.max(selection.end);
        let index = reader.block_at(target.start);
        let row = reader.blocks[index].table_row()?;
        let col = row.column_at(&target)?;
        Some(Self::new(reader, index, row, col))
    }

    fn new(reader: &'a Reader, index: usize, row: &TableRow, col: usize) -> Self {
        let start = index - row.index;
        let blocks = &reader.blocks[start..];
        let count = 1 + blocks[1..]
            .iter()
            .take_while(|b| b.table_row().is_some_and(|r| r.index > 0))
            .count();
        Self {
            blocks: &blocks[..count],
            row: row.index,
            col,
        }
    }

    pub fn end(&self) -> usize {
        self.blocks[self.blocks.len() - 1].range.end
    }

    fn line(&self, index: usize) -> &TableRow {
        self.blocks[index].table_row().expect("表格的行连续排列")
    }

    fn cell(&self) -> &Cell {
        &self.line(self.row).cells[self.col]
    }

    fn columns(&self) -> usize {
        self.line(0).cells.len()
    }

    fn caret(&self, row: usize, col: usize) -> Request {
        let end = self.line(row).cells[col].content.end;
        Request::Select(end..end)
    }

    fn previous(&self) -> Request {
        if self.col > 0 {
            self.caret(self.row, self.col - 1)
        } else if self.row > 0 {
            self.caret(self.row - 1, self.columns() - 1)
        } else {
            let start = self.cell().content.start;
            Request::Select(start..start)
        }
    }

    fn next(&self) -> Option<Request> {
        if self.col + 1 < self.columns() {
            Some(self.caret(self.row, self.col + 1))
        } else if self.row + 1 < self.blocks.len() {
            Some(self.caret(self.row + 1, 0))
        } else {
            None
        }
    }

    fn line_below(&self) -> Option<Request> {
        (self.row + 1 < self.blocks.len()).then(|| self.caret(self.row + 1, self.col))
    }

    fn leave(&self, source: &str) -> Request {
        let end = self.end();
        let rest = &source[end..];
        // Markdown 把紧跟表格的普通文字也当作一行数据，正文前必须留一行空白。
        if rest.starts_with("\n\n") {
            Request::Select(end + 2..end + 2)
        } else if rest.starts_with('\n') {
            Request::Replace(splice(end + 1..end + 1, "\n"))
        } else {
            Request::Replace(splice(end..end, "\n\n"))
        }
    }

    // 从文稿首尾或源码视图进入时，光标可能恰好落在外侧竖线以外。
    fn edge_key(reader: &'a Reader, source: &str, key: Key, at: usize) -> Option<Request> {
        let index = reader.block_at(at);
        let block = &reader.blocks[index];
        let row = block.table_row()?;
        if at == block.range.start {
            let start = row.cells[0].content.start;
            return match key {
                Key::Delete => Some(Request::Select(at..at)),
                Key::Tab | Key::Right => Some(Request::Select(start..start)),
                Key::Enter if row.index == 0 => Some(Request::Replace(Edit {
                    target: at..at,
                    text: "\n\n".to_owned(),
                    selection: at..at,
                })),
                Key::Enter => Some(Self::new(reader, index, row, 0).leave(source)),
                _ => None,
            };
        }
        if at != block.range.end {
            return None;
        }
        let end = row.cells.last()?.content.end;
        match key {
            Key::Backspace => Some(Request::Select(at..at)),
            Key::Tab => Some(Request::Select(end..end)),
            Key::Enter => Some(Self::new(reader, index, row, 0).leave(source)),
            _ => None,
        }
    }

    fn insert_after(&self, row: usize, col: usize) -> Edit {
        let end = self.blocks[row].range.end;
        let blank = "     |";
        let text = format!("\n|{}", blank.repeat(self.columns()));
        let at = end + "\n| ".len() + blank.len() * col;
        Edit {
            target: end..end,
            text,
            selection: at..at,
        }
    }

    fn insert_below(&self) -> Edit {
        self.insert_after(self.row, self.col)
    }

    fn remove_row(&self) -> Edit {
        let previous = &self.blocks[self.row - 1];
        let at = self.line(self.row - 1).cells[self.col].content.end;
        Edit {
            target: previous.range.end..self.blocks[self.row].range.end,
            text: String::new(),
            selection: at..at,
        }
    }

    fn alignment_menu(&self, ui: &mut Ui<'_>) -> Option<Alignment> {
        let current = self.line(0).columns[self.col];
        let mut choice = None;
        for (label, value, binding) in TableAction::ALIGNMENTS {
            let selected = current == value;
            if menu_row(ui, selected.then_some(Icon::CHECK), |ui| {
                let shortcut = binding.key(ui);
                let item = ui
                    .menu_item(label)
                    .when_some(shortcut, |item, key| item.shortcut(key));
                if selected {
                    item.aria_description("当前列对齐方式").clicked()
                } else {
                    item.clicked()
                }
            }) {
                choice = Some(value);
            }
        }
        choice
    }

    fn align_column(
        &self,
        source: &str,
        value: Alignment,
        selection: &Range<usize>,
    ) -> Option<Edit> {
        let header = self.line(0);
        if header.columns[self.col] == value {
            return None;
        }
        let span = header.separator.get(self.col)?;
        let raw = source.get(span.clone())?;
        let start = span.end - raw.trim_start().len();
        let target = start..start + raw.trim().len();
        let dashes = raw.trim().trim_matches(':');
        if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
            return None;
        }
        let text = match value {
            Alignment::Left => format!(":{dashes}"),
            Alignment::Center => format!(":{dashes}:"),
            Alignment::Right => format!("{dashes}:"),
            Alignment::None => dashes.to_owned(),
        };
        // 只改目标列的对齐标记。分隔行下方的光标和跨行反向选区跟着字节差移动。
        let shift = |at: usize| {
            if at >= target.end {
                at - target.len() + text.len()
            } else {
                at.min(start + text.len())
            }
        };
        let selection = shift(selection.start)..shift(selection.end);
        Some(Edit {
            target,
            text,
            selection,
        })
    }

    fn enabled(&self, action: TableAction) -> bool {
        match action {
            TableAction::Above | TableAction::RemoveRow => self.row > 0,
            TableAction::RemoveColumn => self.columns() > 1,
            _ => true,
        }
    }

    pub(super) fn edit(
        &self,
        source: &str,
        selection: &Range<usize>,
        action: TableAction,
    ) -> Option<Edit> {
        if !self.enabled(action) {
            return None;
        }
        match action {
            TableAction::Above => Some(self.insert_after(self.row - 1, self.col)),
            TableAction::Below => Some(self.insert_below()),
            TableAction::Left => self.change_column(source, Column::Insert(self.col)),
            TableAction::Right => self.change_column(source, Column::Insert(self.col + 1)),
            TableAction::RemoveRow => Some(self.remove_row()),
            TableAction::RemoveColumn => self.change_column(source, Column::Remove(self.col)),
            TableAction::Align(value) => self.align_column(source, value, selection),
        }
    }

    pub fn menu(&self, ui: &mut Ui<'_>, source: &str, selection: &Range<usize>) -> Option<Edit> {
        let mut choice = None;
        for (action, binding, icon) in TableAction::ROWS {
            let shortcut = binding.key(ui);
            let label = if action == TableAction::Below {
                "下方插入行"
            } else {
                binding.label()
            };
            let button = icon
                .menu(ui, label)
                .when_some(shortcut, |item, key| item.shortcut(key))
                .disabled(!self.enabled(action))
                .response();
            // 只在弹出时露出整组行列操作，之后可自由滚动到剪贴板和格式。
            if action == TableAction::RemoveColumn && ui.input().secondary {
                ui.scroll_into_view(&button);
            }
            if button.clicked() {
                choice = Some(action);
            }
        }
        if let Some(value) = submenu(ui, "列对齐", Icon::TEXT_ALIGN_CENTER, |ui| {
            self.alignment_menu(ui)
        }) {
            choice = Some(TableAction::Align(value));
        }
        self.edit(source, selection, choice?)
    }

    // 只重组列边界，不重新生成单元格内容。表头分隔行也按同一列号修改。
    fn change_column(&self, source: &str, change: Column) -> Option<Edit> {
        let range = self.blocks.first()?.range.start..self.blocks.last()?.range.end;
        let mut text = String::new();
        for (i, block) in self.blocks.iter().enumerate() {
            let row = block.table_row()?;
            if i > 0 {
                text.push('\n');
            }
            let mut lines = source[block.range.clone()].split('\n');
            let line = lines.next()?;
            let start = block.range.start;
            let spans = row.cells.iter().map(|c| c.span.clone()).collect::<Vec<_>>();
            change.write(
                &mut text,
                source,
                start..start + line.len(),
                &spans,
                "     ",
            );
            if i == 0 {
                text.push('\n');
                let start = start + line.len() + 1;
                change.write(
                    &mut text,
                    source,
                    start..block.range.end,
                    &row.separator,
                    " --- ",
                );
            }
        }
        // 复核表头和每一行，避免边缘空格、反斜杠或缩进改变表格结构。
        let reader = Reader::parse(&text);
        let count = match change {
            Column::Insert(_) => self.columns() + 1,
            Column::Remove(_) => self.columns() - 1,
        };
        if reader.blocks.len() != self.blocks.len()
            || !reader
                .blocks
                .iter()
                .all(|b| b.table_row().is_some_and(|r| r.cells.len() == count))
        {
            return None;
        }
        let column = match change {
            Column::Insert(i) => i,
            Column::Remove(i) => i.min(count - 1),
        };
        let at = range.start
            + reader.blocks[self.row].table_row()?.cells[column]
                .content
                .end;
        Some(Edit {
            target: range,
            text,
            selection: at..at,
        })
    }
}

// 只约束即时模式的单元格输入。源码和分栏左侧仍可逐字编辑分隔符与换行。
pub(super) fn cell_edit(source: &str, reader: &Reader, edit: Edit) -> Edit {
    let Some(row) = reader.blocks[reader.block_at(edit.target.start)].table_row() else {
        return edit;
    };
    let Some(index) = row.column_at(&edit.target) else {
        return edit;
    };
    let span = &row.cells[index].span;
    let left = &source[span.start..edit.target.start];
    let right = &source[edit.target.end..span.end];
    let inserted = edit.text.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let mut text = String::from(left);
    append_escaped(&mut text, &inserted);
    let mut caret = span.start + text.len();
    append_escaped(&mut text, right);
    let trailing = source[span.end..].starts_with('|');
    if text.trim_matches([' ', '\t']).is_empty() {
        if !source[..span.start].ends_with('|') {
            text.insert(0, '|');
            caret += 1;
        }
        if !trailing {
            text.push('|');
        }
    } else if trailing && escaped(&text) {
        // 紧挨分隔符的反斜杠不能把相邻一列吞进当前单元格。
        text.push(' ');
    }
    Edit {
        target: span.clone(),
        text,
        selection: caret..caret,
    }
}

fn append_escaped(out: &mut String, value: &str) {
    for ch in value.chars() {
        if ch == '|' && !escaped(out) {
            out.push('\\');
        }
        out.push(ch);
    }
}

#[derive(Clone, Copy)]
enum Column {
    Insert(usize),
    Remove(usize),
}

impl Column {
    fn write(
        self,
        out: &mut String,
        source: &str,
        line: Range<usize>,
        spans: &[Range<usize>],
        blank: &str,
    ) {
        let prefix = &source[line.start..spans[0].start];
        let suffix = &source[spans[spans.len() - 1].end..line.end];
        let mut parts: Vec<_> = spans.iter().map(|s| &source[s.clone()]).collect();
        match self {
            Self::Insert(at) => parts.insert(at, blank),
            Self::Remove(at) => {
                parts.remove(at);
            }
        }
        out.push_str(prefix);
        // 没有外侧竖线时，首尾空格或只剩一列可能不再能解析成表格。
        if !prefix.ends_with('|') && (parts.len() == 1 || parts[0].trim().is_empty()) {
            out.push('|');
        }
        let close = !suffix.starts_with('|')
            && (parts.len() == 1 || parts[parts.len() - 1].trim().is_empty());
        for (i, value) in parts.iter().enumerate() {
            if i > 0 {
                out.push('|');
            }
            out.push_str(value);
            if (i + 1 < parts.len() || close) && escaped(value) {
                out.push(' ');
            }
        }
        if close {
            out.push('|');
        }
        out.push_str(suffix);
    }
}

impl Editor {
    pub(super) fn insert_row_below(&mut self, ui: &mut Ui<'_>, source: &str) {
        let selection = self.selection();
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        if let Some(position) = Position::at(reader, &selection) {
            let edit = position.insert_below();
            ui.take_key(Key::Enter);
            self.perform(ui, source, Request::Replace(edit));
        }
    }

    pub(super) fn table_shortcut(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        chord: Shortcut,
    ) -> bool {
        let commands = [
            Binding::NextCell,
            Binding::PreviousCell,
            Binding::NextRow,
            Binding::CellBreak,
            Binding::LeaveTable,
        ];
        let action = commands
            .into_iter()
            .find(|binding| binding.key(ui) == Some(chord));
        let original = commands
            .into_iter()
            .find(|binding| binding.default_key() == Some(chord));
        let key = match action.or(original) {
            Some(Binding::PreviousCell | Binding::NextCell) => Key::Tab,
            Some(_) => Key::Enter,
            None if Some(chord) == Binding::Indent.key(ui)
                || Some(chord) == Binding::Outdent.key(ui) =>
            {
                Key::Tab
            }
            _ => return false,
        };
        let Some(reader) = &self.reader else {
            return false;
        };
        let selection = self.selection();
        let request =
            if let Some(position) = Position::at(reader, &selection) {
                match action {
                    Some(Binding::PreviousCell) => Some(position.previous()),
                    Some(Binding::NextCell) => Some(position.next().unwrap_or_else(|| {
                        Request::Replace(position.insert_after(position.row, 0))
                    })),
                    Some(Binding::NextRow) => Some(
                        position
                            .line_below()
                            .unwrap_or_else(|| Request::Replace(position.insert_below())),
                    ),
                    Some(Binding::CellBreak) => {
                        let target =
                            selection.start.min(selection.end)..selection.start.max(selection.end);
                        Some(Request::Replace(cell_edit(
                            source,
                            reader,
                            splice(target, "<br>"),
                        )))
                    }
                    Some(Binding::LeaveTable) => Some(position.leave(source)),
                    // 表格内拦下旧的换格键和正文缩进键，避免改动行结构。
                    _ => None,
                }
            } else if selection.start == selection.end
                && let Some(edge) = Position::edge_key(reader, source, key, selection.end)
            {
                action.map(|_| edge)
            } else {
                return false;
            };
        ui.take_key(key);
        if let Some(request) = request {
            self.perform(ui, source, request);
        }
        true
    }

    pub(super) fn table_key(&mut self, ui: &mut Ui<'_>, source: &str, key: Key) -> bool {
        if matches!(key, Key::Tab | Key::Enter) {
            return false;
        }
        let Some(reader) = &self.reader else {
            return false;
        };
        let selection = self.selection();
        let Some(position) = Position::at(reader, &selection) else {
            if selection.start != selection.end || key == Key::Right && ui.input().shift {
                return false;
            }
            let Some(request) = Position::edge_key(reader, source, key, selection.end) else {
                return false;
            };
            ui.take_key(key);
            self.perform(ui, source, request);
            return true;
        };
        let cell = &position.cell().content;
        let request = match key {
            _ if selection.start != selection.end => return false,
            Key::Backspace if selection.end <= cell.start => None,
            Key::Delete if selection.end >= cell.end => None,
            Key::Left if selection.end <= cell.start && !ui.input().shift => {
                Some(position.previous())
            }
            Key::Right if selection.end >= cell.end && !ui.input().shift => position.next(),
            Key::Up | Key::Down if !ui.input().shift => {
                let Some(field) = self.editing_field() else {
                    return false;
                };
                let Some(cursor) = ui.text_selection(&field) else {
                    return false;
                };
                if !at_vertical_edge(key, cursor.caret_rect, field.rect()) {
                    return false;
                }
                if key == Key::Up {
                    position
                        .row
                        .checked_sub(1)
                        .map(|row| position.caret(row, position.col))
                } else {
                    position.line_below()
                }
            }
            _ => return false,
        };
        ui.take_key(key);
        if let Some(request) = request {
            self.perform(ui, source, request);
        }
        true
    }
}
