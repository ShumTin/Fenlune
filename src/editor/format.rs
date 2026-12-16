use std::ops::Range;

use crate::reader::{InlineStyle, Reader};

use super::commands::Line;

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Inline(&'static str),
    Quote,
    Bullet,
    Heading(&'static str),
}

pub(super) struct Edit {
    pub target: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

impl Mark {
    pub fn apply(self, source: &str, range: Range<usize>, reader: &Reader) -> Option<Edit> {
        match self {
            Self::Inline(marker) => inline(source, range, marker, reader),
            Self::Bullet => lines(source, range, reader, "- ", Line::item),
            Self::Quote => lines(source, range, reader, "> ", |line| {
                line.text.starts_with("> ").then_some(0..2)
            }),
            Self::Heading(marker) => lines(source, range, reader, marker, heading),
        }
    }
}

fn inline(source: &str, range: Range<usize>, marker: &str, reader: &Reader) -> Option<Edit> {
    let blocks = &reader.blocks[reader.block_at(range.start)..=reader.block_at(range.end)];
    if blocks
        .iter()
        .any(|b| b.is_code() && range.start <= b.range.end)
    {
        return None;
    }
    if let Some(code) = blocks.iter().flat_map(|b| &b.inline).find(|part| {
        part.style == InlineStyle::Code
            && part.inner.start <= range.start
            && range.end <= part.inner.end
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
    // 首尾反引号须与定界符分隔，避免合并成更长的标记。
    let ticks = marker == "`";
    let pad = if ticks && (text.starts_with('`') || text.ends_with('`')) {
        " "
    } else {
        ""
    };
    let longest = if ticks {
        text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
    } else {
        0
    };
    let marker = marker.repeat(longest + 1);
    let size = marker.len() + pad.len();
    Some(Edit {
        text: format!("{marker}{pad}{text}{pad}{marker}"),
        selection: range.start + size..range.end + size,
        target: range,
    })
}

fn heading(line: &Line<'_>) -> Option<Range<usize>> {
    let n = line.text.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&n) && line.text[n..].starts_with(' ')).then_some(0..n + 1)
}

// 只处理与选区相交的行，选至下一行行首时不改变下一行。
fn lines<'a>(
    source: &'a str,
    range: Range<usize>,
    reader: &'a Reader,
    marker: &str,
    prefix: impl Fn(&Line<'a>) -> Option<Range<usize>>,
) -> Option<Edit> {
    let start = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = if !range.is_empty() && source[..range.end].ends_with('\n') {
        range.end - 1
    } else {
        source[range.end..]
            .find('\n')
            .map_or(source.len(), |n| n + range.end)
    };
    let mut pos = start;
    let mut targets = Vec::new();
    for raw in source[start..end].split('\n') {
        let line = Line::new(raw, pos, reader);
        if !line.is_code() && (range.is_empty() || !raw.trim().is_empty()) {
            let span = prefix(&line).unwrap_or_else(|| {
                let at = if marker == "- " { line.margin() } else { 0 };
                at..at
            });
            targets.push(pos + span.start..pos + span.end);
        }
        pos += raw.len() + 1;
    }
    if targets.is_empty() {
        return None;
    }
    // 混选时只补缺失的前缀，保留原有项目符号和分隔空白。
    let matches = |span: &Range<usize>| match marker {
        "- " => source[span.clone()].starts_with(['+', '-', '*']),
        _ => &source[span.clone()] == marker,
    };
    let remove = targets.iter().all(matches);
    let add = if remove { "" } else { marker };
    let mut text = String::new();
    let mut pos = start;
    let mut selection = range.clone();
    for span in targets {
        if !remove && matches(&span) {
            continue;
        }
        text.push_str(&source[pos..span.start]);
        text.push_str(add);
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
    Some(Edit {
        target: start..end,
        text,
        selection,
    })
}
