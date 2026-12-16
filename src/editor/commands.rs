use std::ops::Range;

use cpui::{Key, Ui};

use crate::reader::{Block, Reader};

use super::Editor;
use super::format::Edit;

impl Edit {
    // 输入第三个反引号时一次写入两行。沿用原插入点，语言名仍写在首行。
    pub(super) fn complete_fence(&mut self, source: &str, reader: &Reader) {
        if !self.target.is_empty() || !self.text.starts_with('`') || self.text.contains('\n') {
            return;
        }
        let at = self.target.start;
        if !matches!(source.as_bytes().get(at), None | Some(b'\n')) {
            return;
        }
        let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
        let line = &source[start..at];
        let ticks = line.trim_start_matches(' ');
        let indent = &line[..line.len() - ticks.len()];
        let info = self.text.trim_start_matches('`');
        let width = ticks.len() + self.text.len() - info.len();
        if width < 3 || indent.len() > 3 || !ticks.bytes().all(|b| b == b'`') || info.contains('`')
        {
            return;
        }
        if let Some(block) = Line::new(line, start, reader).block
            && !block.editable()
        {
            // 继续敲第四个反引号时，只同步紧邻且完全匹配的空围栏。
            if !block.is_code()
                || block.range.start != start
                || source.get(at + 1..block.range.end) != Some(line)
            {
                return;
            }
            self.target.end = block.range.end;
        }
        self.text.push('\n');
        self.text.push_str(indent);
        self.text.extend(std::iter::repeat_n('`', width));
    }
}

// 同一块可能含多行，行内位置相对当前行，提交时再换算为全文位置。
pub(super) struct Line<'a> {
    pub text: &'a str,
    start: usize,
    block: Option<&'a Block>,
}

impl<'a> Line<'a> {
    pub fn new(text: &'a str, start: usize, reader: &'a Reader) -> Self {
        let block = &reader.blocks[reader.block_at(start)];
        Self {
            text,
            start,
            block: (block.range.start <= start && start <= block.range.end).then_some(block),
        }
    }

    pub fn is_code(&self) -> bool {
        self.block.is_some_and(Block::is_code)
    }

    pub fn margin(&self) -> usize {
        let text = self.text.trim_start_matches([' ', '\t', '>']);
        self.text.len() - text.len()
    }

    pub fn item(&self) -> Option<Range<usize>> {
        let block = self.block?;
        if let Some(b) = block.bullet.filter(|_| block.range.start == self.start) {
            return Some(b.marker - self.start..b.content - self.start);
        }
        if !block.ordered_item() {
            return None;
        }
        let start = self.margin();
        let tail = self.text[start..].trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = self.text.len() - start - tail.len();
        if !(1..=9).contains(&digits) {
            return None;
        }
        let tail = tail.strip_prefix(['.', ')'])?;
        let rest = tail.trim_start_matches([' ', '\t']);
        if !tail.is_empty() && rest.len() == tail.len() {
            return None;
        }
        Some(start..self.text.len() - rest.len())
    }

    fn newline(&self, source: &str, reader: &Reader, caret: usize) -> Option<Edit> {
        let line = self.text;
        let mut text = String::from("\n");
        if self.is_code() {
            let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
            text.push_str(&line[..indent.min(caret - self.start)]);
        } else if let Some(item) = self.item() {
            if caret < self.start + item.end {
                return None;
            }
            if line[item.end..].trim().is_empty() {
                return shift_items(source, reader, caret..caret, ListLevel::outdent)
                    .or_else(|| Some(self.exit(item.start)));
            }
            let prefix = &line[item.clone()];
            if let Some(i) = prefix.find(['.', ')']) {
                let next = prefix[..i].parse::<u64>().ok()? + 1;
                text.push_str(&line[..item.start]);
                text.push_str(&next.to_string());
                text.push_str(&prefix[i..]);
            } else {
                text.push_str(&line[..item.end]);
            }
        } else {
            let margin = self.margin();
            let quote = line[..margin].rfind('>')?;
            if caret < self.start + margin {
                return None;
            }
            if margin == line.len() {
                return Some(self.exit(quote));
            }
            if self.block?.quotes == 0 {
                return None;
            }
            text.push_str(&line[..margin]);
        }
        let end = caret + text.len();
        Some(Edit {
            target: caret..caret,
            text,
            selection: end..end,
        })
    }

    fn exit(&self, offset: usize) -> Edit {
        let caret = self.start + offset;
        Edit {
            target: caret..self.start + self.text.len(),
            text: String::new(),
            selection: caret..caret,
        }
    }

    fn level(&self, source: &'a str) -> Option<ListLevel<'a>> {
        let item = self.item().filter(|_| !self.is_code())?;
        let prefix = &self.text[..item.start];
        // 引用符后的首个空格属于引用，不计入列表缩进。
        let indent = prefix
            .rsplit_once('>')
            .map_or(prefix, |(_, s)| s.strip_prefix([' ', '\t']).unwrap_or(s));
        if !indent.trim_matches([' ', '\t']).is_empty() {
            return None;
        }
        Some(ListLevel {
            above: &source[..self.start],
            quote: &prefix[..prefix.len() - indent.len()],
            indent: indent.len(),
            width: item.len().max(2),
        })
    }
}

struct ListLevel<'a> {
    above: &'a str,
    quote: &'a str,
    indent: usize,
    width: usize,
}

impl ListLevel<'_> {
    fn previous<'a>(&'a self, reader: &'a Reader) -> impl Iterator<Item = ListLevel<'a>> {
        let index = reader.block_at(self.above.len());
        reader.blocks[..index].iter().rev().map_while(|block| {
            let start = block.range.start;
            let raw = self.above[start..].split('\n').next()?;
            let level = Line::new(raw, start, reader).level(self.above)?;
            (level.quote == self.quote).then_some(level)
        })
    }

    fn indent(&self, reader: &Reader) -> isize {
        // 缩进到前一同级项的正文起点。无上级时避免四空格变成代码。
        match self.previous(reader).find(|p| p.indent <= self.indent) {
            Some(sibling) if sibling.indent == self.indent => sibling.width as isize,
            _ => self.width.min(3usize.saturating_sub(self.indent)) as isize,
        }
    }

    fn outdent(&self, reader: &Reader) -> isize {
        if self.indent == 0 {
            return 0;
        }
        // 子项和父项的标记可能不同，退回上一层的实际缩进。
        let parent = self
            .previous(reader)
            .find(|p| p.indent < self.indent)
            .map_or(0, |p| p.indent);
        parent as isize - self.indent as isize
    }
}

// 同一组列表的子项跟随所选上级等量移动，整个选区只产生一次修改。
fn shift_items<'a>(
    source: &'a str,
    reader: &'a Reader,
    selection: Range<usize>,
    step: impl Fn(&ListLevel<'a>, &Reader) -> isize,
) -> Option<Edit> {
    let low = selection.start.min(selection.end);
    let high = selection.start.max(selection.end);
    let first = source[..low].rfind('\n').map_or(0, |i| i + 1);
    let mut edit = Edit {
        target: first..first,
        text: String::new(),
        selection: selection.clone(),
    };
    let mut start = first;
    let mut group: Option<ListLevel> = None;
    let mut delta = 0;
    for raw in source[first..].split('\n') {
        if start >= high && start != first {
            break;
        }
        let line = Line::new(raw, start, reader);
        start += raw.len() + 1;
        let Some(level) = line.level(source) else {
            group = None;
            continue;
        };
        let marker = line.start + level.quote.len() + level.indent;
        if group
            .as_ref()
            .is_none_or(|root| root.quote != level.quote || root.indent > level.indent)
        {
            delta = step(&level, reader);
            group = Some(level);
        }
        if delta != 0 {
            append_indent(&mut edit, source, &selection, marker, delta);
        }
    }
    (!edit.target.is_empty() || !edit.text.is_empty()).then_some(edit)
}

fn append_indent(
    edit: &mut Edit,
    source: &str,
    selection: &Range<usize>,
    marker: usize,
    delta: isize,
) {
    let at = marker.saturating_add_signed(delta.min(0));
    edit.text.push_str(&source[edit.target.end..at]);
    edit.text
        .extend(std::iter::repeat_n(' ', delta.max(0) as usize));
    edit.target.end = marker;
    // 整行选择包含新增缩进，行内的两个端点保持原方向并跟随文字。
    for (offset, mapped) in [
        (selection.start, &mut edit.selection.start),
        (selection.end, &mut edit.selection.end),
    ] {
        if offset > at || offset == at && offset == selection.start.max(selection.end) {
            *mapped = edit.target.start + edit.text.len() + offset.saturating_sub(marker);
        }
    }
}

impl Editor {
    pub(super) fn structure_key(&mut self, ui: &mut Ui<'_>, source: &str, key: Key) {
        let input = ui.input();
        let Some(reader) = &self.reader else { return };
        let selected = self.selection(ui);
        let caret = selected.end;
        let edit = match key {
            Key::Enter if !input.shift && selected.start == caret => {
                let start = source[..caret].rfind('\n').map_or(0, |p| p + 1);
                let raw = source[start..].split('\n').next().unwrap_or_default();
                Line::new(raw, start, reader).newline(source, reader, caret)
            }
            Key::Tab if input.shift => shift_items(source, reader, selected, ListLevel::outdent),
            Key::Tab => shift_items(source, reader, selected, ListLevel::indent),
            _ => None,
        };
        if let Some(edit) = edit {
            ui.take_key(key);
            self.apply_edit(ui, edit);
            self.activate();
        }
    }
}
