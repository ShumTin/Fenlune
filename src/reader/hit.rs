use std::ops::Range;

use cpui::{Font, FontSystem, Rect, TextDirection, Ui};
use icu_segmenter::{LineSegmenter, options::LineBreakOptions};
use unicode_segmentation::UnicodeSegmentation;

use super::{Block, Body};

struct Span {
    visible: Range<usize>,
    source: Range<usize>,
    origin: Option<usize>,
    font: Font,
}

impl Span {
    fn source_offset(&self, at: usize) -> usize {
        match self.origin {
            Some(origin) => origin + (at - self.visible.start),
            None if at == self.visible.start => self.source.start,
            None => self.source.end,
        }
    }
}

// 只在点击时为命中的一段建立映射，不给每个预览段落再放一个输入框。
struct Paragraph<'a> {
    fonts: &'a FontSystem,
    text: String,
    spans: Vec<Span>,
}

impl<'a> Paragraph<'a> {
    fn new(ui: &'a Ui<'_>, source: &str, range: Range<usize>, preview: Option<&Block>) -> Self {
        let size = ui.theme().font_size;
        let fonts = ui.font_system();
        // 代码预览不含围栏和语言名，按解析器给出的正文范围映射到文件。
        if let Some(Body::Code { text, spans, .. }) = preview.map(|b| &b.body) {
            let mapped = spans
                .iter()
                .map(|part| Span {
                    visible: part.visible.clone(),
                    source: part.source.clone(),
                    origin: (source.get(part.source.clone()) == text.get(part.visible.clone()))
                        .then_some(part.source.start),
                    font: Font::mono(size),
                })
                .collect();
            return Self {
                fonts,
                text: text.strip_suffix('\n').unwrap_or(text).to_owned(),
                spans: mapped,
            };
        }
        let Some(Body::Prose(heading, runs)) = preview.map(|b| &b.body) else {
            let text = source[range.clone()].to_owned();
            let span = Span {
                visible: 0..text.len(),
                origin: Some(range.start),
                source: range,
                font: if preview.is_some() {
                    Font::mono(size)
                } else {
                    Font::ui(size)
                },
            };
            return Self {
                fonts,
                text,
                spans: vec![span],
            };
        };
        let mut text = String::new();
        let mut spans = Vec::with_capacity(runs.len());
        for run in runs {
            let start = text.len();
            text.push_str(&run.text);
            let mut font = Font::ui(size);
            if run.bold || heading.is_some() {
                font = font.bold();
            }
            if run.italic {
                font = font.italic();
            }
            spans.push(Span {
                visible: start..text.len(),
                source: run.span.clone(),
                origin: run.origin(source),
                font,
            });
        }
        Self { fonts, text, spans }
    }

    fn fragments(&self, bytes: Range<usize>) -> impl Iterator<Item = (&Span, Range<usize>)> {
        let first = self.spans.partition_point(|s| s.visible.end <= bytes.start);
        self.spans[first..]
            .iter()
            .take_while(move |s| s.visible.start < bytes.end)
            .map(move |s| {
                (
                    s,
                    bytes.start.max(s.visible.start)..bytes.end.min(s.visible.end),
                )
            })
    }

    fn width(&self, bytes: Range<usize>) -> f32 {
        self.fragments(bytes)
            .map(|(span, part)| self.fonts.measure(span.font, &self.text[part]))
            .sum()
    }

    // CPUI 没有公开富文本的折行结果。按相同的 Unicode 断行规则走到点击行即停。
    fn line(&self, mut row: usize, width: f32) -> Range<usize> {
        let breaks = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        let mut base = 0;
        for paragraph in self.text.split('\n') {
            let mut start = base;
            let mut unit = base;
            let mut used = 0.;
            for end in breaks.segment_str(paragraph).skip(1) {
                let end = base + end;
                let trimmed = self.text[unit..end].trim_end_matches([' ', '\t']);
                let ink = self.width(unit..unit + trimmed.len());
                if used > 0. && ink > 0. && used + ink > width {
                    if row == 0 {
                        return start..unit;
                    }
                    row -= 1;
                    start = unit;
                    used = 0.;
                }
                if ink > width {
                    for (offset, cluster) in trimmed.grapheme_indices(true) {
                        let pos = unit + offset;
                        let advance = self.width(pos..pos + cluster.len());
                        if used > 0. && used + advance > width {
                            if row == 0 {
                                return start..pos;
                            }
                            row -= 1;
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
            if row == 0 || base + paragraph.len() == self.text.len() {
                return start..base + paragraph.len();
            }
            base += paragraph.len() + 1;
            row -= 1;
        }
        self.text.len()..self.text.len()
    }

    fn caret(&self, line: Range<usize>, mut x: f32, end: usize) -> usize {
        let mut offset = end;
        for (span, part) in self.fragments(line.clone()) {
            let text = &self.text[part.clone()];
            let width = self.width(part.clone());
            if x <= width {
                let i = self
                    .fonts
                    .index_at(span.font, text, TextDirection::of(text), x);
                return span.source_offset(part.start + i);
            }
            offset = span.source_offset(part.end);
            x -= width;
        }
        if line.end == self.text.len() {
            end
        } else {
            offset
        }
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
    let line = paragraph.line(row, bounds.w);

    let end = if let Some(Body::Code { .. }) = preview.map(|b| &b.body) {
        paragraph
            .spans
            .iter()
            .find(|span| span.visible.contains(&line.end))
            .map_or(range.end, |span| span.source_offset(line.end))
    } else {
        range.end
    };
    paragraph
        .caret(line, x - bounds.x, end)
        .clamp(range.start, range.end)
}
