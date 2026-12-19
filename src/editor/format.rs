use std::ops::Range;

use crate::reader::formula::Mode;
use crate::reader::{Inline, InlineStyle, Reader};

use super::commands::Line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Inline(&'static str),
    Quote,
    Bullet,
    Ordered,
    Task,
    Text,
    Heading(&'static str),
}

pub(super) const HEADINGS: [&str; 6] = ["# ", "## ", "### ", "#### ", "##### ", "###### "];

pub(super) struct Edit {
    pub target: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

// 正反向选择都不包含恰好停在行首的下一行。
pub(super) fn last_selected(source: &str, range: &Range<usize>) -> usize {
    let end = range.start.max(range.end);
    if range.start != range.end && source[..end].ends_with('\n') {
        end - 1
    } else {
        end
    }
}

impl Mark {
    pub fn at(source: &str, range: &Range<usize>, reader: &Reader) -> Option<Self> {
        let caret = range.end.min(last_selected(source, range));
        let start = source[..caret].rfind('\n').map_or(0, |i| i + 1);
        let text = source[start..].split('\n').next()?;
        let line = Line::new(text, start, reader);
        line.supports_paragraph().then(|| paragraph(&line).0)
    }

    pub(super) fn apply(self, source: &str, range: Range<usize>, reader: &Reader) -> Option<Edit> {
        let ordered = range.start.min(range.end)..range.start.max(range.end);
        let mut edit = match self {
            Self::Inline(marker) => inline(source, ordered, marker, reader),
            _ => lines(source, ordered, reader, self),
        }?;
        if range.start > range.end {
            std::mem::swap(&mut edit.selection.start, &mut edit.selection.end);
        }
        Some(edit)
    }
}

fn inline(source: &str, range: Range<usize>, marker: &str, reader: &Reader) -> Option<Edit> {
    let blocks = &reader.blocks[reader.block_at(range.start)..=reader.block_at(range.end)];
    if blocks.iter().any(|b| {
        range.start <= b.range.end
            && (b.is_code()
                || b.table_row()
                    .is_some_and(|row| row.column_at(&range).is_none()))
    }) {
        return None;
    }
    let parts = || blocks.iter().flat_map(|b| &b.inline);
    if let Some(code) = parts().find(|part| {
        part.style == InlineStyle::Code
            && (part.inner.start <= range.start && range.end <= part.inner.end
                || marker == "`" && range == part.outer)
    }) {
        let raw = &source[code.inner.clone()];
        let text = raw
            .strip_prefix(' ')
            .and_then(|s| s.strip_suffix(' '))
            .filter(|s| s.starts_with('`') || s.ends_with('`'))
            .unwrap_or(raw);
        let width = (code.outer.len() - text.len()) / 2;
        let offset = |index: usize| {
            index
                .saturating_sub(width)
                .clamp(code.outer.start, code.outer.start + text.len())
        };
        return (marker == "`").then(|| Edit {
            target: code.outer.clone(),
            text: text.into(),
            selection: offset(range.start)..offset(range.end),
        });
    }
    if marker == "$" {
        if let Some((span, expression)) = blocks
            .iter()
            .flat_map(|b| b.formulas())
            .find(|(s, _)| s.start < range.end && range.start < s.end)
        {
            if expression.mode != Mode::Inline || range.start < span.start || range.end > span.end {
                return None;
            }
            let inner = span.start + 1..span.end - 1;
            let pos = |at: usize| at.clamp(inner.start, inner.end) - 1;
            return Some(Edit {
                target: span,
                text: source[inner.clone()].to_owned(),
                selection: pos(range.start)..pos(range.end),
            });
        }
        if source[range.clone()].contains('\n') {
            return None;
        }
    }
    if let Some(part) = parts().find(|part| toggles(part, marker, &range)) {
        let inset = part.inner.start - part.outer.start;
        let offset = |at: usize| at.clamp(part.inner.start, part.inner.end) - inset;
        return Some(Edit {
            target: part.outer.clone(),
            text: source[part.inner.clone()].to_owned(),
            selection: offset(range.start)..offset(range.end),
        });
    }
    let text = &source[range.clone()];
    let left = &source[..range.start];
    let right = &source[range.end..];
    let size = marker.len();
    let wrapped = left.ends_with(marker) && right.starts_with(marker);
    let bold =
        marker == "*" && left.ends_with("**") && right.starts_with("**") && !left.ends_with("***");
    if wrapped && !bold {
        return Some(Edit {
            target: range.start - size..range.end + size,
            text: text.into(),
            selection: range.start - size..range.end - size,
        });
    }
    Some(wrap(source, range, marker))
}

pub(super) fn wrap(source: &str, selection: Range<usize>, marker: &str) -> Edit {
    let target = selection.start.min(selection.end)..selection.start.max(selection.end);
    let text = &source[target.clone()];
    let (text, size) = if marker == "`" {
        inline_code(text)
    } else {
        (format!("{marker}{text}{marker}"), marker.len())
    };
    Edit {
        text,
        selection: selection.start + size..selection.end + size,
        target,
    }
}

pub(super) fn code_marker(text: &str, minimum: usize) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat(minimum.max(longest + 1))
}

pub(super) fn inline_code(text: &str) -> (String, usize) {
    // 首尾反引号须与定界符分隔，避免合并成更长的标记。
    let marker = code_marker(text, 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    (
        format!("{marker}{pad}{text}{pad}{marker}"),
        marker.len() + pad.len(),
    )
}

fn toggles(part: &Inline, marker: &str, range: &Range<usize>) -> bool {
    let same = matches!(
        (part.style, marker),
        (InlineStyle::Bold, "**")
            | (InlineStyle::Italic, "*")
            | (InlineStyle::Strike, "~~")
            | (InlineStyle::Highlight, "==")
    );
    same && (part.outer == *range
        || part.inner == *range
        || range.is_empty() && (part.inner.start..=part.inner.end).contains(&range.start))
}

fn paragraph(line: &Line<'_>) -> (Mark, Range<usize>) {
    if let Some(item) = line.item() {
        if let Some(task) = line.task(&item) {
            return (Mark::Task, item.start..task.end);
        }
        let mark = if line.text.as_bytes()[item.start].is_ascii_digit() {
            Mark::Ordered
        } else {
            Mark::Bullet
        };
        return (mark, item);
    }
    let start = line.margin();
    let text = &line.text[start..];
    let hashes = text.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) {
        let tail = &text[hashes..];
        if tail.is_empty() || tail.starts_with([' ', '\t']) {
            let end = line.text.len() - tail.trim_start_matches([' ', '\t']).len();
            return (Mark::Heading(HEADINGS[hashes - 1]), start..end);
        }
    }
    if let Some(quote) = line.text[..start].find('>') {
        let end = quote + 1;
        let space = usize::from(line.text[end..].starts_with([' ', '\t']));
        return (Mark::Quote, quote..end + space);
    }
    (Mark::Text, start..start)
}

// 只处理与选区相交的行，选至下一行行首时不改变下一行。
fn lines(source: &str, range: Range<usize>, reader: &Reader, mark: Mark) -> Option<Edit> {
    let start = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let last = last_selected(source, &range);
    let end = source[last..].find('\n').map_or(source.len(), |n| n + last);
    let mut pos = start;
    let mut targets = Vec::new();
    let mut next = 1;
    for raw in source[start..end].split('\n') {
        let line = Line::new(raw, pos, reader);
        if !line.supports_paragraph() || !range.is_empty() && raw.trim().is_empty() {
            next = 1;
        } else {
            let (old, span) = paragraph(&line);
            if old == Mark::Ordered {
                next = raw[span.clone()].split(['.', ')']).next()?.parse().ok()?;
            }
            targets.push((old, pos + span.start..pos + span.end, next));
            next += 1;
        }
        pos += raw.len() + 1;
    }
    // 同类段落再次点击取消格式。混选时保留已有的符号、分隔空白和完成状态。
    let remove = targets.iter().all(|(old, _, _)| *old == mark);
    let mut text = String::new();
    let mut pos = start;
    let mut selection = range.clone();
    for (old, span, number) in targets {
        if !remove && old == mark {
            continue;
        }
        text.push_str(&source[pos..span.start]);
        if !remove {
            match mark {
                Mark::Text => {}
                Mark::Bullet => text.push_str("- "),
                Mark::Ordered => text.push_str(&format!("{number}. ")),
                Mark::Task => text.push_str("- [ ] "),
                Mark::Quote => text.push_str("> "),
                Mark::Heading(marker) => text.push_str(marker),
                Mark::Inline(_) => unreachable!(),
            }
        }
        let adjust = |index: usize| start + text.len() + index.saturating_sub(span.end);
        if span.start <= range.start {
            selection.start = adjust(range.start);
        }
        if span.start <= range.end {
            selection.end = adjust(range.end);
        }
        pos = span.end;
    }
    text.push_str(&source[pos..end]);
    (text != source[start..end]).then_some(Edit {
        target: start..end,
        text,
        selection,
    })
}
