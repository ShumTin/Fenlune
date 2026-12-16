use cpui::accesskit::Role;
use cpui::{Font, Painter, Rect, Sizing, Ui};

use super::{Fragment, hit};
use crate::style::code_size;

// CPUI 的富文本只能给整段设置字号。含行内代码的段落改用命中测试的分行结果，
// 按正文基线绘制各片段，输入和剪贴板仍由原生文本框处理。
pub(crate) struct Layout<'a> {
    text: String,
    spans: Vec<Span<'a>>,
    height: f32,
}

struct Span<'a> {
    part: Fragment<'a>,
    font: Font,
    rect: Rect,
    top: f32,
}

impl<'a> Layout<'a> {
    pub fn live(ui: &mut Ui<'_>, parts: &[Fragment<'a>]) -> Self {
        let advance = (ui.theme().font_size * 1.5).round();
        Self::new(ui, parts, advance)
    }

    pub(super) fn new(ui: &mut Ui<'_>, parts: &[Fragment<'a>], advance: f32) -> Self {
        let mut text = String::new();
        let mut code = Vec::new();
        for part in parts {
            let start = text.len();
            text.push_str(part.text);
            if part.code && start < text.len() {
                code.push(start..text.len());
            }
        }
        let width = ui.available_width();
        let rows = hit::inline_layout(ui, &text, &code, width);
        let fonts = ui.font_system();
        let size = ui.theme().font_size;
        let body = fonts.metrics(Font::ui(size));
        let baseline = body.ascent - fonts.metrics(Font::mono(code_size(size))).ascent;
        let line = (body.ascent + body.descent).ceil();
        let advance = advance.max(line);
        let height = advance * rows.len().saturating_sub(1) as f32 + line;
        let mut spans = Vec::new();
        let (mut i, mut start) = (0, 0);
        for (row, pieces) in rows.into_iter().enumerate() {
            let y = row as f32 * advance;
            for piece in pieces {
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
                        rect: Rect::new(x, y, right - x, line),
                        top: y + if part.code { baseline } else { 0. },
                    });
                    x = right;
                    from = to;
                }
            }
        }
        Self {
            text,
            spans,
            height,
        }
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn label(&self, ui: &mut Ui<'_>) {
        ui.canvas(Sizing::FILL, self.height)
            .pointer_events_none()
            .aria_role(Role::Label)
            .aria_value(&self.text)
            .paint(|p| self.paint(p));
    }

    pub fn overlay(&self, ui: &mut Ui<'_>) {
        ui.canvas(Sizing::FILL, self.height)
            .pointer_events_none()
            .paint(|p| self.paint(p));
    }

    fn paint(&self, p: &mut Painter<'_>) {
        let theme = *p.theme();
        for span in &self.spans {
            let part = span.part;
            if let Some(bg) = part.background.or(part.code.then_some(theme.muted)) {
                p.rect(span.rect, bg);
            }
        }
        for span in &self.spans {
            let part = span.part;
            let rect = span.rect;
            let ink = if part.syntax {
                theme.muted_foreground.alpha(0.75)
            } else {
                theme.foreground
            };
            if part.text != "\t" {
                let font = if part.italic {
                    span.font.italic()
                } else {
                    span.font
                };
                p.text(font, (rect.x, span.top), part.text, ink);
                if part.bold && !part.code {
                    p.text(font, (rect.x + 0.8, span.top), part.text, ink);
                }
            }
            if part.link {
                p.rect(Rect::new(rect.x, rect.bottom() - 2., rect.w, 1.), ink);
            }
        }
    }
}
