use std::ops::Range;
use std::time::Duration;

use cpui::{Font, FontKind, Key, Place, Rect, Response, Sizing, TextSelection, Theme, Ui};
use fenlune_editor::Edit;
use unicode_segmentation::UnicodeSegmentation;

use crate::reader::table::Cell;
use crate::reader::{Block, Bullet, LinkTarget, Reader, TextHighlight, highlighted_text, hit};
use crate::style::{
    CODE_SCALE, Palette, code_line_height, hover_tip_hidden, link_tooltip, text_metrics,
};

use super::inline::{self, Projection};
use super::menu::Request;
use super::search::Search;
use super::table::Viewports;
use super::title::FileTitle;
use super::{EditorSettings, Gallery, PAGE_PADDING_X, pictures, selection};

mod bullet;
#[cfg(windows)]
mod hover;
mod menu;
mod scope;
mod table;
mod wrap;

const IMAGE_PADDING: f32 = 4.;

struct Field {
    input: Response,
    caret: Option<Rect>,
    update: Option<WriteBack>,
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
    pub(super) cell: Option<usize>,
    mixed_caret: Option<Rect>,
}

pub(super) fn at_vertical_edge(key: Key, caret: Rect, area: Rect) -> bool {
    match key {
        Key::Up => caret.y <= area.y + 1.,
        // 光标只占字高，输入框还包括最后一行的行距。
        Key::Down => caret.bottom() + caret.h / 2. >= area.bottom(),
        _ => false,
    }
}

impl ActiveParagraph {
    // 段内按可见输入框的字号和折行移动，只有跨越边界时才把按键交给全文。
    pub fn uses_document_keys(&self, ui: &Ui<'_>) -> bool {
        let input = ui.input();
        if !self.input.focused() || !input.preedit.is_empty() || input.keys.is_empty() {
            return false;
        }
        if self.cell.is_some() {
            // 单元格边界由表格命令处理，连发退格也不能越过竖线。
            return input.keys.contains(&Key::SelectAll);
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
            Key::Up | Key::Down => batch || at_vertical_edge(*key, caret, area),
            Key::Left => batch || (collapsed || input.shift) && selection.caret == 0,
            Key::Right => batch || (collapsed || input.shift) && selection.caret == self.len,
            Key::Backspace => batch || collapsed && selection.caret == 0,
            Key::Delete => batch || collapsed && selection.caret == self.len,
            _ => false,
        })
    }

    pub fn reveal_caret(&self, ui: &mut Ui<'_>, list: &Response, index: usize) {
        // 拆分段落后，新输入框第一次布局的位置仍是原点。等测量完成再判断光标是否越界。
        if self.input.rect().h <= 0. {
            return;
        }
        if let Some(selection) = ui.text_selection(&self.input) {
            // 原生光标只有字高，滚动时保留完整行距，避免在窗口底部续写时向上跳动。
            let mut caret = self.mixed_caret.unwrap_or(selection.caret_rect);
            let remaining = self.input.rect().bottom() - caret.y;
            caret.h = caret.h.max(line_metrics(ui).1.min(remaining));
            reveal_line(ui, list, index, self.row_top, caret);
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

// 即时段落的投影使用全文坐标。由编辑器统一换算到当前输入框，段落本身不依赖分段位置。
pub(super) enum WriteBack {
    Select(Range<usize>),
    Replace(Edit),
}

pub(super) struct LivePage {
    pub write_back: Option<WriteBack>,
    pub list: Response,
    pub active: Option<ActiveParagraph>,
    pub selection: Option<Range<usize>>,
    pub request: Option<Request>,
    pub link_hovered: bool,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct Row {
    range: Range<usize>,
    block: Option<RowBlock>,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum RowBlock {
    Parsed(usize),
    Part(Box<Block>),
}

impl Row {
    fn part(part: Block) -> Self {
        Self {
            range: part.range.clone(),
            block: Some(RowBlock::Part(Box::new(part))),
        }
    }

    fn block<'a>(&'a self, reader: &'a Reader) -> Option<&'a Block> {
        match self.block.as_ref()? {
            RowBlock::Parsed(i) => Some(&reader.blocks[*i]),
            RowBlock::Part(block) => Some(block),
        }
    }

    fn content<'a>(&self, preview: Option<&'a Block>, size: f32) -> hit::Content<'a> {
        match preview {
            Some(block) => hit::Content::Preview(block),
            None if self.block.is_some() => hit::Content::Raw(Font::mono(size)),
            None => hit::Content::Raw(crate::style::body_font(size)),
        }
    }

    fn preview(
        &self,
        ui: &mut Ui<'_>,
        block: Option<&Block>,
        source: &str,
        line: f32,
        highlights: &[TextHighlight],
    ) -> Option<Response> {
        let Some(block) = block else {
            let text = &source[self.range.clone()];
            let area = ui.row().w_fill().overflow_hidden().min_h(line);
            let area = if self.block.is_some() {
                area.mono()
            } else {
                area
            };
            let (_, area) = area.children_with_response(|ui| {
                if text.is_empty() {
                    return;
                }
                if !highlights.is_empty() {
                    highlighted_text(ui, source, self.range.clone(), highlights)
                        .w(Sizing::Percent(1.));
                } else {
                    ui.text(text).w(Sizing::Percent(1.));
                }
            });
            return Some(area);
        };
        let bounds = block.show_live(ui, source, highlights);
        if block.is_code()
            || block.editable()
                && block.inline.is_empty()
                && block.formulas().next().is_none()
                && !block.plain_text(source)
        {
            measure_source(ui, source, block);
        }
        bounds
    }
}

// 为块级标记保留编辑高度。折叠的行内标记不参与折行和占位。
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
            ui.text(&source[range]).aria_value("").w_fill();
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

#[cfg(test)]
pub(super) fn assert_rows(rows: &[Row], source: &str, reader: &Reader) {
    let mut expected = Vec::new();
    collect_rows(&mut expected, source, reader);
    assert_eq!(rows.len(), expected.len());
    assert_eq!(rows, expected);
}

// 保留解析器跳过的空行和引用定义，使每个源码位置都有对应行。
fn collect_rows(rows: &mut Vec<Row>, source: &str, reader: &Reader) {
    let mut start = 0;
    if !source.trim().is_empty() {
        for (i, block) in reader.blocks.iter().enumerate() {
            if start < block.range.start {
                push_gap_rows(rows, start, &source[start..block.range.start - 1]);
            }
            // 连续的软换行可能被解析成数兆字节的单个段落。仅原文与显示完全一致时
            // 才按原有换行拆开，复用列表的可见行排版，保留跨行格式的完整语义。
            if block.range.len() >= super::window::THRESHOLD
                && let Some(text) = block.plain_body(source)
                && text.contains('\n')
            {
                push_gap_rows(rows, block.range.start, text);
            } else if let Some([head, tail]) = block.list_parts(source) {
                rows.push(Row::part(head));
                if let Some(parts) = tail.picture_parts(source) {
                    rows.extend(parts.into_iter().map(Row::part));
                } else {
                    rows.push(Row::part(tail));
                }
            } else if let Some(parts) = block.picture_parts(source) {
                rows.extend(parts.into_iter().map(Row::part));
            } else {
                rows.push(Row {
                    range: block.range.clone(),
                    block: Some(RowBlock::Parsed(i)),
                });
            }
            start = block.range.end + 1;
        }
    }
    // 末尾的换行符之后还有一个可输入的空行。
    if start <= source.len() {
        push_gap_rows(rows, start, &source[start..]);
    }
}

// 段内编辑平移后续行和独立排版的片段。末尾空行并入正文时，原来的空行没有排版块，需重建行索引。
pub(super) fn shift_rows(rows: &mut Vec<Row>, inserted: &Range<usize>, removed: usize) {
    if rows.is_empty() {
        return;
    }
    let index = row_at(rows, inserted.start);
    if !matches!(rows[index].block, Some(RowBlock::Parsed(_))) {
        rows.clear();
        return;
    }
    let added = inserted.len();
    if added == removed {
        return;
    }
    let entry = &mut rows[index].range;
    let was_large = entry.len() >= super::window::THRESHOLD;
    entry.end = entry.end - removed + added;
    // 同一段在连续输入中跨过分段阈值时，显示行的数量也可能改变。
    if was_large != (entry.len() >= super::window::THRESHOLD) {
        rows.clear();
        return;
    }
    for row in &mut rows[index + 1..] {
        row.range.start = row.range.start - removed + added;
        row.range.end = row.range.end - removed + added;
        if let Some(RowBlock::Part(part)) = &mut row.block {
            part.shift(removed, added);
        }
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
        if self.moved(point) {
            selection::scroll_drag(ui, list, point.1 - self.clamp(point).1);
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
    picture_edge: Option<usize>,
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
        row.content(self.preview, self.style.font_size)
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
            || !ui.dropped_files().is_empty() && self.area.rect().contains(point.0, point.1)
            || ui.input().pressed
                && (self.area.pressed()
                    || self.field.or(self.bounds).is_some_and(|r| r.pressed())
                    || self.dot.is_some_and(|d| d.area.pressed()))
        {
            return true;
        }
        let Some(d) = drag else { return false };
        if !d.moved(point)
            || d.native
                && self.field.is_some_and(|field| {
                    if self.preview.and_then(Block::table_row).is_some() {
                        field.rect().contains(point.0, point.1)
                    } else {
                        !self.dot.is_some_and(|dot| dot.before(point))
                    }
                })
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
        if let Some(at) = self.picture_edge {
            return at;
        }
        if let Some(dot) = self.dot.filter(|d| d.before(point)) {
            return dot.prefix.marker;
        }
        if let Some(table) = self.preview.and_then(Block::table_row)
            && let Some(grid) = self.bounds
        {
            return ui.with_theme(self.style, |ui| {
                self.cell_offset(ui, source, table, grid.rect(), point, projection)
            });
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
            if let Some(table) = self.preview.and_then(Block::table_row)
                && let Some(grid) = self.bounds
            {
                return table::caret(ui, source, table, grid.rect(), start);
            }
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
        position_input(ui, full, caret, self.style);
        caret
    }
}

// 上下留白分别对应图前和图后，只有与图同高的区域才根据左右位置判断。
fn image_hit(
    ui: &Ui<'_>,
    rect: Rect,
    span: &Range<usize>,
    point: Option<(f32, f32)>,
) -> Option<usize> {
    let (x, y) = point?;
    let bottom = rect.y + rect.h.max(pictures::min_height(ui));
    if !(rect.y - IMAGE_PADDING..bottom + IMAGE_PADDING).contains(&y) {
        return None;
    }
    let before = y < rect.y || y < rect.bottom() && x < rect.x;
    Some(if before { span.start } else { span.end })
}

fn image_caret(
    ui: &mut Ui<'_>,
    rect: Rect,
    span: &Range<usize>,
    at: usize,
    inset: f32,
) -> Option<Rect> {
    let line = line_metrics(ui).0;
    let (left, top) = if at == span.start {
        (-3., 0.)
    } else if at == span.end {
        (rect.w + 2., (rect.h - line).max(0.))
    } else {
        return None;
    };
    if ui.input().preedit.is_empty() {
        let color = ui.theme().accent;
        ui.column()
            .absolute()
            .left(left + inset)
            .top(top + IMAGE_PADDING)
            .size(1.5, line)
            .bg(color);
    }
    Some(Rect::new(rect.x + left, rect.y + top, 1., line))
}

fn watch_link_motion(ui: &mut Ui<'_>) {
    #[cfg(windows)]
    if hover::watch(ui) {
        return;
    }
    // 没有原生窗口消息时，仅在含链接的段落内定时检查鼠标位置。
    ui.request_repaint_after(Duration::from_millis(32));
}

fn show_link_hint(ui: &mut Ui<'_>, link: LinkTarget<'_>, anchor: Rect) {
    let now = ui.elapsed();
    let since = ui.local("link-hover", || now);
    if hover_tip_hidden(ui, link.start) {
        return;
    }
    let wait = Duration::from_millis(100).saturating_sub(now - since);
    if wait.is_zero() {
        link_tooltip(ui, anchor, link.address);
    } else {
        ui.request_repaint_after(wait);
    }
}

fn position_input(ui: &mut Ui<'_>, full: &Response, caret: Rect, style: Theme) {
    let rect = full.rect();
    ui.set_ime_caret(
        full,
        Rect::new(caret.x - rect.x, caret.y - rect.y, 1., caret.h),
    );
    preedit(ui, caret, style);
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
    text_metrics(ui, ui.theme().font_size)
}

pub(super) struct Paragraph<'a> {
    source: &'a str,
    reader: &'a Reader,
    rows: &'a [Row],
    pub index: usize,
    cell: Option<&'a Cell>,
    column: Option<usize>,
    selection: TextSelection,
    search: &'a Search,
    settings: EditorSettings,
    body_font: FontKind,
}

impl<'a> Paragraph<'a> {
    pub fn from_selection(
        source: &'a str,
        reader: &'a Reader,
        rows: &'a mut Vec<Row>,
        selection: TextSelection,
        search: &'a Search,
        settings: EditorSettings,
        body_font: FontKind,
    ) -> Option<Self> {
        if rows.is_empty() {
            collect_rows(rows, source, reader);
        }
        let index = row_at(rows, selection.caret);
        let table = rows.get(index)?.block(reader).and_then(Block::table_row);
        let column = table.and_then(|row| row.column_at(&selection.range()));
        let cell = table.zip(column).map(|(t, i)| &t.cells[i]);
        source.get(selection.range())?;
        Some(Self {
            source,
            reader,
            rows,
            index,
            column,
            cell,
            selection,
            search,
            settings,
            body_font,
        })
    }

    pub fn show(
        &self,
        ui: &mut Ui<'_>,
        full: &Response,
        previous: Option<ActiveParagraph>,
        drag: &mut Option<Drag>,
        title: &mut FileTitle,
        gallery: &mut Gallery<'_>,
    ) -> LivePage {
        let mut write_back = None;
        let mut active = None;
        let mut target = None;
        let mut ime_line = None;
        let mut toggle = None;
        let mut link_hovered = false;
        let mut follow = None;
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
        let block = row.block(self.reader);
        let table = block.and_then(Block::table_row);
        let column = self.column;
        let cell = self.cell;
        let raw_table = table.is_some()
            && cell.is_none()
            && (self.search.current().as_ref() == Some(&selected)
                || selected.is_empty()
                    && selected.start > row.range.start
                    && selected.end < row.range.end);
        let prose = block.filter(|_| table.is_none());
        let inline = prose.map_or(&[][..], |b| b.inline.as_slice());
        let range = match cell {
            Some(cell) => cell.editing_range(&selected),
            None => block.map_or_else(|| row.range.clone(), Block::content_range),
        };
        // 被折叠的列表前缀也属于文稿。局部框无法表达的选区交给全文处理。
        let before_marker = selected.is_empty()
            && block
                .and_then(|b| b.bullet)
                .is_some_and(|b| b.marker == selected.start);
        // 整张图片沿用全文选区，复制和删除作用于完整引用，段落只在编辑标记时展开。
        let selected_picture = block.is_some_and(|b| b.pictures.iter().any(|p| p.span == selected));
        // 整图选区已有外框。按下鼠标准备拖选时也要保持图片折叠，避免松开前多出一行说明。
        let across = before_marker
            || table.is_some() && cell.is_none() && !raw_table
            || !selected_picture
                && !selected.is_empty()
                && (selected.start < range.start
                    || selected.end > range.end
                    || drag.is_some_and(|d| !d.native && d.row == self.index));
        let document_selection = across || selected_picture;
        if !document_selection && selected.start < range.start {
            write_back = Some(WriteBack::Select(range.start..range.start));
        }
        let shown = if previous.is_some_and(|p| p.input.focused())
            && inline::selects_text(ui, inline, &selected)
        {
            0..0
        } else {
            revealed.0..revealed.1
        };
        let projection = match cell {
            Some(cell) => Projection::cell(self.source, range, cell, shown),
            None => Projection::new(self.source, range, block, shown),
        };
        let colors = Palette::get(ui);
        let mut theme = ui.theme();
        theme.selection =
            if self.search.focused && self.search.current().as_ref() == Some(&selected) {
                colors.find_current
            } else if self.search.focused && self.search.locked_selection() == Some(&selected) {
                // 查找框没有命中时，原选区已经由整行底色表示。
                theme.selection.alpha(0.)
            } else {
                super::selection_tint(theme)
            };
        let base = theme.font_size / theme.text_scale;
        // 与 CPUI 无边框多行输入框使用相同的首行高度和行距。
        let (line, advance) = line_metrics(ui);
        let pad = (advance - line) / 2.;
        let limit = self.settings.layout.width.limit(ui);
        let gap = self
            .settings
            .layout
            .spacing
            .live_gap(theme.font_size, line, advance);
        let mut tables = Viewports::default();
        let locked = self.search.locked_lines(self.source);
        let list = ui
            .list(self.rows.len())
            .estimated_row_height(advance)
            .h_fill()
            .show(|ui, index| {
                let row = &self.rows[index];
                let block = row.block(self.reader);
                let mut style = match block {
                    Some(b) if b.is_html() && index == self.index && !document_selection => theme,
                    Some(b) => theme.with_font_size(b.live_size(base)),
                    None => theme,
                };
                let top = if index == 0 { 28. } else { 0. };
                let bullet = block.and_then(|b| b.bullet);
                let highlight = (across
                    && style.selection.a > 0.
                    && selected.start <= row.range.end
                    && selected.end > row.range.start)
                    .then_some(&selected);
                let grid = block
                    .and_then(Block::table_row)
                    .filter(|_| index != self.index || !raw_table);
                let scope = locked
                    .as_ref()
                    .filter(|lines| lines.start <= row.range.end && lines.end > row.range.start);
                let band = scope.map(|_| ui.local("search-band", scope::Band::default));
                if scope.is_some() {
                    // 表格单元格和代码块有各自的底色，保留边框并让查找范围从下面透出。
                    if grid.is_some() {
                        style.background = colors.mist;
                        style.muted = colors.mist.mix(colors.ink, 0.04);
                    } else {
                        style.muted = style.muted.alpha(0.35);
                    }
                }
                let preview = block.filter(|b| {
                    if b.table_row().is_some() {
                        grid.is_some()
                    } else {
                        b.editable() || highlight.is_none()
                    }
                });
                let last = previous
                    .filter(|p| {
                        p.start == row.range.start
                            && p.bullet.is_some() == bullet.is_some()
                            && p.cell == column
                    })
                    .map(|p| p.input);
                let mut table_caret = None;
                let mut content = |ui: &mut Ui<'_>| {
                    let (line, advance) = line_metrics(ui);
                    let code_pad = ui.theme().font_size / CODE_SCALE;
                    let mut body = ui.stack().w_fill().max_w(limit);
                    if let Some(grid) = grid {
                        let editing = column.filter(|_| index == self.index && !document_selection);
                        return body.children(|ui| {
                            let edge = index == self.index
                                && document_selection
                                && selected.is_empty()
                                && full.focused();
                            let focus = if edge {
                                Some(if selected.start == row.range.start {
                                    0
                                } else {
                                    grid.cells.len() - 1
                                })
                            } else {
                                editing
                            };
                            let result = tables.show(ui, index, grid, focus, |ui| {
                                self.table_row(ui, grid, highlight, editing, |ui| {
                                    ui.column().w_fill().children(|ui| {
                                        let field = ui
                                            .stack()
                                            .w_fill()
                                            .children(|ui| self.input(ui, last, &projection));
                                        projection.formula_preview(ui);
                                        field
                                    })
                                })
                            });
                            // 在表格后绘制光标，按下鼠标失焦时不改变表格的控件标识。
                            if edge {
                                table_caret = table::edge_caret(ui, &row.range, selected.start);
                            }
                            result
                        });
                    }
                    if preview.is_none() && block.is_some_and(Block::is_code) {
                        body = body.px(code_pad).bg_muted().rounded(6);
                    }
                    if index == self.index && !document_selection {
                        let input = body.children(|ui| self.edit(ui, block, last, &projection));
                        (Some(input), None)
                    } else {
                        let hits = self.search.highlights(row.range.clone(), colors);
                        let highlights =
                            TextHighlight::with_selection(hits, highlight, style.selection);
                        let bounds = body
                            .pb(if preview.is_some_and(Block::is_code) {
                                0.
                            } else {
                                advance - line
                            })
                            .children(|ui| {
                                row.preview(ui, preview, self.source, line, &highlights)
                            });
                        (None, bounds)
                    }
                };
                let mut dot = None;
                let show = |ui: &mut Ui<'_>| {
                    // 列表标记和缩进只创建一次，文本测量、预览与输入框共享剩余宽度。
                    if let (Some(b), Some(prefix)) = (block, bullet) {
                        let marker = |ui: &mut Ui<'_>, label: &str| {
                            // 增减行时同一行号可能换了任务，不能沿用上一项的勾选动画。
                            dot = Some(ui.key(("marker", self.rows.len()), |ui| {
                                let hit = self
                                    .search
                                    .highlights(prefix.marker..prefix.content, colors)
                                    .next()
                                    .map(|hit| hit.color);
                                bullet::Dot::show(ui, prefix, label, &selected, full, hit)
                            }));
                        };
                        ui.stack()
                            .w_fill()
                            .max_w(limit)
                            .children(|ui| b.frame(ui, marker, content))
                    } else {
                        content(ui)
                    }
                };
                // 外层接住行距和页边距的点击，输入框内的点击和拖选仍由原生控件处理。
                let mut picture_edge = None;
                let mut picture_caret = None;
                let spacing = if block
                    .is_some_and(|b| b.is_heading() || b.is_code() || b.table_row().is_some())
                {
                    0.
                } else {
                    gap
                };
                let show = |ui: &mut Ui<'_>| {
                    let result = ui.with_theme(style, show);
                    if let Some(selected) = highlight
                        && grid.is_none()
                        && let Some(bounds) = result.1
                    {
                        let text = selection::Preview {
                            source: self.source,
                            range: row.range.clone(),
                            content: row.content(preview, style.font_size),
                            bounds: bounds.rect(),
                            spacing,
                        };
                        ui.with_theme(style, |ui| text.connect(ui, selected));
                    }
                    result
                };
                let mut body = None;
                let ((field, bounds), area) = ui
                    .column()
                    .w_fill()
                    .items_center()
                    .px(PAGE_PADDING_X)
                    .pt(top)
                    .mb(spacing.min(0.))
                    .children_with_response(|ui| {
                        if index == 0 {
                            if self.settings.show_file_title {
                                title.show(ui, limit);
                            }
                            ui.column().h(pad);
                        }
                        ui.column()
                            .w_fill()
                            .max_w(limit)
                            .pb(spacing.max(0.))
                            .children(|ui| {
                                if let Some(band) = band {
                                    body = Some(band.paint(ui, colors.mist));
                                }
                                let Some(block) = block.filter(|block| !block.pictures.is_empty())
                                else {
                                    return show(ui);
                                };
                                // 标记内有光标时显示原生编辑框。只有图片的段落收起时不再占一行说明文字。
                                let editing = |picture: &crate::reader::Picture| {
                                    index == self.index
                                        && !document_selection
                                        && selected.start < picture.span.end
                                        && selected.end > picture.span.start
                                };
                                let raw_html = block.is_html()
                                    && index == self.index
                                    && !document_selection
                                    && selected.start < block.range.end
                                    && selected.end > block.range.start;
                                let collapsed = block.images_only(self.source)
                                    && !raw_html
                                    && !block.pictures.iter().any(editing)
                                    && highlight.is_none();
                                let result = if collapsed {
                                    // 首行还包含文稿标题下的留白，不能用隐藏的图片说明测算光标。
                                    picture_edge = if block.is_html() {
                                        Some(block.range.start)
                                    } else {
                                        block.pictures.first().map(|p| p.span.start)
                                    };
                                    (None, None)
                                } else {
                                    show(ui)
                                };
                                let count = if block.picture_row() {
                                    block.pictures.len()
                                } else {
                                    1
                                };
                                for group in block.pictures.chunks(count) {
                                    let picture = &group[0];
                                    ui.column()
                                        .w_fill()
                                        .max_w(limit)
                                        .py(IMAGE_PADDING)
                                        .children(|ui| {
                                            let rect = gallery.show(ui, group);
                                            let edge = if block.is_html() && collapsed {
                                                &block.range
                                            } else {
                                                &picture.span
                                            };
                                            if let Some(at) = image_hit(ui, rect, edge, pointer) {
                                                picture_edge = Some(at);
                                            }
                                            if collapsed
                                                && index == self.index
                                                && full.focused()
                                                && selected.is_empty()
                                                && picture_caret.is_none()
                                            {
                                                let inset =
                                                    picture.html.as_ref().map_or(0., |image| {
                                                        hit::line_inset(
                                                            image.align,
                                                            ui.available_width(),
                                                            rect.w,
                                                        )
                                                    });
                                                picture_caret = image_caret(
                                                    ui,
                                                    rect,
                                                    edge,
                                                    selected.start,
                                                    inset,
                                                );
                                            }
                                        });
                                }
                                result
                            })
                    });
                let field = field.map(
                    |Field {
                         input,
                         caret,
                         update,
                     }| {
                        if update.is_some() {
                            write_back = update;
                        }
                        active = Some(ActiveParagraph {
                            start: row.range.start,
                            bullet,
                            cell: column,
                            mixed_caret: caret,
                            input,
                            positioning: last.is_none_or(|last| {
                                last.rect().w != input.rect().w || last.rect().h != input.rect().h
                            }) || input.focused() && !ui.input().keys.is_empty()
                                || (input.focused() || self.search.focused)
                                    && previous.is_some_and(|p| p.revealed != revealed),
                            row_top: area.rect().y,
                            len: projection.text.len(),
                            revealed,
                        });
                        input
                    },
                );
                if let Some(edit) = dot.and_then(|d| d.toggle(self.selection))
                    && ui.input().preedit.is_empty()
                {
                    toggle = Some(Request::Replace(edit));
                }
                let layout = RowLayout {
                    index,
                    style,
                    area,
                    field,
                    bounds,
                    dot,
                    picture_edge,
                    preview,
                };
                if let Some(lines) = scope
                    && grid.is_none()
                    && let Some(body) = body
                {
                    layout.position_band(ui, self.source, row, &projection, body, lines);
                }
                if let Some(point) = pointer
                    && let Some(surface) = bounds.or(field).filter(|r| r.hovered() || r.clicked())
                    && let Some(block) = block.filter(|b| b.has_links())
                    && !gallery.captured
                    && ui.input().preedit.is_empty()
                    && let Some((link, anchor)) = ui.with_theme(style, |ui| {
                        if surface.hovered() && !ui.input().down {
                            watch_link_motion(ui);
                        }
                        let advance = layout.advance(ui);
                        if let Some(table) = grid {
                            return layout.cell_link(
                                ui,
                                self.source,
                                table,
                                surface.rect(),
                                point,
                                &projection,
                            );
                        }
                        if field.is_some() {
                            projection.link_at(block, ui, surface.rect(), point, advance)
                        } else {
                            let hit = hit::character_at(
                                ui,
                                self.source,
                                row.range.clone(),
                                layout.content(row),
                                surface.rect(),
                                point,
                                advance,
                            )?;
                            let link = block.link_at(hit.offset)?;
                            Some((link, hit.link_anchor(link.start)))
                        }
                    })
                {
                    show_link_hint(ui, link, anchor);
                    link_hovered = ui.input().command;
                    if link_hovered && (field.is_some_and(|r| r.clicked()) || layout.clicked()) {
                        follow = Some(Request::OpenLink(link.address.to_owned()));
                    }
                }
                for surface in field
                    .into_iter()
                    .chain(bounds)
                    .chain(dot.map(|d| d.area))
                    .chain([area])
                {
                    menu.track(surface, || {
                        Some(layout.offset_at(ui, self.source, row, ui.pointer()?, &projection))
                    });
                }
                if let Some(caret) = picture_caret.or(table_caret) {
                    position_input(ui, full, caret, style);
                    ime_line = Some((index, area.rect().y, caret));
                } else if document_selection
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
        tables.align(ui);
        if full.focused() && active.is_none() && !ui.input().preedit.is_empty() {
            if let Some((index, top, caret)) = ime_line {
                reveal_line(ui, &list, index, top, caret);
            } else {
                ui.scroll_to_row(&list, row_at(self.rows, selected.start));
            }
        }
        menu.track(list, || Some(self.source.len()));
        if gallery.captured {
            *drag = None;
            return LivePage {
                write_back,
                list,
                active,
                selection: None,
                request: gallery.request.take(),
                link_hovered: false,
            };
        }
        let dropped = if !ui.dropped_files().is_empty() && list.hovered() {
            let at = target.as_ref().zip(ui.pointer()).map_or(
                self.selection.caret,
                |(layout, point)| {
                    layout.offset_at(
                        ui,
                        self.source,
                        &self.rows[layout.index],
                        point,
                        &projection,
                    )
                },
            );
            pictures::dropped(ui, at).map(Request::Image)
        } else {
            None
        };
        let request = dropped
            .or(toggle)
            .or(follow)
            .or_else(|| menu.show(ui, self, &projection));
        let selection = if request.is_none() {
            self.pointer_selection(ui, &list, drag, target, &projection)
        } else {
            None
        };
        LivePage {
            write_back,
            list,
            active,
            selection,
            request,
            link_hovered,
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
                native: !projection.uses_body_layout(self.body_font)
                    && layout.field.is_some_and(|r| r.pressed()),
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
                && let Some(b) = layout.preview.filter(|b| b.table_row().is_none())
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
        previous: Option<Response>,
        projection: &Projection<'_>,
    ) -> Field {
        if let Some(block) = block
            .filter(|b| !b.is_html() && !b.plain_text(self.source) && b.formulas().next().is_none())
        {
            let (line, advance) = line_metrics(ui);
            ui.column()
                .w_fill()
                .pb(if block.is_code() { 0. } else { advance - line })
                .opacity(0.)
                .children(|ui| block.measure_live(ui, self.source));
        }
        let margin = block.map_or(0., Block::source_top);
        let code_pad = ui.theme().font_size / CODE_SCALE;
        ui.key("paragraph", |ui| {
            ui.column().w_fill().children(|ui| {
                let mut body = ui.stack().w_fill().mt(margin);
                if block.is_some_and(|b| b.is_code() || b.is_html()) {
                    body = body.px(code_pad).bg_muted().rounded(6);
                }
                let field = body.children(|ui| self.input(ui, previous, projection));
                projection.formula_preview(ui);
                if let Some(block) = block.filter(|b| b.is_html() && b.pictures.is_empty()) {
                    let theme = ui.theme();
                    let size = block.live_size(theme.font_size / theme.text_scale);
                    ui.with_theme(theme.with_font_size(size), |ui| {
                        block.show_live(ui, self.source, &[]);
                    });
                }
                field
            })
        })
    }

    fn input(
        &self,
        ui: &mut Ui<'_>,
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
        let mut field = self.draw_input(ui, previous, projection, &expected, &mut value);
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
                if self.cell.is_some() {
                    edit = super::table::cell_edit(self.source, self.reader, edit);
                } else if self.settings.auto_pair && !local.pasted() && !ui.input().text.is_empty()
                {
                    super::commands::complete_fence(&mut edit, self.source, self.reader);
                }
                field.update = Some(WriteBack::Replace(edit));
            } else if ui.input().pressed
                && !ui.input().shift
                && (local.pressed() || local.clicked())
                && cursor.anchor != cursor.caret
            {
                let range = self
                    .multi_click_selection(cursor.range(), projection)
                    .unwrap_or_else(|| projection.source_selection(cursor.anchor, cursor.caret));
                field.update = Some(WriteBack::Select(range));
            } else if projection.uses_body_layout(self.body_font)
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
                    field.update = Some(WriteBack::Select(anchor..pos));
                }
            } else if cursor.anchor == cursor.caret
                && (local.clicked() || local.pressed() && ui.input().pressed)
            {
                let pos = projection.text_edge(cursor.caret);
                if (self.selection.anchor, self.selection.caret) != (pos, pos) {
                    field.update = Some(WriteBack::Select(pos..pos));
                }
            } else if (cursor.anchor, cursor.caret) != (expected.start, expected.end) {
                field.update = Some(WriteBack::Select(
                    projection.source_selection(cursor.anchor, cursor.caret),
                ));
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
        let edge = wrap::line_end(ui, previous, projection, expected, self.body_font);
        let source = self.rows[self.index]
            .block(self.reader)
            .filter(|_| ui.input().preedit.is_empty())
            .and_then(|block| block.highlighted_source(self.source));
        let row = &self.rows[self.index];
        let area = self.cell.map_or_else(
            || row.range.clone(),
            |cell| cell.editing_range(&self.selection.range()),
        );
        let hits = self
            .search
            .highlights(area, Palette::get(ui))
            .filter_map(|hit| projection.highlight(hit));
        let composed = projection.uses_body_layout(self.body_font);
        let preedit = (composed
            && previous.is_some_and(|field| field.focused())
            && !ui.input().preedit.is_empty())
        .then(|| ui.input().preedit.clone());
        // 原生输入框自行叠加选区。混排段落在自绘层合并选区和查找命中。
        let selected =
            composed.then(|| expected.start.min(expected.end)..expected.start.max(expected.end));
        let visible_selection = selected.as_ref().filter(|_| preedit.is_none());
        let highlights =
            TextHighlight::with_selection(hits, visible_selection, ui.theme().selection);
        let body = selected.as_ref().map(|range| match &preedit {
            Some(text) => projection.preedit_layout(ui, &highlights, range, text),
            None => projection.layout(ui, &highlights),
        });
        let height = match &body {
            Some(layout) => Some(layout.height() + advance - line),
            None => previous
                .and_then(|field| ui.scroll_metrics(&field))
                .map(|metrics| metrics.extent.max(advance)),
        };
        let mut theme = ui.theme();
        if body.is_some() || source.is_some() {
            theme.foreground = theme.foreground.alpha(0.);
        }
        if body.is_some() || edge.is_some() {
            theme.accent = theme.accent.alpha(0.);
        }
        // 仅隐藏控件自身的文字和选区。整个控件透明会使它退出键盘焦点顺序。
        if body.is_some() {
            theme.selection = theme.selection.alpha(0.);
        }
        let native = if body.is_some() { &[][..] } else { &highlights };
        let input = ui
            .column()
            .w_fill()
            .children(|ui| ui.with_theme(theme, |ui| self.textarea(ui, height, value, native)));
        let mut caret = edge;
        if let Some(layout) = body {
            layout.overlay(ui);
            if let Some(range) = visible_selection.filter(|s| !s.is_empty()) {
                selection::gaps(ui, &layout.selected_rows(range));
            }
            if input.focused() && caret.is_none() {
                let mut pos = expected.end;
                if let Some(text) = &preedit {
                    // 候选框锚定替换起点，输入光标跟随拼音串内的转换位置。
                    pos = expected.start.min(expected.end);
                    let offset = ui
                        .input()
                        .preedit_cursor
                        .map(|(_, end)| end)
                        .filter(|&end| text.is_char_boundary(end))
                        .unwrap_or(text.len());
                    wrap::draw_caret(ui, layout.cursor(ui.font_system(), pos + offset).0);
                }
                caret = Some(layout.cursor(ui.font_system(), pos).0);
            }
        } else {
            let font =
                if row.block(self.reader).is_some_and(|b| !b.editable()) && self.cell.is_none() {
                    Font::mono(theme.font_size)
                } else {
                    Font::ui(theme.font_size)
                };
            selection::input(ui, &input, value, font);
            if let Some(code) = source {
                code.overlay(ui, advance);
            }
        }
        let caret = caret.map(|rect| {
            ui.set_ime_caret(&input, rect);
            if preedit.is_none() {
                wrap::draw_caret(ui, rect);
            }
            let area = input.rect();
            Rect::new(area.x + rect.x, area.y + rect.y, rect.w, rect.h)
        });
        Field {
            input,
            caret,
            update: None,
        }
    }

    // CPUI 在按下时完成多击选词或选段。只校正标记显隐造成的偏移。
    fn multi_click_selection(
        &self,
        local: Range<usize>,
        projection: &Projection<'_>,
    ) -> Option<Range<usize>> {
        let block = self.rows[self.index].block(self.reader)?;
        if let Some(cell) = self.cell {
            return (local == (0..projection.text.len()))
                .then(|| cell.editing_range(&self.selection.range()));
        }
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
        highlights: &[TextHighlight],
    ) -> Response {
        // 末行也占完整行距，段落随内容展开，整篇只由列表滚动。
        let mut field = ui
            .textarea(value)
            .aria_label("当前段落")
            .unframed()
            .multiline(1);
        let block = self.rows[self.index].block(self.reader);
        if let Some(row) = block.and_then(Block::table_row)
            && let Some(column) = self.column
        {
            field = field
                .aria_label("当前单元格")
                .aria_description(format_args!(
                    "第 {} 行，第 {} 列",
                    row.index + 1,
                    column + 1
                ));
        } else if block.is_some_and(|block| !block.editable()) {
            field = field.mono();
        }
        for hit in highlights {
            field = field.highlight(hit.range.clone(), hit.color);
        }
        let field = match height {
            Some(height) => field.h(height),
            None => field.max_rows(u32::MAX),
        };
        field.response()
    }
}

fn row_at(rows: &[Row], offset: usize) -> usize {
    rows.partition_point(|row| row.range.start <= offset)
        .saturating_sub(1)
}
