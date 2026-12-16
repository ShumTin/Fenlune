use std::ops::Range;

use cpui::{Font, Key, Response, TextSelection, Ui};

use crate::reader::{Block, Reader};

use super::history::replacement;
use super::{MAX_TEXT_WIDTH, PAGE_PADDING_X};

#[derive(Clone, Copy)]
pub(super) struct ActiveParagraph {
    pub start: usize,
    pub input: Response,
    pub positioning: bool,
}

pub(super) struct LivePage {
    pub list: Response,
    pub active: Option<ActiveParagraph>,
    pub selection: Option<Range<usize>>,
}

// 换行、跨段移动和删除都由全文处理，在下一次文字上屏前同步新段的选区。
pub(super) fn uses_document_keys(ui: &Ui<'_>) -> bool {
    ui.input().preedit.is_empty()
        && ui.input().keys.iter().any(|key| {
            matches!(
                key,
                Key::SelectAll
                    | Key::Enter
                    | Key::Up
                    | Key::Down
                    | Key::Left
                    | Key::Right
                    | Key::WordLeft
                    | Key::WordRight
                    | Key::Backspace
                    | Key::Delete
                    | Key::PageUp
                    | Key::PageDown
            )
        })
}

pub(super) struct Row {
    range: Range<usize>,
    block: Option<usize>,
}

impl Row {
    fn click_offset(
        &self,
        ui: &Ui<'_>,
        source: &str,
        font: Font,
        point: (f32, f32),
        width: f32,
        advance: f32,
    ) -> usize {
        let (x, y) = point;
        if y < 0. {
            return self.range.start;
        }
        // 同一段可以包含多个换行，点行尾空白时只定位到当前行末。
        let mut start = self.range.start;
        let row = (y / advance) as usize;
        for (index, text) in source[self.range.clone()].split('\n').enumerate() {
            let end = start + text.len();
            if index == row || end == self.range.end {
                return if x >= width || x >= ui.font_system().measure(font, text) {
                    end
                } else {
                    start
                };
            }
            start = end + 1;
        }
        self.range.end
    }

    fn preview(&self, ui: &mut Ui<'_>, block: Option<&Block>, source: &str, line: f32) {
        let Some(block) = block else {
            ui.column().w_fill().h(line);
            return;
        };
        block.show_live(ui);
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

    pub fn show(&self, ui: &mut Ui<'_>, full: &Response, previous: Option<usize>) -> LivePage {
        let mut active = None;
        let mut clicked = None;
        let mut under_pointer = None;
        let theme = ui.theme();
        let base = theme.font_size / theme.text_scale;
        // 与 CPUI 无边框多行输入框使用相同的首行高度和行距。
        let metrics = ui.font_system().metrics(Font::ui(theme.font_size));
        let line = (metrics.ascent + metrics.descent).ceil();
        let advance = (theme.font_size * 1.5).max(line).round();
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
                let top = if index == 0 { 36. } else { 0. };
                let content = |ui: &mut Ui<'_>| {
                    if index == self.index {
                        active = Some(self.edit(ui, block, full, previous));
                    } else {
                        row.preview(ui, block, self.source, line);
                    }
                };
                // 外层接住行距和页边距的点击，输入框内的点击和拖选仍由原生控件处理。
                let (_, area) = ui
                    .column()
                    .w_fill()
                    .items_center()
                    .px(PAGE_PADDING_X)
                    .pt(top)
                    .children_with_response(|ui| {
                        ui.with_theme(style, |ui| {
                            ui.stack()
                                .w_fill()
                                .max_w(MAX_TEXT_WIDTH)
                                .py(pad)
                                .children(content);
                        });
                    });
                if let Some((x, y)) = ui.pointer() {
                    let rect = area.rect();
                    if area.clicked() {
                        // 点击区域覆盖整行，定位光标时以居中后的正文左缘为原点。
                        let width = (rect.w - 2. * PAGE_PADDING_X).clamp(0., MAX_TEXT_WIDTH);
                        let point = (x - rect.x - (rect.w - width) / 2., y - rect.y - top);
                        clicked = Some(row.click_offset(
                            ui,
                            self.source,
                            Font::ui(style.font_size),
                            point,
                            width,
                            advance,
                        ));
                    }
                    if index != self.index && rect.contains(x, y) {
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
        previous: Option<usize>,
    ) -> ActiveParagraph {
        if let Some(block) = block {
            ui.column()
                .w_fill()
                .opacity(0.)
                .children(|ui| block.measure_live(ui));
        }
        let margin = block.map_or(0., Block::source_top);
        let start = self.rows[self.index].range.start;
        let input = ui.key("paragraph", |ui| {
            ui.column()
                .w_fill()
                .mt(margin)
                .children(|ui| self.input(ui, full, previous))
        });
        ActiveParagraph {
            start,
            input,
            positioning: previous != Some(start),
        }
    }

    fn input(&self, ui: &mut Ui<'_>, full: &Response, previous: Option<usize>) -> Response {
        let range = self.rows[self.index].range.clone();
        let start = range.start;
        let original = &self.source[range];
        let mut value = original.to_owned();
        let accent = ui.theme().accent;
        let local = ui.column().w_fill().children(|ui| {
            ui.column()
                .absolute()
                .left(-17)
                .inset_y(0)
                .w(2)
                .rounded(1)
                .bg(accent)
                .children(|_| {});
            ui.textarea(&mut value)
                .aria_label("当前段落")
                .unframed()
                .multiline(1)
                .max_rows(u32::MAX)
                .placeholder(if self.source.is_empty() {
                    "开始写作…"
                } else {
                    ""
                })
                .response()
        });
        if previous != Some(start) {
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
