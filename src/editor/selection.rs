use std::ops::Range;

use cpui::{Font, FontSystem, Painter, Rect, Response, Sizing, TextDirection, TextSelection, Ui};

use crate::reader::hit;
use crate::style::metrics;

// 拖选越过可见范围时滚动外层视口。到达边界后停止请求新帧。
pub(super) fn scroll_drag(ui: &mut Ui<'_>, view: &Response, beyond: f32) {
    if beyond != 0.
        && let Some(metrics) = ui.scroll_metrics(view)
    {
        let delta = beyond.clamp(-36., 36.);
        let offset = (metrics.offset + delta).clamp(0., metrics.max_offset());
        if offset != metrics.offset {
            ui.set_scroll_offset(view, offset);
            ui.request_repaint();
        }
    }
}

// 各行只延伸到与相邻行之间的中点，第一行之前和最后一行之后的文字不受影响。
fn paint_gaps(p: &mut Painter<'_>, rows: &[Rect]) {
    let color = p.theme().selection;
    for pair in rows.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let half = (b.y - a.bottom()).max(0.) / 2.;
        p.rect(Rect::new(a.x, a.bottom(), a.w, half), color);
        p.rect(Rect::new(b.x, b.y - half, b.w, half), color);
    }
}

pub(super) fn gaps(ui: &mut Ui<'_>, rows: &[Rect]) {
    if rows.len() < 2 {
        return;
    }
    ui.key("selection-leading", |ui| {
        ui.canvas(Sizing::FILL, Sizing::FILL)
            .pointer_events_none()
            .paint(|p| paint_gaps(p, rows));
    });
}

pub(super) struct Preview<'a> {
    pub source: &'a str,
    pub range: Range<usize>,
    pub content: hit::Content<'a>,
    pub bounds: Rect,
    pub spacing: f32,
}

impl Preview<'_> {
    pub fn connect(self, ui: &mut Ui<'_>, selection: &Range<usize>) {
        let bounds = self.bounds;
        if bounds.w <= 0. {
            return;
        }
        let mut rows = hit::selected_rows(
            ui,
            self.source,
            self.range.clone(),
            self.content,
            bounds,
            selection,
        );
        if rows.is_empty() {
            return;
        }
        let color = ui.theme().selection;
        let line = self.content.preview_metrics(ui).0;
        ui.key("selection-preview", |ui| {
            ui.stack().absolute().inset(0).children(|ui| {
                ui.canvas(Sizing::FILL, Sizing::FILL)
                    .pointer_events_none()
                    .paint(|p| {
                        let layer = p.response().rect();
                        for row in &mut rows {
                            row.x += bounds.x - layer.x;
                            row.y += bounds.y - layer.y;
                            if row.h == 0. {
                                row.h = line;
                                p.rect(*row, color);
                            }
                        }
                        paint_gaps(p, &rows);
                        let first = rows[0];
                        if selection.start < self.range.start && first.y > 0. {
                            p.rect(Rect::new(first.x, 0., first.w, first.y), color);
                        }
                        let last = rows[rows.len() - 1];
                        let remaining = layer.h + self.spacing.min(0.) - last.bottom();
                        if selection.end > self.range.end && remaining > 0. {
                            p.rect(Rect::new(last.x, last.bottom(), last.w, remaining), color);
                        }
                    });
            });
        });
    }
}

// 从插入点向两侧找覆盖可见选区的完整自然行，保留折行所需的上下文。
fn paragraphs(
    text: &str,
    cursor: TextSelection,
    caret: usize,
    visible: Range<usize>,
) -> Range<usize> {
    let selection = cursor.range();
    let above = caret.saturating_sub(visible.start) + 1;
    let below = visible.end.saturating_sub(caret) + 1;
    let start = text[..cursor.caret]
        .rmatch_indices('\n')
        .enumerate()
        .find(|(row, (at, _))| *row == above || *at < selection.start)
        .map_or(0, |(_, (at, _))| at + 1);
    let end = text[cursor.caret..]
        .match_indices('\n')
        .enumerate()
        .find(|(row, (at, _))| *row == below || cursor.caret + at >= selection.end)
        .map_or(text.len(), |(_, (at, _))| cursor.caret + at);
    start..end
}

fn input_spans(
    fonts: &FontSystem,
    font: Font,
    width: f32,
    row: &str,
    selected: Range<usize>,
    mut fill: impl FnMut(f32, f32),
) {
    let text = row.strip_suffix('\n').unwrap_or(row);
    let dir = TextDirection::of(text);
    let left = if dir.is_rtl() {
        (width - fonts.measure_line(font, text, dir)).max(0.)
    } else {
        0.
    };
    let bytes = selected.start..selected.end.min(text.len());
    if !bytes.is_empty() {
        fonts.selection_spans(font, text, dir, bytes, |a, b| fill(left + a, b - a));
    }
    // 换行符也有选区宽度，空行靠它与上下行相接。
    if selected.end > row.len() {
        let tail = font.size * 0.3;
        let edge = left + fonts.caret_x(font, text, dir, text.len());
        let x = if dir.is_rtl() {
            (edge - tail).max(0.)
        } else {
            edge
        };
        fill(x, tail);
    }
}

// 原生输入框已画好文字和换行符的选区。只填相邻显示行间的空隙，不覆盖字形和高亮。
pub(super) fn input(ui: &mut Ui<'_>, field: &Response, text: &str, font: Font) {
    if !field.focused() || !ui.input().preedit.is_empty() {
        return;
    }
    let Some(cursor) = ui.text_selection(field) else {
        return;
    };
    let selection = cursor.range();
    let (line, advance) = metrics(ui, font);
    let area = field.rect();
    if selection.is_empty()
        || advance <= line
        || area.w <= 0.
        || text.get(selection.clone()).is_none()
    {
        return;
    }
    let scale = ui.scale_factor() * ui.subtree_scale();
    let scroll = (ui.scroll_offset(field) * scale).round() / scale;
    // 只按输入框自身的视口裁剪。即时段落随外层列表整体滚动，缩放时不能用上一帧的窗口坐标截断它。
    let caret = ((cursor.caret_rect.y - area.y + scroll) / advance).round() as usize;
    let first = (scroll / advance) as usize;
    let last = ((scroll + area.h) / advance).ceil() as usize;
    let window = paragraphs(text, cursor, caret, first..last);
    let base = window.start;
    let starts = hit::input_lines(ui, &text[window.clone()], font, area.w);
    let origin = caret.saturating_sub(starts.partition_point(|&i| base + i <= cursor.caret) - 1);
    let from = first.saturating_sub(origin).max(
        starts
            .partition_point(|&i| base + i <= selection.start)
            .saturating_sub(1),
    );
    let to = last
        .saturating_sub(origin)
        .min(starts.partition_point(|&i| base + i < selection.end));
    if from >= to || starts.len() == 1 {
        return;
    }
    let fonts = ui.font_system().clone();
    let color = ui.theme().selection;
    let half = (advance - line) / 2.;
    ui.key("selection-gaps", |ui| {
        ui.canvas(Sizing::FILL, Sizing::FILL)
            .pointer_events_none()
            .paint(|p| {
                for row in from..to {
                    let start = base + starts[row];
                    let end = base + starts.get(row + 1).copied().unwrap_or(window.len());
                    let selected = selection.start.saturating_sub(start)..selection.end - start;
                    let y = (row + origin) as f32 * advance - scroll;
                    input_spans(&fonts, font, area.w, &text[start..end], selected, |x, w| {
                        if selection.start < start {
                            p.rect(Rect::new(x, y - half, w, half), color);
                        }
                        if selection.end > end {
                            p.rect(Rect::new(x, y + line, w, half), color);
                        }
                    });
                }
            });
    });
}
