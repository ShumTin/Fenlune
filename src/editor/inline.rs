use std::borrow::Cow;
use std::ops::Range;

use cpui::{Align, Font, FontKind, Key, Rect, TextSelection, Ui};
use fenlune_editor::{Edit, replacement_at};

use crate::reader::formula::Expression;
use crate::reader::table::Cell;
use crate::reader::{Block, Fragment, Inline, InlineStyle, LinkTarget, TextHighlight, hit, mixed};

#[derive(PartialEq)]
enum Edge {
    Open,
    Close,
}

struct Marker {
    source: Range<usize>,
    shown: Range<usize>,
    edge: Edge,
    style: InlineStyle,
}

// Shift 逐字扩选时跳过格式符，跨越单侧定界符时复制正文，避免复制出半对标记。
// CPUI 在首轮消耗按键，随后的布局再按新选区展开。
pub(super) fn selects_text(ui: &Ui<'_>, inline: &[Inline], selection: &Range<usize>) -> bool {
    let input = ui.input();
    match input.keys.as_slice() {
        [Key::Left | Key::Right] => input.shift,
        [Key::Copy | Key::Cut] => inline.iter().any(|part| {
            part.inner.contains(&selection.start) && selection.end >= part.outer.end
                || selection.start <= part.outer.start
                    && selection.end > part.inner.start
                    && selection.end <= part.inner.end
        }),
        _ => false,
    }
}

// 全文和历史始终使用源码字节位置。只有当前输入框使用隐藏标记后的局部位置。
pub(super) struct Projection<'a> {
    pub text: Cow<'a, str>,
    source: &'a str,
    start: usize,
    markers: Vec<Marker>,
    breaks: Vec<Range<usize>>,
    pub code: Vec<Range<usize>>,
    formulas: Vec<(Range<usize>, Expression<'a>)>,
    editing_formula: Option<(Range<usize>, Expression<'a>)>,
    block: Option<&'a Block>,
}

impl<'a> Projection<'a> {
    pub fn new(
        source: &'a str,
        range: Range<usize>,
        block: Option<&'a Block>,
        selected: Range<usize>,
    ) -> Self {
        let inline = block
            .filter(|b| b.editable())
            .map_or(&[][..], |b| b.inline.as_slice());
        let mut markers = Vec::new();
        // 光标在标记内或选区与其相交就展开。停在起始标记之前或结束标记之后时收起。
        for part in inline {
            let active = selected.start < part.outer.end && selected.end > part.outer.start;
            for (edge, source) in [
                (Edge::Open, part.outer.start..part.inner.start),
                (Edge::Close, part.inner.end..part.outer.end),
            ] {
                markers.push(Marker {
                    shown: if active { source.clone() } else { 0..0 },
                    source,
                    edge,
                    style: part.style,
                });
            }
        }
        let start = range.start;
        let end = range.end;
        let text = if markers.is_empty() {
            Cow::Borrowed(&source[range])
        } else {
            markers.sort_unstable_by_key(|m| m.source.start);
            let mut text = String::with_capacity(range.len());
            let mut from = start;
            for marker in &mut markers {
                text.push_str(&source[from..marker.source.start]);
                let start = text.len();
                if !marker.shown.is_empty() {
                    text.push_str(&source[marker.source.clone()]);
                }
                marker.shown = start..text.len();
                from = marker.source.end;
            }
            text.push_str(&source[from..range.end]);
            Cow::Owned(text)
        };
        // 行内代码中没有嵌套语法，两个相邻定界符之间是可见代码。
        let mut code = Vec::new();
        for pair in markers
            .windows(2)
            .filter(|pair| pair[0].style == InlineStyle::Code && pair[0].edge == Edge::Open)
        {
            hit::push_code(&mut code, pair[0].shown.end..pair[1].shown.start);
        }
        let mut projection = Self {
            text,
            source,
            start,
            markers,
            breaks: Vec::new(),
            code,
            formulas: Vec::new(),
            editing_formula: None,
            block,
        };
        if let Some(block) = block {
            projection.project_formulas(block.formulas(), end, selected);
        }
        projection
    }

    fn project_formulas(
        &mut self,
        formulas: impl Iterator<Item = (Range<usize>, Expression<'a>)>,
        end: usize,
        selected: Range<usize>,
    ) {
        for (span, expression) in formulas {
            if span.start < self.start || span.end > end {
                continue;
            }
            if selected.start < span.end && selected.end > span.start {
                if selected.start >= span.start && selected.end <= span.end {
                    self.editing_formula = Some((span, expression));
                }
            } else {
                let shown = self.visible(span.start)..self.visible(span.end);
                self.formulas.push((shown, expression));
            }
        }
    }

    // 跟随界面字体的纯文本与原生输入框字形相同，无须为同一段文字再次折行和绘制。
    pub fn uses_body_layout(&self, font: FontKind) -> bool {
        self.block.is_none_or(Block::editable)
            && (font != FontKind::Ui
                || !self.markers.is_empty()
                || !self.formulas.is_empty()
                || self.block.is_some_and(Block::is_heading))
    }

    pub fn formula_preview(&self, ui: &mut Ui<'_>) {
        if let Some((span, expression)) = &self.editing_formula {
            let part = Fragment {
                text: &self.source[span.clone()],
                math: Some(*expression),
                ..Default::default()
            };
            let advance = ui.theme().font_size * 1.5;
            ui.column().w_fill().pt(6).pb(4).children(|ui| {
                let width = ui.available_width();
                mixed::Layout::formulas(ui, &[part], width, advance, Align::Center).label(ui);
            });
        }
    }

    fn formula_layout(&self, ui: &Ui<'_>, width: f32, advance: f32) -> Option<mixed::Layout<'_>> {
        if self.formulas.is_empty() {
            return None;
        }
        Some(mixed::Layout::formulas(
            ui,
            &self.fragments(ui),
            width,
            advance,
            Align::Start,
        ))
    }

    pub fn cursor(
        &self,
        ui: &Ui<'_>,
        pos: usize,
        width: f32,
        advance: f32,
    ) -> (Rect, Range<usize>) {
        if let Some(layout) = self.formula_layout(ui, width, advance) {
            return layout.cursor(ui.font_system(), pos);
        }
        hit::inline_cursor(ui, &self.text, &self.code, pos, width, advance)
    }

    pub fn wrap_end(
        &self,
        ui: &Ui<'_>,
        pos: usize,
        width: f32,
        advance: f32,
    ) -> Option<(Range<usize>, Rect)> {
        if let Some(layout) = self.formula_layout(ui, width, advance) {
            let (_, line) = layout.cursor(ui.font_system(), pos);
            if line.end == self.text.len() || self.text[line.end..].starts_with('\n') {
                return None;
            }
            let caret = layout.line_end(&line, width)?;
            return Some((line, caret));
        }
        hit::wrap_end(
            ui,
            &self.text,
            pos,
            width,
            self.content(ui.theme().font_size),
            advance,
        )
    }

    // 表格的源码始终占一行。局部输入框把一整段换行标记映射为一个可编辑的换行符。
    pub fn cell(
        source: &'a str,
        range: Range<usize>,
        cell: &'a Cell,
        selected: Range<usize>,
    ) -> Self {
        let mut projection = Self::new(source, range.clone(), None, 0..0);
        let mut from = range.start;
        let mut text = String::new();
        for span in cell.line_breaks() {
            if span.start < from || span.end > range.end {
                continue;
            }
            text.push_str(&source[from..span.start]);
            text.push('\n');
            from = span.end;
            projection.breaks.push(span);
        }
        if !projection.breaks.is_empty() {
            text.push_str(&source[from..range.end]);
            projection.text = Cow::Owned(text);
        }
        projection.project_formulas(cell.formulas(), range.end, selected);
        projection
    }

    fn hidden(&self) -> impl Iterator<Item = &Marker> {
        self.markers.iter().filter(|m| m.shown.is_empty())
    }

    pub(super) fn visible(&self, pos: usize) -> usize {
        let hidden: usize = self
            .hidden()
            .take_while(|m| m.source.start < pos)
            .map(|m| m.source.end.min(pos) - m.source.start)
            .sum();
        let shortened: usize = self
            .breaks
            .iter()
            .take_while(|span| span.start < pos)
            .map(|span| span.end.min(pos) - span.start - 1)
            .sum();
        pos.saturating_sub(self.start) - hidden - shortened
    }

    fn source_offset(&self, pos: usize) -> usize {
        let mut offset = self.start + pos;
        for span in &self.breaks {
            if offset <= span.start {
                break;
            }
            offset += span.len() - 1;
        }
        offset
    }

    pub fn selection(&self, full: TextSelection) -> Range<usize> {
        self.visible(full.anchor)..self.visible(full.caret)
    }

    pub fn highlight(&self, mut hit: TextHighlight) -> Option<TextHighlight> {
        hit.range = self.visible(hit.range.start)..self.visible(hit.range.end);
        (!hit.range.is_empty()).then_some(hit)
    }

    // 同一可见位置可能对应标记的两端。光标停在格式外，选区两端贴着选中的文字。
    fn caret(&self, pos: usize) -> usize {
        self.source_offset(pos)
            + self
                .hidden()
                .take_while(|m| {
                    m.shown.start < pos || m.shown.start == pos && m.edge == Edge::Close
                })
                .map(|m| m.source.len())
                .sum::<usize>()
    }

    // 折叠时标记内外看起来是同一个位置。点在文字边缘时优先进入格式内部。
    pub fn text_edge(&self, pos: usize) -> usize {
        let mut inside = None;
        for marker in self.hidden().filter(|m| m.shown.start == pos) {
            match marker.edge {
                Edge::Open => inside = Some(marker.source.end),
                Edge::Close => return marker.source.start,
            }
        }
        inside.unwrap_or_else(|| self.caret(pos))
    }

    fn selected(&self, range: Range<usize>) -> Range<usize> {
        let mut start = self.source_offset(range.start);
        let mut end = self.source_offset(range.end);
        for marker in self.hidden() {
            if marker.shown.start <= range.start {
                start += marker.source.len();
            }
            if marker.shown.start < range.end {
                end += marker.source.len();
            }
        }
        start..end
    }

    pub fn content(&self, size: f32) -> hit::Content<'_> {
        if !self.code.is_empty() {
            hit::Content::Inline(&self.code)
        } else if self.block.is_some_and(|b| !b.editable()) {
            hit::Content::Raw(Font::mono(size))
        } else {
            hit::Content::Raw(crate::style::body_font(size))
        }
    }

    pub fn local_offset(
        &self,
        ui: &Ui<'_>,
        bounds: Rect,
        point: (f32, f32),
        advance: f32,
    ) -> usize {
        if let Some(layout) = self.formula_layout(ui, bounds.w, advance) {
            return layout.offset(ui.font_system(), point.0 - bounds.x, point.1 - bounds.y);
        }
        hit::offset_at(
            ui,
            &self.text,
            0..self.text.len(),
            self.content(ui.theme().font_size),
            bounds,
            point,
            advance,
        )
    }

    pub(super) fn link_at<'b>(
        &self,
        block: &'b Block,
        ui: &Ui<'_>,
        bounds: Rect,
        point: (f32, f32),
        advance: f32,
    ) -> Option<(LinkTarget<'b>, Rect)> {
        if let Some(layout) = self.formula_layout(ui, bounds.w, advance) {
            let (at, mut rect) =
                layout.character(ui.font_system(), point.0 - bounds.x, point.1 - bounds.y)?;
            let link = block.link_at(self.selected(at..at).start)?;
            rect.x += bounds.x;
            rect.y += bounds.y;
            return Some((link, rect));
        }
        let hit = hit::character_at(
            ui,
            &self.text,
            0..self.text.len(),
            self.content(ui.theme().font_size),
            bounds,
            point,
            advance,
        )?;
        let offset = self.selected(hit.offset..hit.offset).start;
        let link = block.link_at(offset)?;
        Some((link, hit.link_anchor(self.visible(link.start))))
    }

    pub fn offset_at(&self, ui: &Ui<'_>, bounds: Rect, point: (f32, f32), advance: f32) -> usize {
        self.caret(self.local_offset(ui, bounds, point, advance))
    }

    pub fn preview_selection(&self, anchor: usize, caret: usize) -> Range<usize> {
        self.source_selection(self.visible(anchor), self.visible(caret))
    }

    pub fn source_selection(&self, anchor: usize, caret: usize) -> Range<usize> {
        if anchor == caret {
            let pos = self.caret(caret);
            return pos..pos;
        }
        let mut range = self.selected(anchor.min(caret)..anchor.max(caret));
        if anchor > caret {
            std::mem::swap(&mut range.start, &mut range.end);
        }
        range
    }

    pub fn edit(&self, full: TextSelection, value: &str, caret: usize) -> Edit {
        let start = self.visible(full.range().start);
        let (range, inserted) = replacement_at(&self.text, value, start, caret);
        let target = if range.is_empty() {
            let pos = if range.start == self.visible(full.caret) {
                full.caret.max(self.start)
            } else {
                self.caret(range.start)
            };
            pos..pos
        } else {
            self.selected(range)
        };
        self.splice(target, inserted)
    }

    pub(super) fn splice(&self, mut target: Range<usize>, inserted: &str) -> Edit {
        let mut text = String::new();
        let mut reopen = Vec::new();
        if !target.is_empty()
            && let Some(block) = self.block
        {
            // 完整替换格式内的文字时保留格式，删除全部文字时一并移除定界符。
            // 选区跨过一侧标记时，先闭合左侧剩余文字，再为右侧剩余文字恢复开标记。
            for part in block.inline.iter().rev() {
                if target.start <= part.inner.start && target.end >= part.inner.end {
                    if inserted.is_empty() || target != part.inner {
                        target.start = target.start.min(part.outer.start);
                        target.end = target.end.max(part.outer.end);
                    }
                } else if part.inner.contains(&target.start) && target.end >= part.outer.end {
                    text.push_str(&self.source[part.inner.end..part.outer.end]);
                } else if target.start <= part.outer.start
                    && target.end > part.inner.start
                    && target.end < part.inner.end
                {
                    reopen.push(&self.source[part.outer.start..part.inner.start]);
                }
            }
        }
        text.push_str(inserted);
        let caret = target.start + text.len();
        for marker in reopen.into_iter().rev() {
            text.push_str(marker);
        }
        Edit {
            target,
            text,
            selection: caret..caret,
        }
    }

    fn fragments(&self, ui: &Ui<'_>) -> Vec<Fragment<'_>> {
        let heading = self.block.is_some_and(Block::is_heading);
        let mut from = 0;
        let mut styles = Vec::new();
        let mut fragments = Vec::new();
        for marker in &self.markers {
            if marker.shown.start > from {
                let mut part = Fragment {
                    text: &self.text[from..marker.shown.start],
                    italic: styles.contains(&InlineStyle::Italic),
                    strike: styles.contains(&InlineStyle::Strike),
                    background: styles
                        .contains(&InlineStyle::Highlight)
                        .then(|| crate::reader::highlight_color(ui)),
                    underline: styles.contains(&InlineStyle::Link),
                    code: styles.contains(&InlineStyle::Code),
                    ..Default::default()
                };
                if heading || styles.contains(&InlineStyle::Bold) {
                    part = part.bold(ui);
                }
                fragments.push(part);
            }
            if !marker.shown.is_empty() {
                fragments.push(Fragment {
                    text: &self.text[marker.shown.clone()],
                    syntax: true,
                    ..Default::default()
                });
            }
            match marker.edge {
                Edge::Open => styles.push(marker.style),
                Edge::Close => {
                    styles.pop();
                }
            }
            from = marker.shown.end;
        }
        if from < self.text.len() {
            let part = Fragment {
                text: &self.text[from..],
                ..Default::default()
            };
            fragments.push(if heading { part.bold(ui) } else { part });
        }
        if self.formulas.is_empty() {
            return fragments;
        }
        let mut split = Vec::with_capacity(fragments.len() + self.formulas.len() * 2);
        let mut at = 0;
        let mut formulas = self.formulas.iter().peekable();
        for part in fragments {
            let end = at + part.text.len();
            while let Some(&(span, expression)) = formulas.peek() {
                if span.start >= end {
                    break;
                }
                formulas.next();
                if span.start < at || span.end > end {
                    continue;
                }
                if at < span.start {
                    split.push(Fragment {
                        text: &self.text[at..span.start],
                        ..part
                    });
                }
                split.push(Fragment {
                    text: &self.text[span.clone()],
                    math: Some(*expression),
                    ..part
                });
                at = span.end;
            }
            if at < end {
                split.push(Fragment {
                    text: &self.text[at..end],
                    ..part
                });
            }
            at = end;
        }
        split
    }

    fn highlighted(&self, ui: &Ui<'_>, highlights: &[TextHighlight]) -> Vec<Fragment<'_>> {
        let fragments = self.fragments(ui);
        if highlights.is_empty() {
            return fragments;
        }
        let mut parts = Vec::new();
        let mut start = 0;
        for part in fragments {
            let end = start + part.text.len();
            let hits = TextHighlight::overlapping(highlights, &(start..end));
            part.push_highlighted(
                &mut parts,
                hits.iter().map(|hit| {
                    let local =
                        hit.range.start.saturating_sub(start)..hit.range.end.min(end) - start;
                    (local, hit.color)
                }),
            );
            start = end;
        }
        parts
    }

    pub fn layout(&self, ui: &mut Ui<'_>, highlights: &[TextHighlight]) -> mixed::Layout<'_> {
        mixed::Layout::editing(
            ui,
            &self.highlighted(ui, highlights),
            &self.text,
            &self.code,
        )
    }

    // 只替换用于排版的片段。原始字节位置和选区仍交给输入框处理提交或取消。
    pub fn preedit_layout<'s>(
        &'s self,
        ui: &mut Ui<'_>,
        highlights: &[TextHighlight],
        range: &Range<usize>,
        text: &'s str,
    ) -> mixed::Layout<'s> {
        let mut pending = Some(Fragment {
            text,
            underline: true,
            code: self
                .code
                .iter()
                .any(|span| span.start <= range.start && range.start <= span.end),
            ..Default::default()
        });
        let mut parts = Vec::new();
        let mut start = 0;
        for part in self.highlighted(ui, highlights) {
            let end = start + part.text.len();
            if start < range.start {
                parts.push(Fragment {
                    text: &part.text[..range.start.min(end) - start],
                    ..part
                });
            }
            if end >= range.start {
                parts.extend(pending.take());
            }
            if end > range.end {
                parts.push(Fragment {
                    text: &part.text[range.end.saturating_sub(start)..],
                    ..part
                });
            }
            start = end;
        }
        parts.extend(pending);
        mixed::Layout::live(ui, &parts)
    }
}
