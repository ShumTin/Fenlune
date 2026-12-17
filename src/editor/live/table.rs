use std::ops::Range;

use cpui::{Font, Rect, Response, Ui};

use crate::reader::table::TableRow;
use crate::reader::{LinkTarget, TextHighlight, hit};
use crate::style::Palette;

use super::{Field, Paragraph, Projection, RowLayout, line_metrics};

impl Paragraph<'_> {
    pub(super) fn table_row(
        &self,
        ui: &mut Ui<'_>,
        grid: &TableRow,
        highlight: Option<&Range<usize>>,
        editing: Option<usize>,
        input: impl Fn(&mut Ui<'_>) -> Field,
    ) -> (Option<Field>, Option<Response>) {
        let mut field = None;
        let colors = Palette::get(ui);
        let bounds = grid.grid(ui, |ui, i, cell| {
            if editing == Some(i) {
                ui.column().absolute().inset(-1).border(1.5, colors.muted);
                field = Some(ui.key(("cell", i), |ui| ui.stack().w_fill().children(&input)));
                return;
            }
            let hits = match highlight {
                Some(range) => {
                    let color = ui.theme().selection;
                    if cell.content.is_empty()
                        && range.start <= cell.content.start
                        && range.end > cell.content.end
                    {
                        ui.column().absolute().inset(0).bg(color);
                    }
                    vec![TextHighlight {
                        range: range.clone(),
                        color,
                    }]
                }
                None => self.search.highlights(cell.span.clone(), colors).collect(),
            };
            ui.stack().w_fill().children(|ui| {
                cell.preview(ui, self.source, grid.align(i), &hits);
            });
        });
        (field, Some(bounds))
    }
}

impl<'a> RowLayout<'a> {
    pub(super) fn cell_offset(
        &self,
        ui: &Ui<'_>,
        source: &str,
        table: &TableRow,
        grid: Rect,
        point: (f32, f32),
        projection: &Projection<'_>,
    ) -> usize {
        let i = table.column_at_x(grid, point.0);
        let cell = &table.cells[i];
        let bounds = table.text_rect(self.style.font_size, grid, i);
        if let Some(field) = self
            .field
            .filter(|r| r.rect().x >= bounds.x - 1. && r.rect().x < bounds.right())
        {
            return projection.offset_at(ui, field.rect(), point, line_metrics(ui).1);
        }
        hit::offset_at(
            ui,
            source,
            cell.content.clone(),
            hit::Content::Cell(cell, table.align(i)),
            bounds,
            point,
            line_metrics(ui).1,
        )
    }

    pub(super) fn cell_link(
        &self,
        ui: &Ui<'_>,
        source: &str,
        table: &TableRow,
        grid: Rect,
        point: (f32, f32),
        projection: &Projection<'_>,
    ) -> Option<(LinkTarget<'a>, Rect)> {
        let i = table.column_at_x(grid, point.0);
        let cell = &table.cells[i];
        let bounds = table.text_rect(self.style.font_size, grid, i);
        let advance = line_metrics(ui).1;
        let block = self.preview?;
        if let Some(field) = self.field.filter(|r| r.rect().contains(point.0, point.1)) {
            let hit = hit::character_at(
                ui,
                &projection.text,
                0..projection.text.len(),
                hit::Content::Raw(Font::ui(self.style.font_size)),
                field.rect(),
                point,
                advance,
            )?;
            let start = projection.text_edge(0);
            let link = block.link_at(start + hit.offset)?;
            return Some((link, hit.link_anchor(link.start.saturating_sub(start))));
        }
        let hit = hit::character_at(
            ui,
            source,
            cell.content.clone(),
            hit::Content::Cell(cell, table.align(i)),
            bounds,
            point,
            advance,
        )?;
        let link = block.link_at(hit.offset)?;
        Some((link, hit.link_anchor(link.start)))
    }
}

// 表格外沿的光标跟随可见边缘，宽表横向滚动时也能定位输入法候选窗。
pub(super) fn edge_caret(ui: &mut Ui<'_>, range: &Range<usize>, at: usize) -> Option<Rect> {
    let line = line_metrics(ui).0;
    let color = ui.theme().accent;
    let composing = !ui.input().preedit.is_empty();
    let caret = if at == range.start {
        ui.column().absolute().left(-3.).top(6.)
    } else if at == range.end {
        ui.column().absolute().right(-3.).bottom(6.)
    } else {
        return None;
    };
    let caret = if composing { caret } else { caret.bg(color) };
    let (_, mark) = caret.size(1.5, line).children_with_response(|_| {});
    (mark.rect().w > 0.).then(|| mark.rect())
}

pub(super) fn caret(ui: &Ui<'_>, source: &str, table: &TableRow, grid: Rect, start: usize) -> Rect {
    let i = table
        .cells
        .partition_point(|cell| cell.span.end < start)
        .min(table.cells.len() - 1);
    let cell = &table.cells[i];
    hit::caret_at(
        ui,
        source,
        cell.content.clone(),
        hit::Content::Cell(cell, table.align(i)),
        table.text_rect(ui.theme().font_size, grid, i),
        start,
        line_metrics(ui).1,
    )
}
