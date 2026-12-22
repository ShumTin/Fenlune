use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use cpui::accesskit::Role;
use cpui::{Align, Color, CursorIcon, Font, Metrics, Painter, Rect, Sizing, Ui};

use self::flow::Placed;
use super::{Fragment, Weight, hit};
use crate::style::code_size;

mod flow;

// 即时正文与含行内代码、公式的阅读段落共用命中测试的分行结果。
// 各片段按正文基线绘制，输入和剪贴板由原生文本框处理。
pub(crate) struct Layout<'a> {
    text: Cow<'a, str>,
    spans: Vec<Span<'a>>,
    backgrounds: Vec<Rect>,
    height: f32,
    lines: Vec<Line>,
    warning: Option<&'static str>,
}

struct Line {
    spans: Range<usize>,
    bytes: Range<usize>,
    top: f32,
    bottom: f32,
    caret: Rect,
}

// 即时输入一次可能触发多轮布局。只为活动段落保留最近一次折行，选区和高亮仍逐帧绘制。
#[derive(Default)]
struct WrapCache {
    revision: u64,
    size: f32,
    width: f32,
    text: String,
    code: Vec<Range<usize>>,
    rows: Vec<Vec<hit::Piece>>,
}

impl WrapCache {
    fn update(&mut self, ui: &Ui<'_>, text: &str, code: &[Range<usize>], width: f32) {
        let revision = ui.font_system().revision();
        let size = ui.theme().font_size;
        if self.revision == revision
            && self.size == size
            && self.width == width
            && self.text == text
            && self.code == code
        {
            return;
        }
        self.revision = revision;
        self.size = size;
        self.width = width;
        text.clone_into(&mut self.text);
        code.clone_into(&mut self.code);
        self.rows = hit::layout(ui, text, hit::Content::Inline(code), width);
    }
}

struct Span<'a> {
    part: Fragment<'a>,
    font: Font,
    rect: Rect,
    top: f32,
    start: usize,
    formula: Option<Placed>,
    invalid: bool,
}

// CPUI 的画布文字按大写字母高度居中，和直接使用字体上升高度的基线不同。
pub(super) fn baseline(m: &Metrics) -> f32 {
    if m.cap_height > 0. {
        (m.ascent + m.descent + m.cap_height) / 2.
    } else {
        m.ascent
    }
}

impl<'a> Layout<'a> {
    pub fn editing(
        ui: &mut Ui<'_>,
        parts: &[Fragment<'a>],
        text: &'a str,
        code: &[Range<usize>],
    ) -> Self {
        let advance = (ui.theme().font_size * 1.5).round();
        let width = ui.available_width();
        if parts.iter().any(|part| part.math.is_some()) {
            return Self::formulas(ui, parts, width, advance, Align::Start);
        }
        let cache = ui.local("active-paragraph-wrap", Rc::<RefCell<WrapCache>>::default);
        let mut cached = cache.borrow_mut();
        cached.update(ui, text, code, width);
        Self::from_rows(
            ui,
            parts,
            Cow::Borrowed(text),
            &cached.rows,
            advance,
            Align::Start,
        )
    }

    pub fn live(ui: &mut Ui<'_>, parts: &[Fragment<'a>]) -> Self {
        let advance = (ui.theme().font_size * 1.5).round();
        Self::new(ui, parts, advance, Align::Start)
    }

    pub(super) fn new(ui: &mut Ui<'_>, parts: &[Fragment<'a>], advance: f32, align: Align) -> Self {
        if parts.iter().any(|p| p.math.is_some()) {
            let width = ui.available_width();
            return Self::formulas(ui, parts, width, advance, align);
        }
        let mut text = String::new();
        let mut code = Vec::new();
        for part in parts {
            let start = text.len();
            text.push_str(part.text);
            if part.code {
                hit::push_code(&mut code, start..text.len());
            }
        }
        let width = ui.available_width();
        let rows = hit::layout(ui, &text, hit::Content::Inline(&code), width);
        Self::from_rows(ui, parts, Cow::Owned(text), &rows, advance, align)
    }

    fn from_rows(
        ui: &mut Ui<'_>,
        parts: &[Fragment<'a>],
        text: Cow<'a, str>,
        rows: &[Vec<hit::Piece>],
        advance: f32,
        align: Align,
    ) -> Self {
        let width = ui.available_width();
        let fonts = ui.font_system();
        let size = ui.theme().font_size;
        let body = fonts.metrics(crate::style::body_font(size));
        let mono = fonts.metrics(Font::mono(code_size(size)));
        let offset = baseline(&body) - baseline(&mono);
        let line = (body.ascent + body.descent).ceil();
        let pad = code_size(size) * 0.2;
        let bg_height = (mono.ascent + mono.descent + 2. * pad).min(line);
        let bg_top = (baseline(&body) - mono.ascent - pad).clamp(0., line - bg_height);
        let advance = advance.max(line);
        let height = advance * rows.len().saturating_sub(1) as f32 + line;
        let mut spans = Vec::with_capacity(rows.len());
        let mut lines = Vec::with_capacity(rows.len());
        let mut row_start = 0;
        let mut backgrounds: Vec<Rect> = Vec::new();
        let (mut i, mut start) = (0, 0);
        for (row, pieces) in rows.iter().enumerate() {
            let y = row as f32 * advance;
            let first = spans.len();
            let end = pieces.last().map_or(row_start, |part| part.bytes.end);
            let ink = pieces.last().map_or(0., hit::Piece::end);
            let inset = hit::line_inset(align, width, ink);
            for piece in pieces {
                if let Some(bg) = &piece.background {
                    let bg = bg.start + inset..bg.end + inset;
                    // 制表位会切开测宽片段，但底色在同一行内连续。
                    if let Some(last) = backgrounds.last_mut()
                        && last.y == y + bg_top
                        && (last.right() - bg.start).abs() < 0.01
                    {
                        last.w = bg.end - last.x;
                    } else {
                        backgrounds.push(Rect::new(
                            bg.start,
                            y + bg_top,
                            bg.end - bg.start,
                            bg_height,
                        ));
                    }
                }
                let mut from = piece.bytes.start;
                let mut x = piece.left;
                while from < piece.bytes.end {
                    while start + parts[i].text.len() <= from {
                        start += parts[i].text.len();
                        i += 1;
                    }
                    let mut part = parts[i];
                    let to = (start + part.text.len()).min(piece.bytes.end);
                    part.text = &part.text[from - start..to - start];
                    let right = if to == piece.bytes.end {
                        piece.right
                    } else {
                        piece.left + fonts.measure(piece.font, &text[piece.bytes.start..to])
                    };
                    spans.push(Span {
                        part,
                        font: piece.font,
                        rect: Rect::new(x + inset, y, right - x, line),
                        top: y + if part.code { offset } else { 0. },
                        start: from,
                        formula: None,
                        invalid: false,
                    });
                    x = right;
                    from = to;
                }
            }
            // 同一帧的光标和绘制共用折行结果。硬换行占一个字节，软折行不占字节。
            lines.push(Line {
                spans: first..spans.len(),
                bytes: row_start..end,
                top: y,
                bottom: y + advance,
                caret: Rect::new(inset, y, 1., advance),
            });
            row_start = end + usize::from(text.as_bytes().get(end) == Some(&b'\n'));
        }
        Self {
            text,
            spans,
            backgrounds,
            height,
            lines,
            warning: None,
        }
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    // 选区已经在片段边界切开，直接复用公式和行内代码排版后的实际矩形。
    pub fn selected_rows(&self, selected: &Range<usize>) -> Vec<Rect> {
        self.lines
            .iter()
            .filter_map(|line| {
                let mut pieces = self.spans[line.spans.clone()].iter().filter(|s| {
                    s.start < selected.end && s.start + s.part.text.len() > selected.start
                });
                let mut rect = pieces.next()?.rect;
                if let Some(last) = pieces.next_back() {
                    rect.w = last.rect.right() - rect.x;
                }
                Some(rect)
            })
            .collect()
    }

    pub fn label(&self, ui: &mut Ui<'_>) -> Rect {
        ui.canvas(Sizing::FILL, self.height)
            .pointer_events_none()
            .aria_role(Role::Label)
            .aria_value(&self.text)
            .paint(|p| self.paint(p))
            .rect()
    }

    // 普通段落和单元格按完整行高居中。高亮后补回首尾各半行距，保持文字和边框位置。
    pub(super) fn with_leading(mut self, leading: f32) -> Self {
        let leading = leading.max(0.);
        self.height += leading;
        for span in &mut self.spans {
            span.rect.y += leading / 2.;
            span.top += leading / 2.;
        }
        self
    }

    pub(super) fn reading(&self, ui: &mut Ui<'_>) -> Option<String> {
        if !self.spans.iter().any(|s| s.part.target.is_some()) {
            self.label(ui);
            return None;
        }
        let area = ui
            .canvas(Sizing::FILL, self.height)
            .aria_role(Role::Label)
            .aria_value(&self.text)
            .paint(|p| self.paint(p));
        if !area.hovered() && !area.clicked() {
            return None;
        }
        let (x, y) = ui.pointer()?;
        let rect = area.rect();
        let span = self
            .spans
            .iter()
            .find(|s| s.rect.contains(x - rect.x, y - rect.y))?;
        let address = span.part.target?;
        ui.set_cursor(CursorIcon::Pointer);
        area.clicked().then(|| address.to_owned())
    }

    pub fn overlay(&self, ui: &mut Ui<'_>) {
        ui.canvas(Sizing::FILL, self.height)
            .pointer_events_none()
            .paint(|p| self.paint(p));
    }

    fn paint(&self, p: &mut Painter<'_>) {
        let theme = *p.theme();
        let code_bg = theme
            .foreground
            .alpha(if theme.is_dark() { 0.04 } else { 0.08 });
        for &rect in &self.backgrounds {
            p.rounded(rect, 4., code_bg);
        }
        for span in &self.spans {
            if let Some(bg) = span.part.background {
                p.rect(span.rect, bg);
            }
        }
        for span in &self.spans {
            let part = span.part;
            let rect = span.rect;
            let ink = if span.invalid {
                error_color(theme)
            } else if part.syntax {
                theme.muted_foreground.alpha(0.75)
            } else if part.target.is_some() {
                theme.accent
            } else {
                theme.foreground
            };
            if let Some(formula) = &span.formula {
                formula.paint(p, rect.x, span.top);
            } else if part.text != "\t" {
                let mut font = span.font;
                if part.italic {
                    font = font.italic();
                }
                if part.weight == Weight::Bold {
                    font = font.bold();
                }
                p.text(font, (rect.x, span.top), part.text, ink);
                if part.weight == Weight::Overprint {
                    p.text(font, (rect.x + 0.8, span.top), part.text, ink);
                }
            }
            if part.underline || part.target.is_some() {
                p.rect(Rect::new(rect.x, rect.bottom() - 2., rect.w, 1.), ink);
            }
            if part.strike {
                p.rect(Rect::new(rect.x, rect.y + rect.h * 0.52, rect.w, 1.), ink);
            }
        }
        if let Some(warning) = self.warning {
            p.text(
                Font::ui(theme.font_size_sm),
                (0., self.height - theme.font_size_sm * 1.6),
                warning,
                error_color(theme),
            );
        }
    }
}

fn error_color(theme: cpui::Theme) -> Color {
    Color::hex(if theme.is_dark() { 0xff958c } else { 0xb3261e })
}
