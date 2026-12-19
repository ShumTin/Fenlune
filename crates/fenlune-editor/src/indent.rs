use std::ops::Range;

use crate::Edit;

// 正反向选择都不包含恰好停在行首的下一行。
pub fn last_selected(source: &str, range: &Range<usize>) -> usize {
    let end = source.floor_char_boundary(range.start.max(range.end));
    if range.start != range.end && source[..end].ends_with('\n') {
        end - 1
    } else {
        end
    }
}

// 逐行构造一次替换。普通段落和 Markdown 列表共用选区映射，列表的层级判断留给调用方。
pub struct LineEdits<'a> {
    source: &'a str,
    selection: Range<usize>,
    edit: Edit,
}

impl<'a> LineEdits<'a> {
    pub fn new(source: &'a str, selection: &Range<usize>) -> Self {
        let selection =
            source.floor_char_boundary(selection.start)..source.floor_char_boundary(selection.end);
        let low = selection.start.min(selection.end);
        let first = source[..low].rfind('\n').map_or(0, |i| i + 1);
        Self {
            source,
            edit: Edit {
                target: first..first,
                text: String::new(),
                selection: selection.clone(),
            },
            selection,
        }
    }

    pub fn selected(&self) -> impl Iterator<Item = (usize, &'a str)> + use<'a> {
        let first = self.edit.target.start;
        let last = last_selected(self.source, &self.selection);
        self.source[first..]
            .split('\n')
            .scan(first, |start, raw| {
                let at = *start;
                *start += raw.len() + 1;
                Some((at, raw))
            })
            .take_while(move |(start, _)| *start <= last)
    }

    pub fn replace_prefix(&mut self, range: Range<usize>, prefix: &str) {
        let (at, marker) = (range.start, range.end);
        let edit = &mut self.edit;
        edit.text.push_str(&self.source[edit.target.end..at]);
        edit.text.push_str(prefix);
        edit.target.end = marker;
        // 整行选择包含新增缩进，行内的两个端点保持原方向并跟随文字。
        for (offset, mapped) in [
            (self.selection.start, &mut edit.selection.start),
            (self.selection.end, &mut edit.selection.end),
        ] {
            if offset > at || offset == at && offset == self.selection.start.max(self.selection.end)
            {
                *mapped = edit.target.start + edit.text.len() + offset.saturating_sub(marker);
            }
        }
    }

    pub fn finish(self) -> Edit {
        self.edit
    }
}

pub fn indent(source: &str, selection: &Range<usize>) -> Edit {
    let mut lines = LineEdits::new(source, selection);
    for (start, _) in lines.selected() {
        lines.replace_prefix(start..start, "\t");
    }
    lines.finish()
}

pub fn outdent(source: &str, selection: &Range<usize>) -> Edit {
    let mut lines = LineEdits::new(source, selection);
    for (start, raw) in lines.selected() {
        // 兼容已有文稿的空格缩进，一次至多退四列，不改变其他空白。
        let count = if raw.starts_with('\t') {
            1
        } else {
            raw.bytes().take(4).take_while(|&b| b == b' ').count()
        };
        if count > 0 {
            lines.replace_prefix(start..start + count, "");
        }
    }
    lines.finish()
}
