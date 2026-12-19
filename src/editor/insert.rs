use fenlune_editor::{Edit, last_selected};
use std::ops::Range;

use super::format::code_marker;

#[derive(Clone, Copy)]
pub(crate) enum Insert {
    Table,
    Code,
    Formula,
    Rule,
}

// 表格的第一行是表头，下一行指定列分隔符，最后两行是数据。
const TABLE: &str =
    "|     |     |     |\n| --- | --- | --- |\n|     |     |     |\n|     |     |     |";
const DIVIDER: &str = "---\n\n";

impl Insert {
    pub(super) fn apply(self, source: &str, selection: Range<usize>) -> Edit {
        match self {
            Self::Table => after_line(source, &selection, TABLE, "| ".len()),
            Self::Rule => after_line(source, &selection, DIVIDER, DIVIDER.len()),
            Self::Code => {
                let range = selection.start.min(selection.end)..selection.start.max(selection.end);
                surround(source, selection, &code_marker(&source[range], 3))
            }
            Self::Formula => surround(source, selection, "$$"),
        }
    }
}

fn insertion_point(source: &str, at: usize) -> Range<usize> {
    let start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = source[at..].find('\n').map_or(source.len(), |i| i + at);
    if source[start..end].trim().is_empty() {
        start..end
    } else {
        end..end
    }
}

// 表格和分隔线不覆盖所选文字，空行可直接使用，其余情况另起一段。
fn after_line(source: &str, selection: &Range<usize>, body: &str, offset: usize) -> Edit {
    let target = insertion_point(source, last_selected(source, selection));
    let mut edit = block(source, target, body);
    let at = edit.selection.start + offset;
    edit.selection = at..at;
    edit
}

fn surround(source: &str, selection: Range<usize>, fence: &str) -> Edit {
    let mut range = selection.start.min(selection.end)..selection.start.max(selection.end);
    if range.is_empty() {
        range = insertion_point(source, range.start);
    }
    let inner = &source[range.clone()];
    let sep = if inner.ends_with('\n') { "" } else { "\n" };
    let body = format!("{fence}\n{inner}{sep}{fence}");
    let mut edit = block(source, range, &body);
    let start = edit.selection.start + fence.len() + 1;
    let end = start + inner.len();
    edit.selection = if selection.start > selection.end {
        end..start
    } else {
        start..end
    };
    edit
}

pub(super) fn block(source: &str, target: Range<usize>, body: &str) -> Edit {
    let before = &source[..target.start];
    let after = &source[target.end..];
    let prefix = if before.is_empty() || before.ends_with("\n\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let suffix = if after.is_empty() || after.starts_with("\n\n") || body.ends_with("\n\n") {
        ""
    } else if after.starts_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let at = target.start + prefix.len();
    Edit {
        target,
        text: format!("{prefix}{body}{suffix}"),
        selection: at..at,
    }
}
