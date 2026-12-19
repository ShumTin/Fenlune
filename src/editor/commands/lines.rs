use std::ops::Range;

use cpui::Ui;
use fenlune_editor::{Edit, LineEdits, last_selected};

use crate::app::shortcuts::Binding;
use crate::reader::Reader;

use super::Line;

#[derive(Clone, Copy)]
pub(crate) enum LineAction {
    Up,
    Down,
    Duplicate,
    ToggleTask,
}

pub(crate) fn selected_lines(source: &str, selection: &Range<usize>) -> Range<usize> {
    let low = selection.start.min(selection.end);
    let start = source[..low].rfind('\n').map_or(0, |i| i + 1);
    let last = last_selected(source, selection);
    let end = source[last..].find('\n').map_or(source.len(), |n| n + last);
    start..end
}

impl LineAction {
    pub(crate) fn shortcut(ui: &Ui<'_>) -> Option<Self> {
        [
            (Binding::MoveUp, Self::Up),
            (Binding::MoveDown, Self::Down),
            (Binding::DuplicateLine, Self::Duplicate),
            (Binding::ToggleTask, Self::ToggleTask),
        ]
        .into_iter()
        .find(|(binding, _)| binding.pressed(ui))
        .map(|(_, action)| action)
    }

    pub(crate) fn apply(
        self,
        source: &str,
        selection: Range<usize>,
        reader: &Reader,
    ) -> Option<Edit> {
        let lines = selected_lines(source, &selection);
        let start = lines.start;
        let end = lines.end;
        let (target, text, new_start) = match self {
            Self::ToggleTask => return toggle_tasks(source, &selection, reader),
            Self::Up => {
                let above = start.checked_sub(1)?;
                let previous = source[..above].rfind('\n').map_or(0, |i| i + 1);
                (
                    previous..end,
                    format!("{}\n{}", &source[lines], &source[previous..above]),
                    previous,
                )
            }
            Self::Down => {
                let next = source.get(end + 1..)?.split('\n').next()?;
                (
                    start..end + 1 + next.len(),
                    format!("{next}\n{}", &source[lines]),
                    start + next.len() + 1,
                )
            }
            Self::Duplicate => (end..end, format!("\n{}", &source[lines]), end + 1),
        };
        // 表格行与分隔线必须保持成组，单元格内只使用专用行列命令。
        if reader.blocks[reader.block_at(start.min(target.start))..=reader.block_at(target.end)]
            .iter()
            .any(|block| block.table_row().is_some())
        {
            return None;
        }
        // 整行选区可能包含末尾换行，移到文末时将该端点限制在正文内。
        let length = source.len() - target.len() + text.len();
        let shift = |offset: usize| (new_start + (offset - start)).min(length);
        Some(Edit {
            target,
            text,
            selection: shift(selection.start)..shift(selection.end),
        })
    }
}

fn toggle_tasks(source: &str, selection: &Range<usize>, reader: &Reader) -> Option<Edit> {
    let mut edits = LineEdits::new(source, selection);
    for (start, raw) in edits.selected() {
        let line = Line::new(raw, start, reader);
        if let Some(item) = line.item()
            && let Some(task) = line.task(&item)
        {
            let at = start + task.start + 1;
            let next = if source.as_bytes()[at] == b' ' {
                "x"
            } else {
                " "
            };
            edits.replace_prefix(at..at + 1, next);
        }
    }
    let edit = edits.finish();
    (!edit.target.is_empty()).then_some(edit)
}
