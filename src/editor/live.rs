use std::ops::Range;

use cpui::{Font, Key, Rect, Response, TextSelection, Ui};

use crate::reader::{Block, Bullet, Reader, hit};

use super::inline::{self, Projection};
use super::search::Search;
use super::{MAX_TEXT_WIDTH, PAGE_PADDING_X};

#[derive(Clone, Copy)]
pub(super) struct ActiveParagraph {
    pub start: usize,
    pub input: Response,
    pub positioning: bool,
    row_top: f32,
    len: usize,
    revealed: (usize, usize),
    bullet: Option<Bullet>,
}

impl ActiveParagraph {
    // 在条目正文开头按退格时一次移除项目符号及空白，向左移动直接回到上一行。
    pub fn prepare_document_key(&self, ui: &mut Ui<'_>, full: &Response) {
        let Some(bullet) = self.bullet else {
            return;
        };
        let Some(selection) = ui.text_selection(&self.input) else {
            return;
        };
        if selection.anchor != 0 || selection.caret != 0 {
            return;
        }
        match ui.input().keys.as_slice() {
            [Key::Backspace] => ui.select_text(full, bullet.marker..bullet.content),
            [Key::Left] if !ui.input().shift => ui.select_text(full, self.start..self.start),
            _ => {}
        }
    }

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
        selection: Option<&Range<usize>>,
    ) -> Option<Response> {
        let Some(block) = block else {
            let text = &source[self.range.clone()];
            let color = ui.theme().selection;
            let (_, area) = ui
                .column()
                .w_fill()
                .min_h(line)
                .children_with_response(|ui| {
                    if let Some(range) = selection {
                        if text.is_empty() {
                            ui.column().w(5).h(line).bg(color).children(|_| {});
                            return;
                        }
                        let start = range.start.saturating_sub(self.range.start).min(text.len());
                        let end = range.end.saturating_sub(self.range.start).min(text.len());
                        ui.rich_text::<()>(|line| {
                            line.text(&text[..start]);
                            line.text(&text[start..end]).bg(color);
                            line.text(&text[end..]);
                        })
                        .w_fill();
                    } else if !text.is_empty() {
                        ui.text(text).w_fill();
                    }
                });
            return Some(area);
        };
        let bounds = block.show_live(ui, source, selection);
        if block.editable() {
            measure_source(ui, source, block);
        }
        bounds
    }
}

// 标记与渲染文本可能在不同位置折行。收起标记时也保留完整源码需要的高度。
fn measure_source(ui: &mut Ui<'_>, source: &str, block: &Block) {
    ui.column()
        .w_fill()
        .mt(block.source_top())
        .opacity(0.)
        .children(|ui| {
            ui.text(&source[block.content_range()])
                .aria_value("")
                .w_fill();
        });
}

fn push_gap_rows(rows: &mut Vec<Row>, mut start: usize, gap: &str) {
    for line in gap.split('\n') {
        let end = start + line.len();
        rows.push(Row {
            range: start..end,
            block: None,
        });
        start = end + 1;
    }
}

// 保留解析器跳过的空行和引用定义，使每个源码位置都有对应行。
fn collect_rows(rows: &mut Vec<Row>, source: &str, reader: &Reader) {
    let mut start = 0;
    if !source.trim().is_empty() {
        for (i, block) in reader.blocks.iter().enumerate() {
            if start < block.range.start {
                push_gap_rows(rows, start, &source[start..block.range.start - 1]);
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
        push_gap_rows(rows, start, &source[start..]);
    }
}

// 直接在未激活段落拖选时，按同一份预览排版确定起止位置，避免先点击一次激活。
fn preview_drag(
    ui: &mut Ui<'_>,
    source: &str,
    block: &Block,
    bounds: Response,
    point: (f32, f32),
) -> Option<Range<usize>> {
    let pressed = ui.input().pressed && bounds.pressed();
    let released = bounds.released() && bounds.rect().contains(point.0, point.1);
    let from = ui.local_mut(
        "preview-drag",
        || None,
        |start| {
            if pressed {
                *start = Some(point);
            }
            if released { start.take() } else { None }
        },
    )?;
    if from == point {
        return None;
    }
    let (_, advance) = line_metrics(ui);
    let offset = |p| {
        hit::offset_at(
            ui,
            source,
            block.range.clone(),
            Some(block),
            bounds.rect(),
            p,
            advance,
        )
    };
    let projection = Projection::new(source, block.content_range(), &block.inline, 0..0);
    let range = projection.preview_selection(offset(from), offset(point));
    (range.start != range.end).then_some(range)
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
    search: &'a Search,
}

impl<'a> Paragraph<'a> {
    pub fn from_selection(
        source: &'a str,
        reader: &'a Reader,
        rows: &'a mut Vec<Row>,
        selection: TextSelection,
        search: &'a Search,
    ) -> Option<Self> {
        if rows.is_empty() {
            collect_rows(rows, source, reader);
        }
        let index = rows
            .partition_point(|row| row.range.start <= selection.caret)
            .saturating_sub(1);
        rows.get(index)?;
        source.get(selection.range())?;
        Some(Self {
            source,
            reader,
            rows,
            index,
            selection,
            search,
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
        let mut dragged = None;
        let mut under_pointer = None;
        let row = &self.rows[self.index];
        // 拖动中的锚点和鼠标终点必须使用同一份可见文本，松开后才展开标记。
        let selected = self.selection.range();
        let across = selected.start < row.range.start || selected.end > row.range.end;
        let revealed = previous
            .filter(|p| p.start == row.range.start && ui.input().down)
            .map_or((selected.start, selected.end), |p| p.revealed);
        let block = row.block.map(|i| &self.reader.blocks[i]);
        let inline = block.map_or(&[][..], |b| b.inline.as_slice());
        let range = block.map_or_else(|| row.range.clone(), Block::content_range);
        if selected.is_empty() && selected.start < range.start {
            ui.select_text(full, range.start..range.start);
        }
        let shown = if previous.is_some_and(|p| p.input.focused())
            && inline::selects_text(ui, inline, &selected)
        {
            0..0
        } else {
            revealed.0..revealed.1
        };
        let projection = Projection::new(self.source, range, inline, shown);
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
                let bullet = block.and_then(|b| b.bullet);
                let highlight =
                    (across && selected.start <= row.range.end && selected.end > row.range.start)
                        .then_some(&selected);
                let preview = block.filter(|b| b.editable() || highlight.is_none());
                let last = previous
                    .filter(|p| {
                        p.start == row.range.start && p.bullet.is_some() == bullet.is_some()
                    })
                    .map(|p| p.input);
                let content = |ui: &mut Ui<'_>| {
                    let (line, advance) = line_metrics(ui);
                    let body = ui.stack().w_fill().max_w(MAX_TEXT_WIDTH);
                    if index == self.index && !across {
                        let input =
                            body.children(|ui| self.edit(ui, block, full, last, &projection));
                        (Some(input), None)
                    } else {
                        let bounds = body
                            .pb(advance - line)
                            .children(|ui| row.preview(ui, preview, self.source, line, highlight));
                        (None, bounds)
                    }
                };
                let show = |ui: &mut Ui<'_>| {
                    // 圆点和缩进只创建一次，文本测量、预览与输入框共享剩余宽度。
                    if let Some(b) = block.filter(|b| b.bullet.is_some()) {
                        // 圆点与正文各自补齐末行行距，折行时以较高的一侧为准。
                        let (line, advance) = line_metrics(ui);
                        ui.stack()
                            .w_fill()
                            .max_w(MAX_TEXT_WIDTH)
                            .children(|ui| b.frame(ui, advance - line, content))
                    } else {
                        content(ui)
                    }
                };
                // 外层接住行距和页边距的点击，输入框内的点击和拖选仍由原生控件处理。
                let ((field, bounds), area) = ui
                    .column()
                    .w_fill()
                    .items_center()
                    .px(PAGE_PADDING_X)
                    .pt(top)
                    .children_with_response(|ui| ui.with_theme(style, show));
                if let Some(input) = field {
                    active = Some(ActiveParagraph {
                        start: row.range.start,
                        bullet,
                        input,
                        positioning: last.is_none_or(|last| last.rect().h != input.rect().h)
                            || input.focused() && !ui.input().keys.is_empty(),
                        row_top: area.rect().y,
                        len: projection.text.len(),
                        revealed,
                    });
                }
                if across && index == self.index && full.focused() {
                    let anchor = bounds.unwrap_or(area).rect();
                    let rect = full.rect();
                    ui.set_ime_caret(
                        full,
                        Rect::new(anchor.x - rect.x, anchor.y - rect.y, 1., line),
                    );
                }
                if let Some((x, y)) = ui.pointer() {
                    let rect = area.rect();
                    if let (Some(bounds), Some(block)) = (bounds, preview)
                        && (bounds.pressed() || bounds.released())
                        && !ui.input().shift
                    {
                        let span = ui.with_theme(style, |ui| {
                            preview_drag(ui, self.source, block, bounds, (x, y))
                        });
                        if span.is_some() {
                            dragged = span;
                        }
                    }
                    if area.clicked() || bounds.is_some_and(|r| r.clicked()) {
                        clicked = Some(ui.with_theme(style, |ui| {
                            let (_, advance) = line_metrics(ui);
                            let point = (x, y);
                            if let Some(input) = field {
                                return projection.offset_at(ui, input.rect(), point, advance);
                            }
                            bounds.map_or(row.range.start, |area| {
                                let pos = hit::offset_at(
                                    ui,
                                    self.source,
                                    row.range.clone(),
                                    preview,
                                    area.rect(),
                                    point,
                                    advance,
                                );
                                match block {
                                    Some(b) if area.rect().contains(x, y) => b.text_edge(pos),
                                    _ => pos,
                                }
                            })
                        }));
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
            // released 也包括普通单击，只有离开输入框才可能跨段拖选。
            let released = active.is_some_and(|p| {
                p.input.released()
                    && !p.input.clicked()
                    && ui
                        .pointer()
                        .is_some_and(|(x, y)| !p.input.rect().contains(x, y))
            });
            if (released || (clicked.is_some() && ui.input().shift))
                && let Some(row) = under_pointer
            {
                let end = if row.range.start < self.selection.anchor {
                    row.range.start
                } else {
                    row.range.end
                };
                selection = Some(self.selection.anchor..end);
            } else if let Some(range) = dragged {
                ui.select_text(full, range);
                active = None;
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
        projection: &Projection<'_>,
    ) -> Response {
        if let Some(block) = block {
            let (line, advance) = line_metrics(ui);
            ui.column()
                .w_fill()
                .pb(advance - line)
                .opacity(0.)
                .children(|ui| block.measure_live(ui));
            if projection.folded() {
                ui.column()
                    .w_fill()
                    .pb(advance - line)
                    .children(|ui| measure_source(ui, self.source, block));
            }
        }
        let margin = block.map_or(0., Block::source_top);
        ui.key("paragraph", |ui| {
            ui.stack()
                .w_fill()
                .mt(margin)
                .children(|ui| self.input(ui, full, previous, projection))
        })
    }

    fn input(
        &self,
        ui: &mut Ui<'_>,
        full: &Response,
        previous: Option<Response>,
        projection: &Projection<'_>,
    ) -> Response {
        let mut value = projection.text.to_string();
        let expected = projection.selection(self.selection);
        if let Some(previous) = previous
            && let Some(cursor) = ui.text_selection(&previous)
            && (cursor.anchor, cursor.caret) != (expected.start, expected.end)
        {
            ui.select_text(&previous, expected.clone());
        }
        let styled = projection.styled() && !inline::native_text(ui);
        let mut theme = ui.theme();
        if styled {
            theme.foreground = theme.foreground.alpha(0.);
        }
        let local = ui.with_theme(theme, |ui| {
            self.textarea(ui, previous, &mut value, projection)
        });
        if styled {
            projection.show_styles(ui);
        }
        if previous.is_none() {
            if !self.search.focused {
                ui.focus(&local);
            }
            ui.select_text(&local, expected);
            return local;
        }
        if let Some(cursor) = ui.text_selection(&local) {
            if local.changed() {
                let edit = projection.edit(self.selection, &value, cursor.caret);
                ui.replace_text(full, edit.target, &edit.text);
                ui.select_text(full, edit.selection);
            } else if cursor.anchor == cursor.caret
                && (local.clicked() || local.pressed() && ui.input().pressed)
            {
                let pos = projection.text_edge(cursor.caret);
                if (self.selection.anchor, self.selection.caret) != (pos, pos) {
                    ui.select_text(full, pos..pos);
                }
            } else if (cursor.anchor, cursor.caret) != (expected.start, expected.end) {
                ui.select_text(
                    full,
                    projection.source_selection(cursor.anchor, cursor.caret),
                );
            }
        }
        local
    }

    fn textarea(
        &self,
        ui: &mut Ui<'_>,
        previous: Option<Response>,
        value: &mut String,
        projection: &Projection<'_>,
    ) -> Response {
        // 末行也占完整行距，段落随内容展开，整篇只由列表滚动。
        let (_, advance) = line_metrics(ui);
        let height = previous
            .and_then(|field| ui.scroll_metrics(&field))
            .map(|metrics| metrics.extent.max(advance));
        let code = ui.theme().muted;
        let highlight = ui.theme().selection;
        let mut field = ui
            .textarea(value)
            .aria_label("当前段落")
            .unframed()
            .multiline(1);
        if self.rows[self.index]
            .block
            .is_some_and(|i| !self.reader.blocks[i].editable())
        {
            field = field.mono();
        }
        for range in projection.code_ranges() {
            field = field.highlight(range, code);
        }
        if let Some(range) = self.search.current()
            && range == self.selection.range()
        {
            let selection = projection.selection(self.selection);
            field = field.highlight(selection, highlight);
        }
        let field = match height {
            Some(height) => field.h(height),
            None => field.max_rows(u32::MAX),
        };
        field
            .placeholder(if self.source.is_empty() {
                "开始写作…"
            } else {
                ""
            })
            .response()
    }
}
