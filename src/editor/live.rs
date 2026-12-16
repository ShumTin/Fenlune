use std::ops::Range;

use cpui::{Font, Key, Place, Rect, Response, Sizing, TextSelection, Theme, Ui};
use unicode_segmentation::UnicodeSegmentation;

use crate::reader::{Block, Bullet, InlineStyle, Reader, hit};
use crate::style::{CODE_SCALE, code_line_height};

use super::inline::{self, Projection};
use super::search::Search;
use super::{MAX_TEXT_WIDTH, PAGE_PADDING_X};

mod bullet;
mod menu;
mod wrap;

struct Field {
    input: Response,
    caret: Option<Rect>,
}

#[derive(Clone, Copy)]
pub(super) struct ActiveParagraph {
    pub start: usize,
    pub input: Response,
    pub positioning: bool,
    row_top: f32,
    len: usize,
    revealed: (usize, usize),
    bullet: Option<Bullet>,
    mixed_caret: Option<Rect>,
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
        let caret = self.mixed_caret.unwrap_or(selection.caret_rect);
        let collapsed = selection.anchor == selection.caret;
        input.keys.iter().any(|key| match key {
            Key::SelectAll | Key::Enter | Key::WordLeft | Key::WordRight => true,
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
        if let Some(selection) = ui.text_selection(&self.input) {
            reveal_line(
                ui,
                list,
                index,
                self.row_top,
                self.mixed_caret.unwrap_or(selection.caret_rect),
            );
        }
    }
}

// 用同一轮布局中的段首和字间坐标定位，避免长段落回到段首。
fn reveal_line(ui: &mut Ui<'_>, list: &Response, index: usize, top: f32, caret: Rect) {
    let view = list.rect();
    let y = caret.y.clamp(view.y, (view.bottom() - caret.h).max(view.y));
    let offset = view.y - top + caret.y - y;
    if offset > 0. || caret.y != y {
        ui.set_top_row(list, index, offset);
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
            let area = ui.row().w_fill().overflow_hidden().min_h(line);
            let area = if self.block.is_some() {
                area.mono()
            } else {
                area
            };
            let (_, area) = area.children_with_response(|ui| {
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
                    .w(Sizing::Percent(1.));
                } else if !text.is_empty() {
                    ui.text(text).w(Sizing::Percent(1.));
                }
            });
            return Some(area);
        };
        let bounds = block.show_live(ui, source, selection);
        if block.is_code() || block.editable() && !block.plain_text(source) {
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
            let range = block.content_range();
            if block.is_code() {
                // 隐藏围栏时也留出原生输入框需要的高度，避免激活时推移后文。
                let pad = ui.theme().font_size / CODE_SCALE;
                let advance = line_metrics(ui).1 / ui.theme().text_scale;
                ui.row().w_fill().px(pad).overflow_hidden().children(|ui| {
                    ui.text(&source[range])
                        .mono()
                        .line_height(advance)
                        .w(Sizing::Percent(1.))
                        .aria_value("");
                });
                return;
            }
            if block
                .inline
                .iter()
                .any(|part| part.style == InlineStyle::Code)
            {
                let shown = Projection::new(source, range.clone(), Some(block), range);
                let width = ui.available_width();
                let (line, advance) = line_metrics(ui);
                let last = hit::inline_cursor(
                    ui,
                    &shown.text,
                    &shown.code,
                    shown.text.len(),
                    width,
                    advance,
                )
                .0;
                ui.column().w_fill().h(last.y + line);
            } else {
                ui.text(&source[range]).aria_value("").w_fill();
            }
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

// 记录按下时的全文锚点。标记展开、焦点改变和滚动都不能改变它。
#[derive(Clone, Copy)]
pub(super) struct Drag {
    row: usize,
    anchor: usize,
    origin: (f32, f32),
    native: bool,
    viewport: Rect,
}

impl Drag {
    fn moved(self, (x, y): (f32, f32)) -> bool {
        (x - self.origin.0).hypot(y - self.origin.1) >= 3.
    }

    // 越过上下边缘时仍按可见行命中，列表继续向该方向滚动。
    fn clamp(self, (x, y): (f32, f32)) -> (f32, f32) {
        let r = self.viewport;
        (
            x.clamp(r.x, r.right()),
            y.clamp(r.y, (r.bottom() - 1.).max(r.y)),
        )
    }

    fn scroll(self, ui: &mut Ui<'_>, list: &Response) {
        let Some(point) = ui.pointer() else { return };
        let delta = (point.1 - self.clamp(point).1).clamp(-36., 36.);
        if delta != 0.
            && self.moved(point)
            && let Some(metrics) = ui.scroll_metrics(list)
        {
            let offset = (metrics.offset + delta).clamp(0., metrics.max_offset());
            if offset != metrics.offset {
                ui.set_scroll_offset(list, offset);
                ui.request_repaint();
            }
        }
    }
}

// 当前行的排版结果。指针与输入法共用同一个正文矩形、字号和源码范围。
struct RowLayout<'a> {
    index: usize,
    style: Theme,
    area: Response,
    field: Option<Response>,
    bounds: Option<Response>,
    dot: Option<bullet::Dot>,
    preview: Option<&'a Block>,
}

impl RowLayout<'_> {
    fn advance(&self, ui: &Ui<'_>) -> f32 {
        if self.field.is_none() && self.preview.is_some_and(Block::is_code) {
            code_line_height(ui.theme())
        } else {
            line_metrics(ui).1
        }
    }

    fn content(&self, row: &Row) -> hit::Content<'_> {
        let size = self.style.font_size;
        match self.preview {
            Some(block) => hit::Content::Preview(block),
            None if row.block.is_some() => hit::Content::Raw(Font::mono(size)),
            None => hit::Content::Raw(Font::ui(size)),
        }
    }

    fn text_rect(&self) -> Rect {
        self.field.or(self.bounds).unwrap_or(self.area).rect()
    }

    fn clicked(&self) -> bool {
        self.area.clicked()
            || self.bounds.is_some_and(|r| r.clicked())
            || self.dot.is_some_and(|d| d.area.clicked())
    }

    fn under_pointer(&self, ui: &Ui<'_>, point: (f32, f32), drag: Option<Drag>, pad: f32) -> bool {
        if self.clicked()
            || ui.input().pressed
                && (self.area.pressed()
                    || self.field.or(self.bounds).is_some_and(|r| r.pressed())
                    || self.dot.is_some_and(|d| d.area.pressed()))
        {
            return true;
        }
        let Some(d) = drag else { return false };
        if !d.moved(point)
            || d.native && self.field.is_some() && !self.dot.is_some_and(|dot| dot.before(point))
        {
            return false;
        }
        let rect = self.area.rect();
        let (x, y) = point;
        rect.contains(x, y) || self.index != d.row && y < rect.y && rect.contains(x, y + pad)
    }

    fn offset_at(
        &self,
        ui: &mut Ui<'_>,
        source: &str,
        row: &Row,
        point: (f32, f32),
        projection: &Projection<'_>,
    ) -> usize {
        if let Some(dot) = self.dot.filter(|d| d.before(point)) {
            return dot.prefix.marker;
        }
        let bounds = self.text_rect();
        ui.with_theme(self.style, |ui| {
            let advance = self.advance(ui);
            if self.field.is_some() {
                return projection.offset_at(ui, bounds, point, advance);
            }
            let pos = hit::offset_at(
                ui,
                source,
                row.range.clone(),
                self.content(row),
                bounds,
                point,
                advance,
            );
            match self.preview {
                Some(b) if bounds.contains(point.0, point.1) => b.text_edge(pos),
                _ => pos,
            }
        })
    }

    fn position_ime(
        &self,
        ui: &mut Ui<'_>,
        full: &Response,
        source: &str,
        row: &Row,
        start: usize,
    ) -> Rect {
        let mut caret = ui.with_theme(self.style, |ui| {
            hit::caret_at(
                ui,
                source,
                row.range.clone(),
                self.content(row),
                self.text_rect(),
                start,
                self.advance(ui),
            )
        });
        if let Some(dot) = self.dot.filter(|d| start <= d.prefix.marker) {
            caret.x = dot.caret_x();
        }
        let rect = full.rect();
        ui.set_ime_caret(
            full,
            Rect::new(caret.x - rect.x, caret.y - rect.y, 1., caret.h),
        );
        preedit(ui, caret, self.style);
        caret
    }
}

// 替换起点由实际排版决定，中文提交仍由原生控件处理。
fn preedit(ui: &mut Ui<'_>, caret: Rect, style: Theme) {
    if !ui.input().preedit.is_empty() {
        let preedit = ui.input().preedit.clone();
        ui.overlay(Place::At(caret.x, caret.y))
            .bg_surface()
            .children(|ui| {
                ui.rich_text::<()>(|line| {
                    line.text(&preedit).underline();
                })
                .text_size(style.font_size / style.text_scale)
                .line_height(caret.h);
            });
    }
}

pub(super) fn line_metrics(ui: &Ui<'_>) -> (f32, f32) {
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
        let index = row_at(rows, selection.caret);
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
        drag: &mut Option<Drag>,
    ) -> LivePage {
        let mut active = None;
        let mut target = None;
        let mut ime_line = None;
        let mut menu = menu::EditMenu::load(ui);
        if ui.input().pressed || ui.input().cancel || !ui.input().preedit.is_empty() {
            *drag = None;
        }
        let pointer = ui.pointer().map(|p| drag.map_or(p, |d| d.clamp(p)));
        let row = &self.rows[self.index];
        // 拖动中的锚点和鼠标终点必须使用同一份可见文本，松开后才展开标记。
        let selected = self.selection.range();
        let revealed = previous
            .filter(|p| p.start == row.range.start && ui.input().down)
            .map_or((selected.start, selected.end), |p| p.revealed);
        let block = row.block.map(|i| &self.reader.blocks[i]);
        let inline = block.map_or(&[][..], |b| b.inline.as_slice());
        let range = block.map_or_else(|| row.range.clone(), Block::content_range);
        // 被折叠的列表前缀也属于文稿。局部框无法表达的选区交给全文处理。
        let before_marker = selected.is_empty()
            && block
                .and_then(|b| b.bullet)
                .is_some_and(|b| b.marker == selected.start);
        let across = before_marker
            || !selected.is_empty()
                && (selected.start < range.start
                    || selected.end > range.end
                    || drag.is_some_and(|d| !d.native && d.row == self.index));
        if !across && selected.start < range.start {
            ui.select_text(full, range.start..range.start);
        }
        let shown = if previous.is_some_and(|p| p.input.focused())
            && inline::selects_text(ui, inline, &selected)
        {
            0..0
        } else {
            revealed.0..revealed.1
        };
        let projection = Projection::new(self.source, range, block, shown);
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
                    let code_pad = ui.theme().font_size / CODE_SCALE;
                    let mut body = ui.stack().w_fill().max_w(MAX_TEXT_WIDTH);
                    if preview.is_none() && block.is_some_and(Block::is_code) {
                        body = body.px(code_pad).bg_muted().rounded(6);
                    }
                    if index == self.index && !across {
                        let input =
                            body.children(|ui| self.edit(ui, block, full, last, &projection));
                        (Some(input), None)
                    } else {
                        let bounds = body
                            .pb(if preview.is_some_and(Block::is_code) {
                                0.
                            } else {
                                advance - line
                            })
                            .children(|ui| row.preview(ui, preview, self.source, line, highlight));
                        (None, bounds)
                    }
                };
                let mut dot = None;
                let show = |ui: &mut Ui<'_>| {
                    // 圆点和缩进只创建一次，文本测量、预览与输入框共享剩余宽度。
                    if let (Some(b), Some(prefix)) = (block, bullet) {
                        let marker = |ui: &mut Ui<'_>, text: &str| {
                            dot = Some(bullet::Dot::show(ui, text, prefix, &selected, full));
                        };
                        ui.stack()
                            .w_fill()
                            .max_w(MAX_TEXT_WIDTH)
                            .children(|ui| b.frame(ui, marker, content))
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
                let field = field.map(|Field { input, caret }| {
                    active = Some(ActiveParagraph {
                        start: row.range.start,
                        bullet,
                        mixed_caret: caret,
                        input,
                        positioning: last.is_none_or(|last| last.rect().h != input.rect().h)
                            || input.focused() && !ui.input().keys.is_empty(),
                        row_top: area.rect().y,
                        len: projection.text.len(),
                        revealed,
                    });
                    input
                });
                let layout = RowLayout {
                    index,
                    style,
                    area,
                    field,
                    bounds,
                    dot,
                    preview,
                };
                for surface in field
                    .or(bounds)
                    .into_iter()
                    .chain(dot.map(|d| d.area))
                    .chain([area])
                {
                    menu.track(surface, || {
                        Some(layout.offset_at(ui, self.source, row, ui.pointer()?, &projection))
                    });
                }
                if across
                    && full.focused()
                    && (row.range.start..=row.range.end).contains(&selected.start)
                {
                    let caret = layout.position_ime(ui, full, self.source, row, selected.start);
                    ime_line = Some((index, area.rect().y, caret));
                }
                if let Some(point) = pointer
                    && layout.under_pointer(ui, point, *drag, pad)
                {
                    target = Some(layout);
                }
            });
        if full.focused() && active.is_none() && !ui.input().preedit.is_empty() {
            if let Some((index, top, caret)) = ime_line {
                reveal_line(ui, &list, index, top, caret);
            } else {
                ui.scroll_to_row(&list, row_at(self.rows, selected.start));
            }
        }
        menu.track(list, || Some(self.source.len()));
        let selection = menu
            .show(ui, full, self, &projection)
            .or_else(|| self.pointer_selection(ui, &list, drag, target, &projection));
        LivePage {
            list,
            active,
            selection,
        }
    }

    fn pointer_selection(
        &self,
        ui: &mut Ui<'_>,
        list: &Response,
        drag: &mut Option<Drag>,
        target: Option<RowLayout<'_>>,
        projection: &Projection<'_>,
    ) -> Option<Range<usize>> {
        let current = *drag;
        if ui.input().released || !ui.input().down {
            *drag = None;
        } else if let Some(d) = current {
            d.scroll(ui, list);
        }
        if !ui.input().preedit.is_empty() || ui.input().cancel {
            return None;
        }
        let shift = ui.input().shift;
        let anchor = |at| {
            if shift { self.selection.anchor } else { at }
        };
        let Some(layout) = target else {
            let end = self.source.len();
            return list.clicked().then(|| anchor(end)..end);
        };
        let row = &self.rows[layout.index];
        let point = ui.pointer()?;
        let point = current.map_or(point, |d| d.clamp(point));
        let offset = layout.offset_at(ui, self.source, row, point, projection);
        if ui.input().pressed && ui.input().down {
            *drag = Some(Drag {
                row: layout.index,
                origin: point,
                native: projection.code.is_empty() && layout.field.is_some_and(|r| r.pressed()),
                viewport: list.rect(),
                anchor: anchor(offset),
            });
        }
        if let Some(d) = current.filter(|d| d.moved(point)) {
            // 文字上按实际字间定位，只有拖到段间空白才沿用整段边界。
            if layout.index != d.row && point.1 < layout.text_rect().y {
                let end = if row.range.start < d.anchor {
                    row.range.start
                } else {
                    row.range.end
                };
                return Some(d.anchor..end);
            }
            if layout.index == d.row
                && !shift
                && let Some(b) = layout.preview
                && d.anchor.min(offset) >= b.content_range().start
            {
                let preview = Projection::new(self.source, b.content_range(), Some(b), 0..0);
                return Some(preview.preview_selection(d.anchor, offset));
            }
            return Some(d.anchor..offset);
        }
        layout.clicked().then(|| anchor(offset)..offset)
    }

    fn edit(
        &self,
        ui: &mut Ui<'_>,
        block: Option<&Block>,
        full: &Response,
        previous: Option<Response>,
        projection: &Projection<'_>,
    ) -> Field {
        if let Some(block) = block.filter(|b| !b.plain_text(self.source)) {
            let (line, advance) = line_metrics(ui);
            ui.column()
                .w_fill()
                .pb(if block.is_code() { 0. } else { advance - line })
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
        let code_pad = ui.theme().font_size / CODE_SCALE;
        ui.key("paragraph", |ui| {
            let mut body = ui.stack().w_fill().mt(margin);
            if block.is_some_and(Block::is_code) {
                body = body.px(code_pad).bg_muted().rounded(6);
            }
            body.children(|ui| self.input(ui, full, previous, projection))
        })
    }

    fn input(
        &self,
        ui: &mut Ui<'_>,
        full: &Response,
        previous: Option<Response>,
        projection: &Projection<'_>,
    ) -> Field {
        let mut value = projection.text.to_string();
        let expected = projection.selection(self.selection);
        if let Some(previous) = previous
            && let Some(cursor) = ui.text_selection(&previous)
            && (cursor.anchor, cursor.caret) != (expected.start, expected.end)
        {
            ui.select_text(&previous, expected.clone());
        }
        let field = self.draw_input(ui, previous, projection, &expected, &mut value);
        let local = field.input;
        if previous.is_none() {
            if !self.search.focused {
                ui.focus(&local);
            }
            ui.select_text(&local, expected);
            return field;
        }
        if let Some(cursor) = ui.text_selection(&local) {
            if local.changed() {
                let mut edit = projection.edit(self.selection, &value, cursor.caret);
                if !local.pasted() && !ui.input().text.is_empty() {
                    edit.complete_fence(self.source, self.reader);
                }
                ui.replace_text(full, edit.target, &edit.text);
                ui.select_text(full, edit.selection);
            } else if ui.input().pressed
                && !ui.input().shift
                && (local.pressed() || local.clicked())
                && cursor.anchor != cursor.caret
                && let Some(range) = self.multi_click_selection(cursor.range(), projection)
            {
                ui.select_text(full, range);
            } else if !projection.code.is_empty()
                && (ui.input().pressed || ui.input().down || ui.input().released || local.clicked())
            {
                if ui.input().pressed
                    && (local.pressed() || local.clicked())
                    && let Some(point) = ui.pointer()
                {
                    let i = projection.local_offset(ui, local.rect(), point, line_metrics(ui).1);
                    let pos = projection.text_edge(i);
                    let anchor = if ui.input().shift {
                        self.selection.anchor
                    } else {
                        pos
                    };
                    ui.select_text(full, anchor..pos);
                }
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
        field
    }

    fn draw_input(
        &self,
        ui: &mut Ui<'_>,
        previous: Option<Response>,
        projection: &Projection<'_>,
        expected: &Range<usize>,
        value: &mut String,
    ) -> Field {
        let (line, advance) = line_metrics(ui);
        let edge = wrap::line_end(ui, previous, projection, expected);
        let styled = projection.styled() && ui.input().preedit.is_empty();
        let source = self.rows[self.index]
            .block
            .filter(|_| ui.input().preedit.is_empty())
            .and_then(|i| self.reader.blocks[i].highlighted_source(self.source));
        let mixed = (!projection.code.is_empty()).then(|| projection.layout(ui, expected));
        let height = match &mixed {
            Some(layout) => Some(layout.height() + advance - line),
            None => previous
                .and_then(|field| ui.scroll_metrics(&field))
                .map(|metrics| metrics.extent.max(advance)),
        };
        let mut theme = ui.theme();
        if styled || source.is_some() {
            theme.foreground = theme.foreground.alpha(0.);
        }
        if edge.is_some() {
            theme.accent = theme.accent.alpha(0.);
        }
        // 插入和移除反引号时保留同一个原生输入框，避免焦点与选区被重置。
        let opacity = if mixed.is_some() { 0. } else { 1. };
        let input =
            ui.column().w_fill().opacity(opacity).children(|ui| {
                ui.with_theme(theme, |ui| self.textarea(ui, height, value, projection))
            });
        let mut caret = edge;
        if let Some(layout) = mixed {
            layout.overlay(ui);
            if input.focused() && caret.is_none() {
                let pos = if ui.input().preedit.is_empty() {
                    expected.end
                } else {
                    expected.start.min(expected.end)
                };
                caret = Some(
                    hit::inline_cursor(
                        ui,
                        &projection.text,
                        &projection.code,
                        pos,
                        input.rect().w,
                        advance,
                    )
                    .0,
                );
            }
        } else if let Some(code) = source {
            code.overlay(ui, advance);
        } else if styled {
            projection.show_styles(ui);
        }
        let caret = caret.map(|rect| {
            wrap::draw_caret(ui, &input, rect);
            let area = input.rect();
            let pos = Rect::new(area.x + rect.x, area.y + rect.y, rect.w, rect.h);
            preedit(ui, pos, ui.theme());
            pos
        });
        Field { input, caret }
    }

    // CPUI 在按下时完成多击选词或选段。只校正标记显隐造成的偏移。
    fn multi_click_selection(
        &self,
        local: Range<usize>,
        projection: &Projection<'_>,
    ) -> Option<Range<usize>> {
        let block = &self.reader.blocks[self.rows[self.index].block?];
        // 三击选中当前段的完整正文，包含两端隐藏的标记，保留列表圆点。
        if local == (0..projection.text.len()) {
            return Some(block.content_range());
        }
        if local.contains(&projection.selection(self.selection).end) {
            return None;
        }
        // 第一次点击会展开标记，第二次点击相同屏幕位置可能落在星号上。
        let pos = self.selection.caret;
        let text = block
            .inline
            .iter()
            .filter(|m| m.inner.start <= pos && pos <= m.inner.end)
            .min_by_key(|m| m.inner.len())
            .map_or_else(|| block.content_range(), |m| m.inner.clone());
        self.source[text.clone()]
            .split_word_bound_indices()
            .map(|(i, word)| text.start + i..text.start + i + word.len())
            .find(|range| range.contains(&pos) || range.end == text.end)
    }

    fn textarea(
        &self,
        ui: &mut Ui<'_>,
        height: Option<f32>,
        value: &mut String,
        projection: &Projection<'_>,
    ) -> Response {
        // 末行也占完整行距，段落随内容展开，整篇只由列表滚动。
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

fn row_at(rows: &[Row], offset: usize) -> usize {
    rows.partition_point(|row| row.range.start <= offset)
        .saturating_sub(1)
}
