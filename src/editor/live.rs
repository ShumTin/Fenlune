use std::ops::Range;

use cpui::{Font, Key, Response, TextSelection, Ui};

use crate::reader::{Block, Reader, hit};

use super::history::replacement;
use super::{MAX_TEXT_WIDTH, PAGE_PADDING_X};

#[derive(Clone, Copy)]
pub(super) struct ActiveParagraph {
    pub start: usize,
    pub input: Response,
    pub positioning: bool,
    row_top: f32,
    len: usize,
}

impl ActiveParagraph {
    // 段内按可见输入框的字号和折行移动，只有跨越边界时才把按键交给全文。
    pub fn uses_document_keys(&self, ui: &Ui<'_>) -> bool {
        let input = ui.input();
        if !self.input.focused() || !input.preedit.is_empty() || input.keys.is_empty() {
            return false;
        }
        // 连发按键共享同一个初始选区。交给全文按顺序处理，防止越过段界后漏掉按键。
        let batch = input.keys.len() > 1;
        let Some(selection) = ui.text_selection(&self.input) else {
            return false;
        };
        let area = self.input.rect();
        let caret = selection.caret_rect;
        let collapsed = selection.anchor == selection.caret;
        input.keys.iter().any(|key| match key {
            Key::SelectAll
            | Key::Enter
            | Key::PageUp
            | Key::PageDown
            | Key::WordLeft
            | Key::WordRight => true,
            Key::Up => batch || caret.y <= area.y + 1.,
            // 光标只占字高，输入框还包括最后一行的行距。
            Key::Down => batch || caret.bottom() + caret.h / 2. >= area.bottom(),
            Key::Left => batch || (collapsed || input.shift) && selection.caret == 0,
            Key::Right => batch || (collapsed || input.shift) && selection.caret == self.len,
            Key::Backspace => batch || collapsed && selection.caret == 0,
            Key::Delete => batch || collapsed && selection.caret == self.len,
            _ => false,
        })
    }

    pub fn reveal_caret(&self, ui: &mut Ui<'_>, list: &Response, index: usize) {
        let Some(selection) = ui.text_selection(&self.input) else {
            return;
        };
        let view = list.rect();
        let caret = selection.caret_rect;
        // 换行或重新聚焦后，列表可能已调整滚动位置。用同一轮布局中的段首和光标坐标定位。
        let y = caret.y.clamp(view.y, (view.bottom() - caret.h).max(view.y));
        let offset = view.y - self.row_top + caret.y - y;
        if offset > 0. || caret.y != y {
            ui.set_top_row(list, index, offset);
        }
    }
}

pub(super) struct LivePage {
    pub list: Response,
    pub active: Option<ActiveParagraph>,
    pub selection: Option<Range<usize>>,
}

pub(super) struct Row {
    range: Range<usize>,
    block: Option<usize>,
}

impl Row {
    fn preview(
        &self,
        ui: &mut Ui<'_>,
        block: Option<&Block>,
        source: &str,
        line: f32,
    ) -> Option<Response> {
        let Some(block) = block else {
            let (_, blank) = ui.column().w_fill().h(line).children_with_response(|_| {});
            return Some(blank);
        };
        let bounds = block.show_live(ui);
        if block.editable() {
            // 标记与渲染文本可能在不同位置折行。两个状态都为较高的一方保留空间。
            ui.column()
                .w_fill()
                .mt(block.source_top())
                .opacity(0.)
                .children(|ui| {
                    ui.text(&source[self.range.clone()]).aria_value("").w_fill();
                });
        }
        bounds
    }
}

fn push_blank_rows(rows: &mut Vec<Row>, mut start: usize, gap: &str) {
    for line in gap.split('\n') {
        let end = start + line.len();
        if line.trim().is_empty() {
            rows.push(Row {
                range: start..end,
                block: None,
            });
        }
        start = end + 1;
    }
}

// Markdown 解析会跳过段间空行。只补齐块外的空白，不拆开代码块等完整结构。
fn collect_rows(rows: &mut Vec<Row>, source: &str, reader: &Reader) {
    let mut start = 0;
    if !source.trim().is_empty() {
        for (i, block) in reader.blocks.iter().enumerate() {
            if start < block.range.start {
                push_blank_rows(rows, start, &source[start..block.range.start - 1]);
            }
            rows.push(Row {
                range: block.range.clone(),
                block: Some(i),
            });
            start = block.range.end + 1;
        }
    }
    // 末尾的换行符之后还有一个可输入的空行。
    if start <= source.len() {
        push_blank_rows(rows, start, &source[start..]);
    }
}

fn line_metrics(ui: &Ui<'_>) -> (f32, f32) {
    let size = ui.theme().font_size;
    let metrics = ui.font_system().metrics(Font::ui(size));
    let line = (metrics.ascent + metrics.descent).ceil();
    let advance = (size * 1.5).max(line).round();
    (line, advance)
}

pub(super) struct Paragraph<'a> {
    source: &'a str,
    reader: &'a Reader,
    rows: &'a [Row],
    pub index: usize,
    selection: TextSelection,
}

impl<'a> Paragraph<'a> {
    pub fn from_selection(
        source: &'a str,
        reader: &'a Reader,
        rows: &'a mut Vec<Row>,
        selection: TextSelection,
    ) -> Option<Self> {
        if rows.is_empty() {
            collect_rows(rows, source, reader);
        }
        let index = rows
            .partition_point(|row| row.range.start <= selection.caret)
            .saturating_sub(1);
        let row = rows.get(index)?;
        let span = selection.range();
        if span.start < row.range.start
            || span.end > row.range.end
            || row.block.is_some_and(|i| !reader.blocks[i].editable())
            || source.get(span).is_none()
        {
            return None;
        }
        Some(Self {
            source,
            reader,
            rows,
            index,
            selection,
        })
    }

    pub fn show(
        &self,
        ui: &mut Ui<'_>,
        full: &Response,
        previous: Option<ActiveParagraph>,
    ) -> LivePage {
        let mut active = None;
        let mut clicked = None;
        let mut under_pointer = None;
        let theme = ui.theme();
        let base = theme.font_size / theme.text_scale;
        // 与 CPUI 无边框多行输入框使用相同的首行高度和行距。
        let (line, advance) = line_metrics(ui);
        let pad = (advance - line) / 2.;
        let list = ui
            .list(self.rows.len())
            .estimated_row_height(advance)
            .h_fill()
            .show(|ui, index| {
                let row = &self.rows[index];
                let block = row.block.map(|i| &self.reader.blocks[i]);
                let style = match block {
                    Some(b) => theme.with_font_size(b.live_size(base)),
                    None => theme,
                };
                let top = if index == 0 { 36. + pad } else { 0. };
                let last = previous
                    .filter(|p| p.start == row.range.start)
                    .map(|p| p.input);
                let content = |ui: &mut Ui<'_>| {
                    let (line, advance) = line_metrics(ui);
                    let body = ui.stack().w_fill().max_w(MAX_TEXT_WIDTH);
                    if index == self.index {
                        let input = body.children(|ui| self.edit(ui, block, full, last));
                        (Some(input), None)
                    } else {
                        let bounds = body
                            .pb(advance - line)
                            .children(|ui| row.preview(ui, block, self.source, line));
                        (None, bounds)
                    }
                };
                // 外层接住行距和页边距的点击，输入框内的点击和拖选仍由原生控件处理。
                let ((field, bounds), area) = ui
                    .column()
                    .w_fill()
                    .items_center()
                    .px(PAGE_PADDING_X)
                    .pt(top)
                    .children_with_response(|ui| ui.with_theme(style, content));
                if let Some(input) = field {
                    active = Some(ActiveParagraph {
                        start: row.range.start,
                        input,
                        positioning: last.is_none_or(|last| last.rect().h != input.rect().h)
                            || input.focused() && !ui.input().keys.is_empty(),
                        row_top: area.rect().y,
                        len: row.range.len(),
                    });
                }
                if let Some((x, y)) = ui.pointer() {
                    let rect = area.rect();
                    if area.clicked() || bounds.is_some_and(|r| r.clicked()) {
                        clicked = Some(match bounds.or(field) {
                            Some(bounds) => ui.with_theme(style, |ui| {
                                let (_, advance) = line_metrics(ui);
                                let preview = block.filter(|_| field.is_none());
                                hit::offset_at(
                                    ui,
                                    self.source,
                                    row.range.clone(),
                                    preview,
                                    bounds.rect(),
                                    (x, y),
                                    advance,
                                )
                            }),
                            None => row.range.start,
                        });
                    }
                    if index != self.index && rect.contains(x, y + pad) {
                        under_pointer = Some(row);
                    }
                }
            });
        let mut selection = None;
        if ui.input().preedit.is_empty() && !ui.input().cancel {
            if list.clicked() {
                clicked = Some(self.source.len());
            }
            let released = active.is_some_and(|p| p.input.released());
            if (released || (clicked.is_some() && ui.input().shift))
                && let Some(row) = under_pointer
            {
                let end = if row.range.start < self.selection.anchor {
                    row.range.start
                } else {
                    row.range.end
                };
                selection = Some(self.selection.anchor..end);
            } else if let Some(offset) = clicked {
                let anchor = if ui.input().shift {
                    self.selection.anchor
                } else {
                    offset
                };
                ui.select_text(full, anchor..offset);
                // 即使仍在同一段，也要按全文选区恢复段落焦点，避免旧光标覆盖这次定位。
                active = None;
            }
        }
        LivePage {
            list,
            active,
            selection,
        }
    }

    fn edit(
        &self,
        ui: &mut Ui<'_>,
        block: Option<&Block>,
        full: &Response,
        previous: Option<Response>,
    ) -> Response {
        if let Some(block) = block {
            let (line, advance) = line_metrics(ui);
            ui.column()
                .w_fill()
                .pb(advance - line)
                .opacity(0.)
                .children(|ui| block.measure_live(ui));
        }
        let margin = block.map_or(0., Block::source_top);
        ui.key("paragraph", |ui| {
            ui.column()
                .w_fill()
                .mt(margin)
                .children(|ui| self.input(ui, full, previous))
        })
    }

    fn input(&self, ui: &mut Ui<'_>, full: &Response, previous: Option<Response>) -> Response {
        let range = self.rows[self.index].range.clone();
        let start = range.start;
        let original = &self.source[range];
        let mut value = original.to_owned();
        // CPUI 按完整行距计算可滚动高度，默认的自增长输入框却少了末行的行距差。
        // 首轮按实际折行自增长，之后用排版得到的完整高度，让整篇只由列表滚动。
        let (_, advance) = line_metrics(ui);
        let height = previous
            .and_then(|field| ui.scroll_metrics(&field))
            .map(|metrics| metrics.extent.max(advance));
        let field = ui
            .textarea(&mut value)
            .aria_label("当前段落")
            .unframed()
            .multiline(1);
        let field = match height {
            Some(height) => field.h(height),
            None => field.max_rows(u32::MAX),
        };
        let local = field
            .placeholder(if self.source.is_empty() {
                "开始写作…"
            } else {
                ""
            })
            .response();
        if previous.is_none() {
            ui.focus(&local);
            ui.select_text(
                &local,
                self.selection.anchor - start..self.selection.caret - start,
            );
            return local;
        }
        if local.changed() {
            let (range, inserted) = replacement(original, &value);
            ui.replace_text(full, start + range.start..start + range.end, inserted);
        }
        if let Some(cursor) = ui.text_selection(&local) {
            let anchor = start + cursor.anchor;
            let caret = start + cursor.caret;
            if local.changed() || (anchor, caret) != (self.selection.anchor, self.selection.caret) {
                ui.select_text(full, anchor..caret);
            }
        }
        local
    }
}
