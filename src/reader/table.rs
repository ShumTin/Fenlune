use std::iter::Peekable;
use std::ops::Range;
use std::sync::Arc;

use cpui::{Align, Rect, Response, Ui};
use pulldown_cmark::{Alignment, Event, OffsetIter, Tag, TagEnd};

use super::formula::Expression;
use super::{
    Block, Body, Inline, Run, TextHighlight, Weight, draw_fragments, live_fragments, mixed, prose,
    reading_text, source_lines,
};
use crate::style::text_metrics;

pub(super) fn is_line_break(tag: &str) -> bool {
    ["<br>", "<br/>", "<br />"]
        .iter()
        .any(|value| tag.eq_ignore_ascii_case(value))
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct TableRow {
    pub index: usize,
    pub cells: Vec<Cell>,
    pub columns: Arc<[Alignment]>,
    // 分隔行只属于表头，不占一个可见行。保留每列的原始空白、冒号和短横线。
    pub separator: Vec<Range<usize>>,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Cell {
    pub span: Range<usize>,
    pub content: Range<usize>,
    pub(super) runs: Vec<Run>,
}

impl Block {
    pub(crate) fn table_row(&self) -> Option<&TableRow> {
        match &self.body {
            Body::TableRow(row) => Some(row),
            _ => None,
        }
    }
}

impl Cell {
    pub(crate) fn formulas(&self) -> impl Iterator<Item = (Range<usize>, Expression<'_>)> + '_ {
        self.runs
            .iter()
            .filter_map(|r| Some((r.span.clone(), r.math()?)))
    }

    pub(crate) fn line_breaks(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        self.runs
            .iter()
            .filter(|run| run.text == "\n" && run.span.len() > 1)
            .map(|run| run.span.clone())
    }

    fn parse<'a>(
        source: &str,
        span: Range<usize>,
        events: &mut Peekable<OffsetIter<'a>>,
        inline: &mut Vec<Inline>,
    ) -> Option<Self> {
        let mut raw = span.clone();
        let mut marks = Vec::new();
        let Body::Prose(_, runs) = prose(
            source,
            Event::Start(Tag::TableCell),
            &mut raw,
            events,
            &mut marks,
            &mut Vec::new(),
        )?
        else {
            return None;
        };
        events.next_if(|(event, _)| *event == Event::End(TagEnd::TableCell))?;
        if raw != span {
            return None;
        }
        inline.extend(marks);
        let text = source.get(span.clone())?;
        let trimmed = text.trim_matches([' ', '\t']);
        // 空白格从第一个留白之后输入，与插入表格时的光标一致。
        let start = if trimmed.is_empty() {
            span.start + usize::from(!text.is_empty())
        } else {
            span.end - text.trim_start_matches([' ', '\t']).len()
        };
        Some(Self {
            span,
            content: start..start + trimmed.len(),
            runs,
        })
    }

    pub(crate) fn contains(&self, selection: &Range<usize>) -> bool {
        self.span.start <= selection.start && selection.end <= self.span.end
    }

    // 光标经源码视图进入单元格两端的留白时，保留实际位置。
    pub(crate) fn editing_range(&self, selection: &Range<usize>) -> Range<usize> {
        self.content.start.min(selection.start)..self.content.end.max(selection.end)
    }

    pub(crate) fn preview(
        &self,
        ui: &mut Ui<'_>,
        source: &str,
        align: Align,
        highlights: &[TextHighlight],
    ) -> Option<Rect> {
        let theme = ui.theme();
        let (line, advance) = text_metrics(ui, theme.font_size);
        let parts = live_fragments(ui, None, &self.runs, source, highlights);
        let layout = if parts
            .iter()
            .any(|part| part.code || part.math.is_some() || part.weight == Weight::Overprint)
        {
            mixed::Layout::new(ui, &parts, advance, align)
        } else if parts.iter().any(|part| part.background.is_some()) {
            mixed::Layout::new(ui, &parts, advance, align).with_leading(advance - line)
        } else {
            draw_fragments(ui, &parts)
                .text_align(align)
                .line_height(advance / theme.text_scale);
            return None;
        };
        Some(layout.label(ui))
    }
}

// 竖线的转义和行内语法由全文解析器判断。只在分隔行上按竖线划分列。
pub(super) fn parse(
    source: &str,
    columns: Vec<Alignment>,
    events: &mut Peekable<OffsetIter<'_>>,
) -> Option<Vec<Block>> {
    let columns: Arc<[_]> = columns.into();
    let mut rows = Vec::new();
    while let Some((event, span)) =
        events.next_if(|(e, _)| matches!(e, Event::Start(Tag::TableHead | Tag::TableRow)))
    {
        let index = rows.len();
        let mut range = source_lines(source, span.clone())?;
        let mut cells = Vec::with_capacity(columns.len());
        let mut inline = Vec::new();
        while let Some((_, raw)) =
            events.next_if(|(e, _)| matches!(e, Event::Start(Tag::TableCell)))
        {
            if raw.start < range.start || raw.end > range.end {
                return None;
            }
            let mut cell = Cell::parse(source, raw, events, &mut inline)?;
            if index == 0 {
                for run in &mut cell.runs {
                    run.bold = true;
                }
            }
            cells.push(cell);
        }
        let end = match event {
            Event::Start(Tag::TableHead) => TagEnd::TableHead,
            _ => TagEnd::TableRow,
        };
        events.next_if(|(e, _)| *e == Event::End(end))?;
        if cells.len() != columns.len() || !complete(source, &range, &cells) {
            return None;
        }
        let separator = if index == 0 {
            let line = source_lines(source, span.end..span.end)?;
            let parts = separator_spans(source, line.clone());
            if parts.len() != columns.len() {
                return None;
            }
            range.end = line.end;
            parts
        } else {
            Vec::new()
        };
        rows.push(Block {
            range,
            bullet: None,
            inline,
            pictures: Vec::new(),
            html_align: None,
            body: Body::TableRow(Box::new(TableRow {
                index,
                cells,
                columns: columns.clone(),
                separator,
            })),
            depth: 0,
            marker: None,
            quotes: 0,
        });
    }
    (!rows.is_empty()).then_some(rows)
}

// 解析器会补齐短行、截断长行。结构编辑只接受源码和解析结果一一对应的行。
fn complete(source: &str, line: &Range<usize>, cells: &[Cell]) -> bool {
    let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
        return false;
    };
    let edge = |s: &str| matches!(s.trim_matches([' ', '\t']), "" | "|");
    edge(&source[line.start..first.span.start])
        && !(last.span.is_empty() && last.span.end == line.end)
        && edge(&source[last.span.end..line.end])
        && cells
            .windows(2)
            .all(|pair| source.get(pair[0].span.end..pair[1].span.start) == Some("|"))
}

fn separator_spans(source: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let raw = &source[line.clone()];
    let text = raw.trim_matches([' ', '\t']);
    let mut start =
        line.end - raw.trim_start_matches([' ', '\t']).len() + usize::from(text.starts_with('|'));
    let text = text.strip_prefix('|').unwrap_or(text);
    let text = text.strip_suffix('|').unwrap_or(text);
    text.split('|')
        .map(|part| {
            let range = start..start + part.len();
            start = range.end + 1;
            range
        })
        .collect()
}

impl TableRow {
    pub(crate) fn column_at(&self, selection: &Range<usize>) -> Option<usize> {
        self.cells.iter().position(|cell| cell.contains(selection))
    }

    pub(crate) fn align(&self, column: usize) -> Align {
        match self.columns[column] {
            Alignment::Right => Align::End,
            Alignment::Center => Align::Center,
            _ => Align::Start,
        }
    }

    fn padding(&self, size: f32, width: f32) -> f32 {
        let column = width / self.cells.len() as f32;
        ((column - size * 2. - 2.) / 2.).clamp(1., 9.)
    }

    pub(crate) fn column_at_x(&self, area: Rect, x: f32) -> usize {
        let step = (area.w - 1.).max(1.) / self.cells.len() as f32;
        (((x - area.x - 0.5) / step) as usize).min(self.cells.len() - 1)
    }

    pub(crate) fn text_rect(&self, size: f32, area: Rect, column: usize) -> Rect {
        let pad = self.padding(size, area.w);
        let step = (area.w - 1.) / self.cells.len() as f32;
        let top = if self.index == 0 { 7. } else { 6. };
        Rect::new(
            area.x + 1. + step * column as f32 + pad,
            area.y + top,
            (step - 1. - 2. * pad).max(1.),
            (area.h - top - 7.).max(1.),
        )
    }

    // 每个表格行都是列表中的独立一项。阅读和编辑共用等宽列、折行高度和边框。
    pub(crate) fn grid(
        &self,
        ui: &mut Ui<'_>,
        mut show: impl FnMut(&mut Ui<'_>, usize, &Cell),
    ) -> Response {
        let theme = ui.theme();
        let header = self.index == 0;
        let pad = self.padding(theme.font_size, ui.available_width());
        let (_, advance) = text_metrics(ui, theme.font_size);
        let color = if header {
            theme.muted
        } else {
            theme.background
        };
        let (_, row) = ui
            .row()
            .w_fill()
            .items_stretch()
            .gap(1)
            .px(1)
            .pt(if header { 1 } else { 0 })
            .pb(1)
            .bg(theme.border_strong)
            .children_with_response(|ui| {
                for (column, cell) in self.cells.iter().enumerate() {
                    ui.column()
                        .w_fill()
                        .min_w(0)
                        .min_h(advance + 12.)
                        .bg(color)
                        .px(pad)
                        .py(6)
                        .children(|ui| show(ui, column, cell));
                }
            });
        row
    }

    pub(super) fn reading(&self, ui: &mut Ui<'_>) -> Option<String> {
        let mut clicked = None;
        let theme = ui.theme();
        let (_, advance) = text_metrics(ui, theme.font_size);
        let metrics = (
            theme.font_size / theme.text_scale,
            advance / theme.text_scale,
        );
        self.grid(ui, |ui, column, cell| {
            if let Some(target) = reading_text(ui, None, &cell.runs, metrics, self.align(column)) {
                clicked = Some(target);
            }
        });
        clicked
    }
}
