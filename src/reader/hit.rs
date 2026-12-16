use std::borrow::Cow;
use std::ops::Range;

use cpui::{Font, FontSystem, Rect, TextDirection, Ui};
use icu_segmenter::{LineSegmenter, options::LineBreakOptions};
use unicode_segmentation::UnicodeSegmentation;

use super::{Block, Body};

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
}

impl<'a> Paragraph<'a> {
    fn new(
        ui: &'a Ui<'_>,
        source: &'a str,
        range: Range<usize>,
        preview: Option<&'a Block>,
    ) -> Self {
        let size = ui.theme().font_size;
        let font = if preview.is_some_and(|b| !b.editable()) {
            Font::mono(size)
        } else {
            Font::ui(size)
        };
        let mut spans = Vec::new();
        let text = match preview.map(|b| &b.body) {
            // 代码预览不含围栏和语言名，按解析器给出的正文范围映射到文件。
            Some(Body::Code {
                text, spans: code, ..
            }) => {
                spans.extend(code.iter().map(|part| {
                    Span {
                        visible: part.visible.clone(),
                        source: part.source.clone(),
                        origin: (source.get(part.source.clone()) == text.get(part.visible.clone()))
                            .then_some(part.source.start),
                    }
                }));
                Cow::Borrowed(text.strip_suffix('\n').unwrap_or(text))
            }
            Some(Body::Prose(_, runs)) => {
                let mut text = String::new();
                for run in runs.iter().filter(|r| r.visible()) {
                    let start = text.len();
                    text.push_str(&run.text);
                    spans.push(Span {
                        visible: start..text.len(),
                        source: run.span.clone(),
                        origin: run.origin(source),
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
        }
    }

    fn width(&self, bytes: Range<usize>) -> f32 {
        self.fonts.measure(self.font, &self.text[bytes])
    }

    // 命中行号或文字位置后停止断行。软折行边缘归到下行开头。
    fn line(&self, width: f32, found: impl Fn(usize, usize) -> bool) -> (usize, Range<usize>) {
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

pub(crate) fn offset_at(
    ui: &Ui<'_>,
    source: &str,
    range: Range<usize>,
    preview: Option<&Block>,
    bounds: Rect,
    point: (f32, f32),
    advance: f32,
) -> usize {
    let (x, y) = point;
    if y < bounds.y || range.is_empty() {
        return range.start;
    }
    let paragraph = Paragraph::new(ui, source, range.clone(), preview);
    let row = ((y - bounds.y) / advance) as usize;
    let (_, line) = paragraph.line(bounds.w, |i, _| i == row);
    let text = &paragraph.text[line.clone()];
    let dx = x - bounds.x;
    if line.end == paragraph.text.len()
        && dx > paragraph.width(line.clone())
        && !preview.is_some_and(Block::is_code)
    {
        return range.end;
    }
    let i = paragraph
        .fonts
        .index_at(paragraph.font, text, TextDirection::of(text), dx);
    paragraph
        .source_at(line.start + i)
        .unwrap_or(range.end)
        .clamp(range.start, range.end)
}

pub(crate) fn caret_at(
    ui: &Ui<'_>,
    source: &str,
    range: Range<usize>,
    preview: Option<&Block>,
    bounds: Rect,
    offset: usize,
    advance: f32,
) -> Rect {
    let paragraph = Paragraph::new(ui, source, range, preview);
    let pos = paragraph
        .spans
        .iter()
        .find(|s| s.source.end >= offset)
        .map_or(paragraph.text.len(), |s| s.visible_offset(offset));
    let (row, line) = paragraph.line(bounds.w, |_, next| next > pos);
    let index = pos.min(line.end) - line.start;
    let text = &paragraph.text[line];
    let x = paragraph
        .fonts
        .caret_x(paragraph.font, text, TextDirection::of(text), index);
    Rect::new(bounds.x + x, bounds.y + row as f32 * advance, 1., advance)
}
