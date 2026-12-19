use std::borrow::Cow;
use std::ops::Range;
use std::rc::Rc;

use cpui::{Align, Font, FontSystem, Painter, Rect, TextDirection, Ui};
use icu_segmenter::{LineSegmenter, options::LineBreakOptions};
use unicode_segmentation::UnicodeSegmentation;

use crate::reader::formula::{self, MathBox, Mode};
use crate::reader::{Fragment, hit};
use crate::style::{body_font, code_size};

use super::{Layout, Line, Span, baseline};

pub(super) struct Placed {
    math: Rc<MathBox>,
    scale: f32,
    pad: f32,
}

impl Placed {
    pub(super) fn paint(&self, painter: &mut Painter<'_>, x: f32, baseline: f32) {
        self.math.paint(painter, x + self.pad, baseline, self.scale);
    }
}

// 从一份分行结果绘制、定位鼠标和放置输入法光标。公式在行内作为整体参与折行。
struct Flow<'u, 'a> {
    fonts: &'u FontSystem,
    body: Font,
    mono: Font,
    width: f32,
    align: Align,
    advance: f32,
    base: f32,
    height: f32,
    used: f32,
    start: usize,
    first: usize,
    layout: Layout<'a>,
}

impl<'a> Layout<'a> {
    pub(crate) fn line_end(&self, range: &Range<usize>, width: f32) -> Option<Rect> {
        let line = self.lines.iter().find(|l| l.bytes == *range)?;
        let mut caret = line.caret;
        if let Some(last) = self.spans[line.spans.clone()].last() {
            caret.x = last.rect.right().min((width - 1.5).max(0.));
        }
        Some(caret)
    }

    pub(crate) fn formulas(
        ui: &Ui<'_>,
        parts: &[Fragment<'a>],
        width: f32,
        advance: f32,
        align: Align,
    ) -> Self {
        let size = ui.theme().font_size;
        let body = body_font(size);
        let fonts = ui.font_system();
        let metrics = fonts.metrics(body);
        let height = (metrics.ascent + metrics.descent).ceil();
        let mut flow = Flow {
            fonts,
            body,
            mono: Font::mono(code_size(size)),
            width: width.max(1.),
            align,
            advance: advance.max(height),
            base: baseline(&metrics),
            height,
            used: 0.,
            start: 0,
            first: 0,
            layout: Layout {
                text: Cow::Owned(String::new()),
                spans: Vec::new(),
                backgrounds: Vec::new(),
                height: 0.,
                lines: Vec::new(),
                warning: None,
            },
        };
        for &part in parts {
            let start = flow.layout.text.len();
            flow.layout.text.to_mut().push_str(part.text);
            if let Some(expression) = part.math {
                match formula::screen(ui, expression) {
                    Ok(math) => {
                        flow.math(part, start, expression.mode, math);
                        continue;
                    }
                    Err(message) => {
                        flow.layout.warning.get_or_insert(message);
                    }
                }
            }
            flow.text(part, start);
        }
        let end = flow.layout.text.len();
        if flow.first < flow.layout.spans.len()
            || flow.layout.lines.is_empty()
            || flow.layout.text.ends_with('\n')
        {
            flow.finish(end, align);
        }
        flow.layout.height -= flow.advance - flow.height;
        if flow.layout.warning.is_some() {
            flow.layout.height += ui.theme().font_size_sm * 1.8;
        }
        flow.layout
    }

    pub(crate) fn offset(&self, fonts: &FontSystem, x: f32, y: f32) -> usize {
        let Some(line) = self.lines.iter().find(|line| y < line.bottom) else {
            return self.text.len();
        };
        for span in &self.spans[line.spans.clone()] {
            if x < span.rect.x {
                return span.start;
            }
            if x < span.rect.right() {
                let text = span.part.text;
                if let Some(expression) = span.part.math.filter(|_| span.formula.is_some()) {
                    let tex = expression.mode.tex(text);
                    return span.start + text.find(tex).unwrap_or(1);
                }
                let offset = if text == "\t" {
                    usize::from(x > span.rect.x + span.rect.w / 2.)
                } else {
                    fonts.index_at(span.font, text, TextDirection::of(text), x - span.rect.x)
                };
                return span.start + offset;
            }
        }
        line.bytes.end
    }

    pub(crate) fn character(&self, fonts: &FontSystem, x: f32, y: f32) -> Option<(usize, Rect)> {
        let line = self.lines.iter().find(|l| y >= l.top && y < l.bottom)?;
        let span = self.spans[line.spans.clone()]
            .iter()
            .find(|s| s.rect.contains(x, y))?;
        let text = span.part.text;
        let mut at = self.offset(fonts, x, y) - span.start;
        if span.formula.is_none()
            && at > 0
            && (at == text.len()
                || fonts.caret_x(span.font, text, TextDirection::of(text), at) > x - span.rect.x)
        {
            at = text[..at].grapheme_indices(true).next_back()?.0;
        }
        Some((span.start + at, span.rect))
    }

    pub(crate) fn cursor(&self, fonts: &FontSystem, pos: usize) -> (Rect, Range<usize>) {
        let row = self.lines.partition_point(|line| line.bytes.start <= pos);
        let line = &self.lines[row.saturating_sub(1)];
        let mut caret = line.caret;
        for span in &self.spans[line.spans.clone()] {
            let text = span.part.text;
            let offset = pos.saturating_sub(span.start);
            if offset > text.len()
                || offset == text.len() && pos < line.bytes.end && !span.part.code
            {
                continue;
            }
            // 双向文本的逻辑行尾可能在左侧。行内代码末端的光标留在代码留白内。
            caret.x = if span.formula.is_none() && text != "\t" {
                span.rect.x + fonts.caret_x(span.font, text, TextDirection::of(text), offset)
            } else if offset == text.len() {
                span.rect.right()
            } else {
                span.rect.x
            };
            break;
        }
        (caret, line.bytes.clone())
    }
}

impl<'a> Flow<'_, 'a> {
    fn finish(&mut self, end: usize, align: Align) {
        let mut asc = self.base;
        let mut desc = self.height - self.base;
        let spans = self.first..self.layout.spans.len();
        for span in &self.layout.spans[spans.clone()] {
            if let Some(f) = &span.formula {
                asc = asc.max(f.math.asc * f.scale + f.pad);
                desc = desc.max(f.math.desc * f.scale + f.pad);
            }
        }
        let inset = hit::line_inset(align, self.width, self.used);
        let top = self.layout.height;
        let base = top + asc;
        let height = asc + desc;
        for span in &mut self.layout.spans[spans.clone()] {
            span.rect.x += inset;
            span.rect.y = top;
            span.rect.h = height;
            span.top = base;
            if span.formula.is_none() {
                span.top -= baseline(&self.fonts.metrics(span.font));
            }
            if span.part.code {
                self.layout.backgrounds.push(Rect::new(
                    span.rect.x,
                    base - self.base,
                    span.rect.w,
                    self.height,
                ));
            }
        }
        self.layout.height += height + self.advance - self.height;
        self.layout.lines.push(Line {
            spans,
            bytes: self.start..end,
            top,
            bottom: self.layout.height,
            caret: Rect::new(inset, base - self.base, 1., self.advance),
        });
        self.start = end;
        self.first = self.layout.spans.len();
        self.used = 0.;
    }

    fn wrap(&mut self, start: usize, width: f32) {
        if self.used > 0. && self.used + width > self.width + 0.5 {
            self.finish(start, self.align);
        }
    }

    fn math(&mut self, part: Fragment<'a>, start: usize, mode: Mode, math: Rc<MathBox>) {
        let pad = (self.body.size * 0.16).min(self.width * 0.1);
        let scale = ((self.width - 2. * pad) / math.w).min(1.);
        let width = math.w * scale + 2. * pad;
        if mode == Mode::Display && self.used > 0. {
            self.finish(start, self.align);
        }
        self.wrap(start, width);
        self.layout.spans.push(Span {
            part,
            font: self.body,
            start,
            top: 0.,
            rect: Rect::new(self.used, 0., width, 0.),
            formula: Some(Placed { math, scale, pad }),
            invalid: false,
        });
        self.used += width;
        if mode == Mode::Display {
            self.finish(start + part.text.len(), Align::Center);
        }
    }

    fn text(&mut self, part: Fragment<'a>, start: usize) {
        let face = if part.code { self.mono } else { self.body };
        let breaks = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        let mut offset = start;
        for piece in part.text.split_inclusive(['\n', '\t']) {
            let text = piece.trim_end_matches(['\n', '\t']);
            let mut from = 0;
            for end in breaks.segment_str(text).skip(1) {
                let token = &text[from..end];
                let width = self.fonts.measure(face, token);
                if width > self.width {
                    for (i, cluster) in token.grapheme_indices(true) {
                        self.piece(
                            Fragment {
                                text: cluster,
                                ..part
                            },
                            offset + from + i,
                            face,
                            self.fonts.measure(face, cluster),
                        );
                    }
                } else {
                    self.piece(
                        Fragment {
                            text: token,
                            ..part
                        },
                        offset + from,
                        face,
                        width,
                    );
                }
                from = end;
            }
            offset += piece.len();
            if piece.ends_with('\n') {
                if self.start < offset - 1
                    || self
                        .layout
                        .lines
                        .last()
                        .is_none_or(|line| line.bytes.end < offset - 1)
                {
                    self.finish(offset - 1, self.align);
                }
                self.start = offset;
            } else if piece.ends_with('\t') {
                let digit = self.fonts.measure(face, "0");
                let stop = cpui_render::tab_stop(self.used, digit);
                self.piece(
                    Fragment { text: "\t", ..part },
                    offset - 1,
                    face,
                    stop - self.used,
                );
            }
        }
    }

    fn piece(&mut self, part: Fragment<'a>, start: usize, font: Font, width: f32) {
        self.wrap(start, width);
        self.layout.spans.push(Span {
            part,
            font,
            start,
            top: 0.,
            rect: Rect::new(self.used, 0., width, 0.),
            formula: None,
            invalid: part.math.is_some(),
        });
        self.used += width;
    }
}
