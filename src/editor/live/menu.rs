use cpui::{Id, Key, Response, Ui};
use fenlune_editor::splice;

use crate::editor::menu::{Context, Request};
use crate::editor::table::cell_edit;

use super::{Paragraph, Projection};

// 即时视图需要先将当前段、预览行和页边空白的右击位置映射到全文。
pub(super) struct EditMenu {
    open: Option<(Id, usize)>,
    target: Option<Response>,
}

impl EditMenu {
    pub fn load(ui: &mut Ui<'_>) -> Self {
        Self {
            open: ui.local("edit-menu", || None),
            target: None,
        }
    }

    pub fn track(&mut self, area: Response, hit: impl FnOnce() -> Option<usize>) {
        // 列表也会接到子控件的右击，优先使用最内层的命中结果。
        if area.secondary_clicked() && !self.target.is_some_and(|r| r.secondary_clicked()) {
            self.open = hit().map(|pos| (area.id(), pos));
        }
        if self.open.is_some_and(|(id, _)| id == area.id()) {
            self.target = Some(area);
        }
    }

    pub fn show(
        self,
        ui: &mut Ui<'_>,
        page: &Paragraph<'_>,
        projection: &Projection<'_>,
    ) -> Option<Request> {
        let (_, at) = self.open?;
        let original = page.selection.anchor..page.selection.caret;
        let range = page.selection.range();
        let selection = if (range.start..=range.end).contains(&at) {
            original.clone()
        } else {
            at..at
        };
        let context = Context {
            source: page.source,
            reader: page.reader,
            selection,
            // 跨格选区仍可复制，行列操作只作用于右击的单元格。
            at,
        };
        let row = &page.rows[page.index].range;
        let choice = self.target.and_then(|target| {
            context.show(ui, &target, |range, text| {
                let edit = if range.start >= row.start && range.end <= row.end {
                    projection.splice(range, text)
                } else {
                    splice(range, text)
                };
                cell_edit(page.source, page.reader, edit)
            })
        });
        let pending = if matches!(choice, Some(None)) {
            self.open
        } else {
            None
        };
        ui.local_mut("edit-menu", || None, |slot| *slot = pending);
        if choice.is_none() && ui.input().keys.contains(&Key::Escape) {
            return Some(Request::Select(original));
        }
        choice.flatten()
    }
}
