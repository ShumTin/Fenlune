use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;

use cpui::{Color, Font, FontSystem, Painter, Rect, Ui};
use cpui_render::Renderer;

pub(super) use self::export::{Dimensions, Export};
pub(super) use self::layout::MathBox;

mod export;
mod layout;
mod parse;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    Inline,
    Display,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Expression<'a> {
    pub mode: Mode,
    pub tex: &'a str,
}

// Markdown 会把“$5–$10”中的第二个美元符号当成结束标记。
pub(super) fn currency_range(source: &str, span: &Range<usize>) -> bool {
    if !source
        .as_bytes()
        .get(span.end)
        .is_some_and(u8::is_ascii_digit)
    {
        return false;
    }
    let tex = Mode::Inline.tex(&source[span.clone()]);
    let Some(amount) = tex.strip_suffix(['-', '–', '—', '~', '～', '到', '至', '、', '，'])
    else {
        return false;
    };
    amount.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && amount
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b',' | b'.'))
}

impl Mode {
    pub(super) fn tex(self, raw: &str) -> &str {
        let marker = match self {
            Self::Inline => "$",
            Self::Display => "$$",
        };
        raw.strip_prefix(marker)
            .and_then(|s| s.strip_suffix(marker))
            .unwrap_or(raw)
            .trim()
    }
}

enum Stroke {
    Line(f32, f32, f32, f32),
}

enum Item {
    Text {
        x: f32,
        baseline: f32,
        offset: f32,
        text: String,
        face: Font,
        color: Color,
    },
    Fill {
        rect: Rect,
        radius: f32,
        color: Color,
    },
    Path {
        lines: Vec<Stroke>,
        width: f32,
        color: Color,
    },
}

impl Item {
    fn path(lines: Vec<Stroke>, width: f32, color: Color) -> Self {
        Self::Path {
            lines,
            width,
            color,
        }
    }

    fn moved(mut self, dx: f32, dy: f32) -> Self {
        match &mut self {
            Self::Text { x, baseline, .. } => {
                *x += dx;
                *baseline += dy;
            }
            Self::Fill { rect, .. } => {
                rect.x += dx;
                rect.y += dy;
            }
            Self::Path { lines, .. } => {
                for Stroke::Line(x0, y0, x1, y1) in lines {
                    *x0 += dx;
                    *x1 += dx;
                    *y0 += dy;
                    *y1 += dy;
                }
            }
        }
        self
    }
}

impl MathBox {
    pub(super) fn paint(&self, p: &mut Painter<'_>, left: f32, base: f32, scale: f32) {
        for item in &self.items {
            match item {
                Item::Text {
                    x,
                    baseline,
                    offset,
                    text,
                    face,
                    color,
                } => {
                    let mut face = *face;
                    face.size *= scale;
                    p.text(
                        face,
                        (left + x * scale, base + (baseline - offset) * scale),
                        text,
                        *color,
                    );
                }
                Item::Fill {
                    rect,
                    radius,
                    color,
                } => {
                    let r = Rect::new(
                        left + rect.x * scale,
                        base + rect.y * scale,
                        rect.w * scale,
                        rect.h * scale,
                    );
                    p.rounded(r, radius * scale, *color);
                }
                Item::Path {
                    lines,
                    width,
                    color,
                } => {
                    for Stroke::Line(x0, y0, x1, y1) in lines {
                        p.line(
                            (left + x0 * scale, base + y0 * scale),
                            (left + x1 * scale, base + y1 * scale),
                            width * scale,
                            *color,
                        );
                    }
                }
            }
        }
    }
}

const BACKGROUND: Color = Color::hex(0xffffff);
const NO_FONT: &str = "无法加载数学字体，已保留源码";
const TOO_LARGE: &str = "公式尺寸过大，已保留源码";
const SCALE: f32 = 3.;

fn measure(
    renderer: &mut Renderer,
    mode: Mode,
    tex: &str,
    size: f32,
    color: Color,
) -> Result<MathBox, &'static str> {
    let node = parse::parse(tex)?;
    let mut result = MathBox::default();
    // 只借用绘制帧的字形测量能力，屏幕上保留文字和线条，按实际缩放比例绘制。
    renderer.draw_transparent(1., 1., |frame| {
        result = layout::layout(frame, &node, size, mode, color);
    });
    if result.w <= 0. || result.items.is_empty() {
        return Err("公式没有可显示的内容");
    }
    if result.asc + result.desc > 4096. || result.w > 16384. {
        return Err(TOO_LARGE);
    }
    Ok(result)
}

type Measured = Result<Rc<MathBox>, &'static str>;

struct Cached {
    tex: String,
    mode: Mode,
    size: f32,
    color: Color,
    result: Measured,
}

#[derive(Default)]
struct Cache {
    revision: u64,
    renderer: Option<Renderer>,
    entries: VecDeque<Cached>,
}

impl Cache {
    fn get(
        &mut self,
        fonts: &FontSystem,
        mode: Mode,
        tex: &str,
        size: f32,
        color: Color,
    ) -> Measured {
        if tex.len() > 8192 {
            return Err(TOO_LARGE);
        }
        if self.renderer.is_none() {
            self.renderer = Renderer::offscreen(1., 1., SCALE, BACKGROUND).ok();
        }
        let renderer = self.renderer.as_mut().ok_or(NO_FONT)?;
        if self.revision != fonts.revision() {
            self.entries.clear();
            renderer.set_font_system(fonts.clone());
            self.revision = fonts.revision();
        }
        if let Some(entry) = self.entries.iter().find(|entry| {
            entry.mode == mode && entry.size == size && entry.color == color && entry.tex == tex
        }) {
            return entry.result.clone();
        }
        let result = measure(renderer, mode, tex, size, color).map(Rc::new);
        if result.as_ref().is_ok_and(|b| b.items.len() > 512) {
            return result;
        }
        if self.entries.len() >= 128 {
            self.entries.pop_front();
        }
        self.entries.push_back(Cached {
            tex: tex.into(),
            mode,
            size,
            color,
            result: result.clone(),
        });
        result
    }
}

thread_local! {
    static CACHE:RefCell<Cache> = RefCell::new(Cache::default());
}

pub(super) fn screen(ui: &Ui<'_>, formula: Expression<'_>) -> Measured {
    let theme = ui.theme();
    CACHE.with_borrow_mut(|cache| {
        cache.get(
            ui.font_system(),
            formula.mode,
            formula.tex,
            theme.font_size,
            theme.foreground,
        )
    })
}
