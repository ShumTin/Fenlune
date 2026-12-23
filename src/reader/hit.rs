use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

use cpui::{Align, Font, FontSystem, Rect, TextDirection, Ui};
use icu_segmenter::{LineSegmenter, options::LineBreakOptions};
use unicode_segmentation::UnicodeSegmentation;

use crate::style::code_size;

use super::{Block, Body, Style, mixed, table::Cell};

// 代码预览隐藏围栏，活动段和跨段选择则保留原文，但三者使用同一等宽字体。
#[derive(Clone, Copy)]
pub(crate) enum Content<'a> {
    Preview(&'a Block),
    Cell(&'a Cell, Align),
    Raw(Font),
    Inline(&'a [Range<usize>]),
}

impl<'a> Content<'a> {
    // 预览中的原文用富文本控件排版。即使字形是等宽字体，行框仍按界面字体测量。
    pub(crate) fn preview_metrics(self, ui: &Ui<'_>) -> (f32, f32) {
        let size = ui.theme().font_size;
        match self {
            Self::Raw(_) => crate::style::metrics(ui, Font::ui(size)),
            _ => crate::style::text_metrics(ui, size),
        }
    }

    fn formula_layout(self, ui: &Ui<'_>, width: f32, advance: f32) -> Option<mixed::Layout<'a>> {
        let (heading, runs, align) = match self {
            Self::Preview(
                block @ Block {
                    body: Body::Prose(heading, runs),
                    ..
                },
            ) => (*heading, runs, block.align()),
            Self::Cell(cell, align) => (None, &cell.runs, align),
            _ => return None,
        };
        if !runs.iter().any(|run| run.math().is_some()) {
            return None;
        }
        let parts: Vec<_> = runs
            .iter()
            .filter(|r| r.visible())
            .map(|r| r.fragment(ui, heading))
            .collect();
        Some(mixed::Layout::formulas(ui, &parts, width, advance, align))
    }
}

// 选区可能把同一段代码切成几个样式片段，只有整段的首尾需要留白。
pub(crate) fn push_code(ranges: &mut Vec<Range<usize>>, range: Range<usize>) {
    if let Some(last) = ranges.last_mut()
        && last.end == range.start
    {
        last.end = range.end;
    } else if !range.is_empty() {
        ranges.push(range);
    }
}

struct Span {
    visible: Range<usize>,
    source: Range<usize>,
    origin: Option<usize>,
}

impl Span {
    fn source_offset(&self, at: usize) -> usize {
        match self.origin {
            Some(origin) => origin + (at - self.visible.start),
            None if at == self.visible.start => self.source.start,
            None => self.source.end,
        }
    }

    fn visible_offset(&self, at: usize) -> usize {
        match self.origin {
            Some(origin) => self.visible.start + at.saturating_sub(origin).min(self.visible.len()),
            None if at <= self.source.start => self.visible.start,
            None => self.visible.end,
        }
    }
}

// 点击和输入法共用当前段的折行与双向位置映射。字宽与原生输入框一致。
struct Paragraph<'a> {
    fonts: &'a FontSystem,
    font: Font,
    text: Cow<'a, str>,
    spans: Vec<Span>,
    code: Cow<'a, [Range<usize>]>,
}

impl<'a> Paragraph<'a> {
    fn new(ui: &'a Ui<'_>, source: &'a str, range: Range<usize>, content: Content<'a>) -> Self {
        let size = ui.theme().font_size;
        let mut code: Cow<'_, [Range<usize>]> = Cow::Borrowed(&[]);
        let (preview, font) = match content {
            Content::Raw(font) => (None, font),
            Content::Inline(ranges) => {
                code = Cow::Borrowed(ranges);
                (None, crate::style::body_font(size))
            }
            Content::Cell(..) => (None, crate::style::body_font(size)),
            Content::Preview(block) if block.editable() || block.is_html() => {
                (Some(block), crate::style::body_font(size))
            }
            Content::Preview(block) => (Some(block), Font::mono(size)),
        };
        let mut spans = Vec::new();
        let text = match (content, preview.map(|b| &b.body)) {
            // 代码预览不含围栏和语言名，按解析器给出的正文范围映射到文件。
            (_, Some(Body::Code(code))) => {
                let text = &code.text;
                spans.extend(code.spans.iter().map(|part| {
                    Span {
                        visible: part.visible.clone(),
                        source: part.source.clone(),
                        origin: (source.get(part.source.clone()) == text.get(part.visible.clone()))
                            .then_some(part.source.start),
                    }
                }));
                Cow::Borrowed(text.strip_suffix('\n').unwrap_or(text))
            }
            (_, Some(Body::Prose(_, runs))) | (Content::Cell(Cell { runs, .. }, _), _) => {
                let mut text = String::new();
                for run in runs.iter().filter(|r| r.visible()) {
                    let start = text.len();
                    text.push_str(&run.text);
                    if run.style == Style::Code {
                        push_code(code.to_mut(), start..text.len());
                    }
                    spans.push(Span {
                        visible: start..text.len(),
                        source: run.span.clone(),
                        origin: if run.math().is_some() {
                            Some(run.span.start)
                        } else {
                            run.origin(source)
                        },
                    });
                }
                Cow::Owned(text)
            }
            _ => {
                let text = &source[range.clone()];
                spans.push(Span {
                    visible: 0..text.len(),
                    origin: Some(range.start),
                    source: range,
                });
                Cow::Borrowed(text)
            }
        };
        Self {
            fonts: ui.font_system(),
            font,
            text,
            spans,
            code,
        }
    }

    fn inset(&self, content: Content<'_>, width: f32, line: &Range<usize>) -> f32 {
        match content {
            Content::Cell(_, align) => line_inset(align, width, self.width(line.clone())),
            Content::Preview(block) if block.is_html() => {
                line_inset(block.align(), width, self.width(line.clone()))
            }
            _ => 0.,
        }
    }

    // 折行、点击和插入点按相同的可见范围切换字体，制表位从整行起点计算。
    fn pieces(&self, mut range: Range<usize>) -> impl Iterator<Item = Piece> + '_ {
        let mut i = self.code.partition_point(|r| r.end <= range.start);
        let mut x = 0.;
        std::iter::from_fn(move || {
            if range.is_empty() {
                return None;
            }
            let start = range.start;
            let mut end = range.end;
            let next = self.code.get(i);
            let code = next.filter(|r| r.start <= start);
            let outer = x;
            let font = if let Some(run) = code {
                end = end.min(run.end);
                let size = code_size(self.font.size);
                if start == run.start {
                    x += size * 0.4;
                }
                Font::mono(size)
            } else {
                if let Some(run) = next {
                    end = end.min(run.start);
                }
                self.font
            };
            let left = x;
            if self.text.as_bytes()[start] == b'\t' {
                end = start + 1;
                let digit = self.fonts.measure(self.font, "0");
                x = cpui_render::tab_stop(x, digit);
            } else {
                if let Some(tab) = self.text[start..end].find('\t') {
                    end = start + tab;
                }
                x += self.fonts.measure(font, &self.text[start..end]);
            }
            let right = x;
            if code.is_some_and(|r| r.end == end) {
                x += font.size * 0.4;
            }
            range.start = end;
            while self.code.get(i).is_some_and(|r| r.end <= end) {
                i += 1;
            }
            Some(Piece {
                bytes: start..end,
                font,
                left,
                right,
                background: code.map(|_| outer..x),
            })
        })
    }

    fn width(&self, bytes: Range<usize>) -> f32 {
        if self.code.is_empty() {
            return self.fonts.measure(self.font, &self.text[bytes]);
        }
        self.pieces(bytes).last().map_or(0., |part| part.end())
    }

    fn index_at(&self, line: Range<usize>, x: f32) -> usize {
        if self.code.is_empty() {
            let text = &self.text[line.clone()];
            return line.start
                + self
                    .fonts
                    .index_at(self.font, text, TextDirection::of(text), x);
        }
        for part in self.pieces(line.clone()) {
            if x < part.left {
                return part.bytes.start;
            }
            if x < part.right {
                let text = &self.text[part.bytes.clone()];
                let index = if text == "\t" {
                    usize::from(x > (part.left + part.right) / 2.)
                } else {
                    self.fonts
                        .index_at(part.font, text, TextDirection::of(text), x - part.left)
                };
                return part.bytes.start + index;
            }
        }
        line.end
    }

    fn caret_x(&self, line: Range<usize>, pos: usize) -> f32 {
        if self.code.is_empty() {
            let index = pos - line.start;
            let text = &self.text[line];
            return self
                .fonts
                .caret_x(self.font, text, TextDirection::of(text), index);
        }
        let end = line.end;
        for part in self.pieces(line) {
            // 与反引号交界时，插入点贴着代码文字，留白中没有额外的光标位置。
            if pos < part.bytes.end
                || (pos == part.bytes.end && (part.background.is_some() || pos == end))
            {
                let index = pos - part.bytes.start;
                let text = &self.text[part.bytes];
                if text == "\t" {
                    return if index == 0 { part.left } else { part.right };
                }
                return part.left
                    + self
                        .fonts
                        .caret_x(part.font, text, TextDirection::of(text), index);
            }
        }
        0.
    }

    // 命中行号或文字位置后停止断行。软折行边缘归到下行开头。
    fn line(
        &self,
        width: f32,
        mut found: impl FnMut(usize, usize) -> bool,
    ) -> (usize, Range<usize>) {
        // CPUI 的富文本在断行时允许半个逻辑像素的取整差。
        let width = if self.code.is_empty() {
            width
        } else {
            width + 0.5
        };
        let breaks = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        let mut base = 0;
        let mut row = 0;
        for paragraph in self.text.split('\n') {
            let tabbed = paragraph.contains('\t');
            let mut start = base;
            let mut unit = base;
            let mut used = 0.;
            for end in breaks.segment_str(paragraph).skip(1) {
                let end = base + end;
                let trimmed = self.text[unit..end].trim_end_matches([' ', '\t']);
                let ink = self.width(unit..unit + trimmed.len());
                // 制表位相对于当前显示行的起点，逐词测宽会累积误差。
                let extent = if tabbed {
                    self.width(start..unit + trimmed.len())
                } else {
                    used + ink
                };
                if used > 0. && ink > 0. && extent > width {
                    if found(row, unit) {
                        return (row, start..unit);
                    }
                    row += 1;
                    start = unit;
                    used = 0.;
                }
                if ink > width {
                    for (offset, cluster) in trimmed.grapheme_indices(true) {
                        let pos = unit + offset;
                        let advance = self.width(pos..pos + cluster.len());
                        if used > 0. && used + advance > width {
                            if found(row, pos) {
                                return (row, start..pos);
                            }
                            row += 1;
                            start = pos;
                            used = 0.;
                        }
                        used += advance;
                    }
                    used += self.width(unit + trimmed.len()..end);
                } else {
                    used += if trimmed.len() == end - unit {
                        ink
                    } else {
                        self.width(unit..end)
                    };
                }
                unit = end;
            }
            let end = base + paragraph.len();
            if end == self.text.len() || found(row, end + 1) {
                return (row, start..end);
            }
            base = end + 1;
            row += 1;
        }
        (row, self.text.len()..self.text.len())
    }

    fn source_at(&self, pos: usize) -> Option<usize> {
        self.spans
            .iter()
            .find(|s| s.visible.end >= pos)
            .map(|s| s.source_offset(pos))
    }

    fn visible_at(&self, offset: usize) -> usize {
        self.spans
            .iter()
            .find(|s| s.source.end >= offset)
            .map_or(self.text.len(), |s| s.visible_offset(offset))
    }

    fn cursor(&self, pos: usize, width: f32, advance: f32) -> (Rect, Range<usize>) {
        let (row, line) = self.line(width, |_, end| end > pos);
        let x = self.caret_x(line.clone(), pos.min(line.end));
        (Rect::new(x, row as f32 * advance, 1., advance), line)
    }
}

pub(super) struct Piece {
    pub(super) bytes: Range<usize>,
    pub(super) font: Font,
    pub(super) left: f32,
    pub(super) right: f32,
    pub(super) background: Option<Range<f32>>,
}

impl Piece {
    pub(super) fn end(&self) -> f32 {
        self.background.as_ref().map_or(self.right, |bg| bg.end)
    }
}

pub(crate) fn line_inset(align: Align, width: f32, text: f32) -> f32 {
    let extra = (width - text).max(0.);
    match align {
        Align::Center => extra / 2.,
        Align::End => extra,
        _ => 0.,
    }
}

impl Block {
    // 预览行的留白命中有时返回最外层源码边界。沿着嵌套标记向内走到文字边缘。
    pub(crate) fn text_edge(&self, mut pos: usize) -> usize {
        for mark in &self.inline {
            if pos == mark.outer.start {
                pos = mark.inner.start;
            } else if pos == mark.outer.end {
                pos = mark.inner.end;
            }
        }
        pos
    }
}

pub(crate) struct Character<'a> {
    pub offset: usize,
    paragraph: Paragraph<'a>,
    line: Range<usize>,
    row: Rect,
}

impl Character<'_> {
    // 跨行的链接以命中行上第一个可见字为准，避免提示框盖在后续行的鼠标上。
    pub fn link_anchor(&self, start: usize) -> Rect {
        if self.line.is_empty() {
            return self.row;
        }
        let pos = self
            .paragraph
            .visible_at(start)
            .clamp(self.line.start, self.line.end);
        let x = self.paragraph.caret_x(self.line.clone(), pos);
        Rect::new(self.row.x + x, self.row.y, 1., self.row.h)
    }
}

// 点击链接要落在实际字形范围内，不能把行尾的空白吸附到最后一个字符。
pub(crate) fn character_at<'a>(
    ui: &'a Ui<'_>,
    source: &'a str,
    range: Range<usize>,
    content: Content<'a>,
    bounds: Rect,
    (x, y): (f32, f32),
    advance: f32,
) -> Option<Character<'a>> {
    if !bounds.contains(x, y) || range.is_empty() {
        return None;
    }
    let paragraph = Paragraph::new(ui, source, range, content);
    if let Some(layout) = content.formula_layout(ui, bounds.w, advance) {
        let (index, mut row) = layout.character(ui.font_system(), x - bounds.x, y - bounds.y)?;
        row.x += bounds.x;
        row.y += bounds.y;
        let span = paragraph
            .spans
            .iter()
            .find(|s| s.visible.contains(&index))?;
        let offset = span
            .origin
            .map_or(span.source.start, |from| from + index - span.visible.start);
        return Some(Character {
            offset,
            paragraph,
            line: 0..0,
            row,
        });
    }
    let row = ((y - bounds.y) / advance) as usize;
    let (actual, line) = paragraph.line(bounds.w, |i, _| i == row);
    let left = bounds.x + paragraph.inset(content, bounds.w, &line);
    let dx = x - left;
    let metrics = ui.font_system().metrics(paragraph.font);
    let top = bounds.y + row as f32 * advance;
    let height = (metrics.ascent + metrics.descent).ceil();
    if row != actual || y - top > height || dx < 0. || dx >= paragraph.width(line.clone()) {
        return None;
    }
    let mut at = paragraph.index_at(line.clone(), dx);
    if dx < paragraph.caret_x(line.clone(), at) {
        at = line.start
            + paragraph.text[line.start..at]
                .grapheme_indices(true)
                .next_back()?
                .0;
    }
    let span = paragraph
        .spans
        .iter()
        .find(|span| span.visible.contains(&at))?;
    Some(Character {
        offset: span
            .origin
            .map_or(span.source.start, |origin| origin + at - span.visible.start),
        paragraph,
        line,
        row: Rect::new(left, top, bounds.w, height),
    })
}

pub(crate) fn offset_at(
    ui: &Ui<'_>,
    source: &str,
    range: Range<usize>,
    content: Content<'_>,
    bounds: Rect,
    point: (f32, f32),
    advance: f32,
) -> usize {
    let (x, y) = point;
    if y < bounds.y || range.is_empty() {
        return range.start;
    }
    let paragraph = Paragraph::new(ui, source, range.clone(), content);
    if let Some(layout) = content.formula_layout(ui, bounds.w, advance) {
        let at = layout.offset(ui.font_system(), x - bounds.x, y - bounds.y);
        return paragraph
            .source_at(at)
            .unwrap_or(range.end)
            .clamp(range.start, range.end);
    }
    let row = ((y - bounds.y) / advance) as usize;
    let (_, line) = paragraph.line(bounds.w, |i, _| i == row);
    let dx = x - bounds.x - paragraph.inset(content, bounds.w, &line);
    if line.end == paragraph.text.len()
        && dx > paragraph.width(line.clone())
        && !matches!(content, Content::Preview(block) if block.is_code())
    {
        return range.end;
    }
    paragraph
        .source_at(paragraph.index_at(line, dx))
        .unwrap_or(range.end)
        .clamp(range.start, range.end)
}

// 跨段拖选由预览层绘制。沿用命中测试的源码映射，隐藏的标记不占选区宽度。
pub(crate) fn selected_rows(
    ui: &Ui<'_>,
    source: &str,
    range: Range<usize>,
    content: Content<'_>,
    bounds: Rect,
    selection: &Range<usize>,
) -> Vec<Rect> {
    let body = Paragraph::new(ui, source, range.clone(), content);
    let start = body.visible_at(selection.start);
    let end = body.visible_at(selection.end);
    let (line, advance) = content.preview_metrics(ui);
    let width = bounds.w;
    if let Some(layout) = content.formula_layout(ui, width, advance) {
        return layout.selected_rows(&(start..end));
    }
    let mut rows = Vec::new();
    let mut add = |i: usize, bytes: Range<usize>| {
        let lo = start.max(bytes.start);
        let hi = end.min(bytes.end);
        if lo < hi {
            let left = body.caret_x(bytes.clone(), lo);
            let right = body.caret_x(bytes.clone(), hi);
            let x = body.inset(content, width, &bytes) + left.min(right);
            rows.push(Rect::new(x, i as f32 * advance, (right - left).abs(), line));
        } else if lo == bytes.end
            && (bytes.end < end && body.text[bytes.end..].starts_with('\n')
                || bytes.end == body.text.len() && selection.end > range.end)
        {
            let x = body.width(bytes);
            rows.push(Rect::new(x, i as f32 * advance, 5., 0.));
        }
    };
    let mut first = 0;
    let (row, last) = body.line(width, |i, next| {
        let newline = body.text[..next].ends_with('\n');
        add(i, first..next - usize::from(newline));
        first = next;
        false
    });
    add(row, last);
    // 普通表格文字按完整行高居中，包含行内代码的单元格按字形高度排版。
    if matches!(content, Content::Cell(..)) {
        let inset = (bounds.h - row as f32 * advance - line).clamp(0., advance - line) / 2.;
        for rect in &mut rows {
            rect.y += inset;
        }
    }
    rows
}

// 拖动只改变选区，不改变折行。缓存各显示行起点，保留空行和折行末尾的空格。
pub(crate) fn input_lines(ui: &mut Ui<'_>, text: &str, font: Font, width: f32) -> Rc<Vec<usize>> {
    let key = (
        "input-lines",
        text,
        font.kind,
        font.size.to_bits(),
        width.to_bits(),
        ui.font_system().revision(),
    );
    if let Some(lines) = ui.local(key, || None) {
        return lines;
    }
    let paragraph = Paragraph::new(ui, text, 0..text.len(), Content::Raw(font));
    let mut starts = vec![0];
    paragraph.line(width, |_, next| {
        starts.push(next);
        false
    });
    let lines = Rc::new(starts);
    ui.local_mut(key, || None, |value| *value = Some(lines.clone()));
    lines
}

pub(crate) fn source_rows(ui: &Ui<'_>, source: &str, width: f32) -> usize {
    let font = Font::mono(ui.theme().font_size);
    let body = Paragraph::new(ui, source, 0..source.len(), Content::Raw(font));
    body.line(width, |_, _| false).0 + 1
}

// 全文输入框每个显示行占完整行距，空行与软换行也计入连续底色。
pub(crate) fn source_band(
    ui: &Ui<'_>,
    source: &str,
    width: f32,
    lines: Range<usize>,
) -> Range<f32> {
    let font = Font::mono(ui.theme().font_size);
    let advance = crate::style::metrics(ui, font).1;
    let body = Paragraph::new(ui, source, 0..source.len(), Content::Raw(font));
    let mut first = 0;
    let (last, _) = body.line(width, |row, end| {
        if end <= lines.start {
            first = row + 1;
        }
        end >= lines.end
    });
    first as f32 * advance..(last + 1) as f32 * advance
}

// 仅从一页以内的行首开始折行，向前翻页时不必测量整篇文稿。
pub(crate) fn move_lines(
    ui: &Ui<'_>,
    source: &str,
    caret: usize,
    width: f32,
    delta: isize,
) -> usize {
    let from = source[..caret]
        .rmatch_indices('\n')
        .nth(delta.min(0).unsigned_abs())
        .map_or(0, |(i, _)| i + 1);
    let body = Content::Raw(Font::mono(ui.theme().font_size));
    let paragraph = Paragraph::new(ui, source, from..source.len(), body);
    let (row, line) = paragraph.line(width, |_, end| end > caret - from);
    let Some(goal) = row.checked_add_signed(delta) else {
        return 0;
    };
    let (actual, next) = paragraph.line(width, |i, _| i == goal);
    if actual < goal {
        return source.len();
    }
    let x = paragraph.caret_x(line, caret - from);
    from + paragraph.index_at(next, x)
}

pub(crate) fn caret_at(
    ui: &Ui<'_>,
    source: &str,
    range: Range<usize>,
    content: Content<'_>,
    bounds: Rect,
    offset: usize,
    advance: f32,
) -> Rect {
    let paragraph = Paragraph::new(ui, source, range, content);
    let pos = paragraph.visible_at(offset);
    if let Some(layout) = content.formula_layout(ui, bounds.w, advance) {
        let (mut caret, _) = layout.cursor(ui.font_system(), pos);
        caret.x += bounds.x;
        caret.y += bounds.y;
        return caret;
    }
    let (mut caret, line) = paragraph.cursor(pos, bounds.w, advance);
    caret.x += bounds.x + paragraph.inset(content, bounds.w, &line);
    caret.y += bounds.y;
    caret
}

pub(crate) fn inline_cursor(
    ui: &Ui<'_>,
    text: &str,
    code: &[Range<usize>],
    caret: usize,
    width: f32,
    advance: f32,
) -> (Rect, Range<usize>) {
    Paragraph::new(ui, text, 0..text.len(), Content::Inline(code)).cursor(caret, width, advance)
}

pub(super) fn layout(ui: &Ui<'_>, text: &str, content: Content<'_>, width: f32) -> Vec<Vec<Piece>> {
    let paragraph = Paragraph::new(ui, text, 0..text.len(), content);
    let mut lines = Vec::new();
    let mut start = 0;
    let (_, last) = paragraph.line(width, |_, next| {
        let newline = text[..next].ends_with('\n');
        lines.push(
            paragraph
                .pieces(start..next - usize::from(newline))
                .collect(),
        );
        start = next;
        false
    });
    lines.push(paragraph.pieces(last).collect());
    lines
}

pub(crate) fn wrap_end(
    ui: &Ui<'_>,
    text: &str,
    caret: usize,
    width: f32,
    content: Content<'_>,
    advance: f32,
) -> Option<(Range<usize>, Rect)> {
    let paragraph = Paragraph::new(ui, text, 0..text.len(), content);
    let (row, line) = paragraph.line(width, |_, end| end > caret);
    if line.end == text.len() || text[line.end..].starts_with('\n') {
        return None;
    }
    let x = paragraph.caret_x(line.clone(), line.end);
    let caret = Rect::new(
        x.min((width - 1.5).max(0.)),
        row as f32 * advance,
        1.,
        advance,
    );
    Some((line, caret))
}
