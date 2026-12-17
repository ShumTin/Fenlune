use std::ops::Range;

use cpui::{Key, Shortcut, Ui};
use unicode_segmentation::UnicodeSegmentation;

use crate::reader::{Block, Inline, InlineStyle, Reader};

use super::format::{Edit, wrap};
use super::menu::{Request, splice};
use super::{Editor, View};

impl Editor {
    pub(super) fn pair_input(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let key = match (input.text.as_str(), input.keys.as_slice()) {
            ("", &[key @ (Key::Backspace | Key::Delete)]) => Some(key),
            ("*" | "**" | "_" | "__" | "`" | "~" | "~~" | "=" | "==" | " ", _) => None,
            _ => return,
        };
        if input.command
            || !input.preedit.is_empty()
            || self.history.composing()
            || !self.editing_field().is_some_and(|field| field.focused())
            || input.shortcuts.iter().any(|key| {
                [
                    Shortcut::command('v'),
                    Shortcut::command('v').shift(),
                    Shortcut::new(Key::Insert).shift(),
                ]
                .contains(key)
            })
        {
            return;
        }
        let selection = self.selection(ui);
        let start = selection.start.min(selection.end);
        let end = selection.start.max(selection.end);
        if self.view == View::Live
            && start == end
            && let Some(key) = key
            && let Some(reader) = &self.reader
            && let Some(picture) =
                reader.blocks[reader.block_at(start)]
                    .pictures
                    .iter()
                    .find(|picture| {
                        key == Key::Backspace && picture.span.end == start
                            || key == Key::Delete && picture.span.start == start
                    })
        {
            let edit = splice(picture.span.clone(), "");
            ui.take_key(key);
            ui.clear_focus();
            self.perform(ui, source, Request::Replace(edit));
            return;
        }
        if input.text == " " && !source[..start].ends_with('*')
            || key.is_some() && !near_marker(source, start) && !near_marker(source, end)
            || source[start..end].contains('\n')
        {
            return;
        }
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let block = &reader.blocks[reader.block_at(start)];
        if end > block.range.end && start < block.range.end {
            return;
        }
        let request = if let Some(key) = key {
            erase(source, block, start..end, key, self.view).map(Request::Replace)
        } else {
            typed(source, block, selection, &input.text)
        };
        if let Some(request) = request {
            if let Some(key) = key {
                ui.take_key(key);
            }
            // 同一帧的原始字符不再交给输入框，否则定界符会多写一次。
            ui.clear_focus();
            self.perform(ui, source, request);
        }
    }
}

// 源码视图没有常驻的语法树，普通删除不需要重新解析文稿。
fn near_marker(source: &str, at: usize) -> bool {
    source[..at].ends_with(['*', '_', '`', '~', '='])
        || source[at..].starts_with(['*', '_', '`', '~', '='])
}

pub(super) fn escaped(left: &str) -> bool {
    left.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
}

fn literal(block: &Block, at: usize) -> bool {
    (block.range.start..=block.range.end).contains(&at) && !block.editable()
        || block.inline.iter().any(|part| match part.style {
            InlineStyle::Code => (part.inner.start..=part.inner.end).contains(&at),
            InlineStyle::Link => part.inner.end < at && at < part.outer.end,
            _ => false,
        })
}

// 空标记还没有可供解析的正文。只认光标两边长度完全相同的标记，避开代码围栏。
fn empty_pair(source: &str, at: usize, block: &Block) -> Option<&'static str> {
    let (left, right) = source.split_at(at);
    let marker = ["**", "__", "~~", "==", "*", "_", "`"]
        .into_iter()
        .find(|m| left.ends_with(m) && right.starts_with(m))?;
    let before = &left[..left.len() - marker.len()];
    let after = &right[marker.len()..];
    let first = &marker[..1];
    if before.ends_with(first) || after.starts_with(first) || escaped(before) {
        return None;
    }
    // 整行的 **** 和 ____ 暂时会被解析为分隔线，~~~~ 会被解析为围栏。
    let standalone =
        block.range.start == before.len() && (after.is_empty() || after.starts_with('\n'));
    (!literal(block, at) || standalone && matches!(marker, "**" | "__" | "~~")).then_some(marker)
}

fn typed(source: &str, block: &Block, selection: Range<usize>, text: &str) -> Option<Request> {
    let at = selection.end;
    let (left, right) = source.split_at(at);
    if selection.start != at {
        if text == " " || literal(block, at) || literal(block, selection.start) {
            return None;
        }
        return Some(Request::Replace(wrap(source, selection, text)));
    }
    if let Some(marker) = empty_pair(source, at, block) {
        match (marker, text) {
            ("*", " ") => return Some(Request::Replace(splice(at..at + 1, " "))),
            ("`", "`") => return Some(Request::Select(at + 1..at + 1)),
            ("**", "*") | ("__", "_") | ("~~", "~") | ("==", "=") => {
                return Some(Request::Replace(splice(at..at + 2, text)));
            }
            _ => {}
        }
    }
    if right.starts_with(text)
        && block.inline.iter().any(|part| {
            part.style != InlineStyle::Link
                && part.inner.end <= at
                && at + text.len() <= part.outer.end
        })
    {
        let end = at + text.len();
        return Some(Request::Select(end..end));
    }
    if literal(block, at) || escaped(left) || right.starts_with(char::is_alphanumeric) {
        return None;
    }
    // 缩进代码行在第一个字符写入前还没有对应的代码块。
    let line = left.rsplit('\n').next()?;
    if line.trim().is_empty() && (line.len() >= 4 || line.contains('\t')) {
        return None;
    }
    match text {
        " " => None,
        "`" if left.ends_with('`') => None,
        "_" | "__" if left.ends_with(char::is_alphanumeric) => None,
        "~" | "=" => {
            let prefix = left.strip_suffix(text)?;
            if prefix.ends_with(text) || escaped(prefix) {
                return None;
            }
            Some(Request::Replace(Edit {
                target: selection,
                text: text.repeat(3),
                selection: at + 1..at + 1,
            }))
        }
        _ => Some(Request::Replace(wrap(source, selection, text))),
    }
}

fn erase(source: &str, block: &Block, range: Range<usize>, key: Key, view: View) -> Option<Edit> {
    if key == Key::Backspace && range == (0..0) {
        return None;
    }
    if range.is_empty()
        && let Some(marker) = empty_pair(source, range.start, block)
    {
        return Some(splice(
            range.start - marker.len()..range.start + marker.len(),
            "",
        ));
    }
    for part in &block.inline {
        if part.style == InlineStyle::Link {
            continue;
        }
        if view.shows_source() && deletes_content(source, part, &range, key) {
            return Some(splice(part.outer.clone(), ""));
        }
        // 即时视图在格式外隐藏两端标记，此时退格和删除操作的是相邻的可见文字。
        if view == View::Live && (range.end <= part.outer.start || part.outer.end <= range.start) {
            continue;
        }
        let on_marker = |span: Range<usize>| {
            if range.is_empty() {
                let pos = if key == Key::Delete {
                    range.start
                } else {
                    range.start.saturating_sub(1)
                };
                span.contains(&pos)
            } else {
                span.start <= range.start && range.end <= span.end
            }
        };
        let caret = if on_marker(part.outer.start..part.inner.start) {
            part.outer.start
        } else if on_marker(part.inner.end..part.outer.end) {
            part.outer.start + part.inner.len()
        } else {
            continue;
        };
        return Some(Edit {
            target: part.outer.clone(),
            text: source[part.inner.clone()].to_owned(),
            selection: caret..caret,
        });
    }
    None
}

fn deletes_content(source: &str, part: &Inline, range: &Range<usize>, key: Key) -> bool {
    if !range.is_empty() {
        return *range == part.inner;
    }
    let edge = if key == Key::Delete {
        part.inner.start
    } else {
        part.inner.end
    };
    range.start == edge && source[part.inner.clone()].graphemes(true).nth(1).is_none()
}
