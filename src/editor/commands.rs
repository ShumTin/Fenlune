use std::ops::Range;

use cpui::{Key, Ui};

use crate::reader::{Block, Reader};

use super::format::Edit;
use super::{Editor, View};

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

    fn newline(&self, caret: usize) -> Option<Edit> {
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
                return Some(self.outdent(caret).unwrap_or_else(|| self.exit(item.start)));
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

    fn indent(&self, caret: usize) -> Option<Edit> {
        let item = self.item()?;
        let marker = self.start + item.start;
        let width = item.len().max(2);
        Some(Edit {
            target: marker..marker,
            text: " ".repeat(width),
            selection: caret + width..caret + width,
        })
    }

    fn outdent(&self, caret: usize) -> Option<Edit> {
        let item = self.item()?;
        let prefix = &self.text[..item.start];
        // 引用符后的首个空格属于引用，不计入列表缩进。
        let indent = prefix
            .rsplit_once('>')
            .map_or(prefix, |(_, s)| s.strip_prefix(' ').unwrap_or(s));
        let width = indent.len().min(item.len().max(2));
        if width == 0 || !indent.trim_matches([' ', '\t']).is_empty() {
            return None;
        }
        let marker = self.start + item.start;
        let after = caret.saturating_sub(width).max(marker - width);
        Some(Edit {
            target: marker - width..marker,
            text: String::new(),
            selection: after..after,
        })
    }
}

impl Editor {
    pub(super) fn structure_key(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let &[key @ (Key::Enter | Key::Tab)] = input.keys.as_slice() else {
            return;
        };
        if self.view != View::Live
            || self.search.focused
            || input.command
            || !input.text.is_empty()
            || !input.preedit.is_empty()
            || !self
                .editing_field()
                .is_some_and(|r| ui.key_pressed_on(&r, key))
        {
            return;
        }
        let Some(reader) = &self.reader else { return };
        let selected = self.selection(ui);
        let caret = selected.end;
        if selected.start != caret {
            return;
        }
        let start = source[..caret].rfind('\n').map_or(0, |p| p + 1);
        let raw = source[start..].split('\n').next().unwrap_or_default();
        let line = Line::new(raw, start, reader);
        let edit = match key {
            Key::Enter if !input.shift => line.newline(caret),
            Key::Tab if input.shift => line.outdent(caret),
            Key::Tab => line.indent(caret),
            _ => None,
        };
        if let Some(edit) = edit {
            ui.take_key(key);
            self.apply_edit(ui, edit);
            self.activate();
        }
    }
}
