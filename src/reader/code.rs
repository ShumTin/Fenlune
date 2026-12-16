use std::ops::Range;

use cpui::accesskit::Role;
use cpui::{Color, Font, Painter, Response, Sizing, Theme, Ui};
use winc_syntax::{MAX_LINE_CHARS, TokenKind, detect, find, highlight_line};

#[cfg(test)]
use super::Reader;
use super::{Block, Body, hit};
use crate::style::{CODE_SCALE, code_line_height, code_size};

#[derive(Debug, PartialEq)]
pub(super) struct Highlight {
    bytes: Range<usize>,
    kind: TokenKind,
}

pub(super) fn language_name(info: &str) -> &str {
    info.split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}'))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .trim_start_matches('.')
}

// 只在代码首次显示时分词。缓存字节范围，切换主题或折行不需要重新分析语法。
pub(super) fn highlight(name: &str, text: &str) -> Vec<Highlight> {
    if name.is_empty() {
        return Vec::new();
    }
    let key = if name.eq_ignore_ascii_case("pwsh") {
        "powershell"
    } else {
        name
    };
    let language = find(key).unwrap_or_else(|| detect(&format!("x.{key}")));
    if language.id == "text" {
        return Vec::new();
    }
    let mut state = language.start_state();
    let mut highlights = Vec::new();
    let mut chars = Vec::new();
    let mut offsets = Vec::new();
    let mut tokens = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let base = start;
        start += line.len() + 1;
        if line.len() > MAX_LINE_CHARS && line.chars().count() > MAX_LINE_CHARS {
            continue;
        }
        // Winc 的位置按字符计，CPUI 和文稿选区都按 UTF-8 字节计。
        chars.clear();
        offsets.clear();
        for (i, ch) in line.char_indices() {
            offsets.push(base + i);
            chars.push(ch);
        }
        offsets.push(base + line.len());
        state = highlight_line(language, &chars, state, &mut tokens);
        highlights.extend(tokens.iter().map(|t| Highlight {
            bytes: offsets[t.start]..offsets[t.end],
            kind: t.kind,
        }));
    }
    highlights
}

fn ink(theme: &Theme, kind: TokenKind) -> Color {
    let (light, dark) = match kind {
        TokenKind::Keyword => (0xb32c70, 0xfa99cd),
        TokenKind::String | TokenKind::Inserted => (0x187541, 0x66d88b),
        TokenKind::Function | TokenKind::Link => (0x896008, 0xe0de71),
        TokenKind::Number | TokenKind::Builtin | TokenKind::Type => (0x7044c2, 0xbd9bff),
        TokenKind::Attribute | TokenKind::Property | TokenKind::Variable => (0x007779, 0x64d6d4),
        TokenKind::Tag | TokenKind::Deleted => (0xbd3246, 0xff7880),
        TokenKind::Escape | TokenKind::Decorator | TokenKind::Warning => (0xa2500a, 0xe9a153),
        TokenKind::Comment | TokenKind::Separator => return theme.muted_foreground,
        _ => return theme.foreground,
    };
    Color::hex(if theme.is_dark() { dark } else { light })
}

#[test]
fn highlights_follow_utf8_ranges_and_multiline_comments_through_quote_prefixes() {
    let raw = "开头\n\n> ```rs {1,2}\n> /* 注释\n> 仍是注释 */ let x = \"中文🌙\";\n> ```";
    let reader = Reader::parse(raw);
    let block = reader.blocks.iter().find(|b| b.is_code()).unwrap();
    let source = block.highlighted_source(raw).unwrap();
    let runs = source
        .colors
        .iter()
        .map(|c| (&source.text[c.bytes.clone()], c.kind))
        .collect::<Vec<_>>();
    assert!(
        runs.contains(&("仍是注释 */", TokenKind::Comment)),
        "{runs:?}"
    );
    assert!(runs.contains(&("let", TokenKind::Keyword)), "{runs:?}");
    assert!(
        runs.contains(&("\"中文🌙\"", TokenKind::String)),
        "{runs:?}"
    );
}

#[test]
fn unknown_languages_and_long_lines_keep_their_text_without_guessing() {
    let code = "let n = 123;";
    for language in ["", "no-such-language", "text"] {
        assert!(highlight(language, code).is_empty());
    }
    let input = format!("{}\n{code}", "1".repeat(MAX_LINE_CHARS + 1));
    let tokens = highlight("rust", &input);
    assert!(tokens.iter().all(|t| t.bytes.start > MAX_LINE_CHARS));
    assert!(
        tokens
            .iter()
            .any(|t| t.kind == TokenKind::Number && &input[t.bytes.clone()] == "123")
    );
}

pub(crate) struct Source<'a> {
    text: &'a str,
    colors: Vec<Highlight>,
}

impl Block {
    // 编辑态显示围栏、引用和缩进。只把能精确对应到原文的颜色范围移过去。
    pub(crate) fn highlighted_source<'a>(&self, source: &'a str) -> Option<Source<'a>> {
        let Body::Code {
            language,
            text,
            spans,
            syntax,
        } = &self.body
        else {
            return None;
        };
        let marks = syntax.get_or_init(|| highlight(language_name(language), text));
        if marks.is_empty() {
            return None;
        }
        let mut colors = Vec::with_capacity(marks.len());
        let mut spans = spans.iter().peekable();
        for mark in marks {
            while spans
                .peek()
                .is_some_and(|s| s.visible.end <= mark.bytes.start)
            {
                spans.next();
            }
            let Some(s) = spans.peek() else { break };
            if s.visible.contains(&mark.bytes.start) && mark.bytes.end <= s.visible.end {
                let start = s.source.start + mark.bytes.start - s.visible.start;
                let end = start + mark.bytes.len();
                if source.get(start..end) == text.get(mark.bytes.clone()) {
                    colors.push(Highlight {
                        bytes: start - self.range.start..end - self.range.start,
                        kind: mark.kind,
                    });
                }
            }
        }
        Some(Source {
            text: &source[self.range.clone()],
            colors,
        })
    }
}

impl Source<'_> {
    pub(crate) fn overlay(&self, ui: &mut Ui<'_>, advance: f32) {
        let width = ui.available_width();
        let font = Font::mono(ui.theme().font_size);
        let rows = hit::layout(ui, self.text, hit::Content::Raw(font), width);
        let m = ui.font_system().metrics(font);
        let height = m.ascent + m.descent;
        let top = (height.ceil() - height) / 2.;
        ui.canvas(Sizing::FILL, advance * rows.len() as f32)
            .pointer_events_none()
            .paint(|p| paint(p, self.text, &self.colors, &rows, advance, top));
    }
}

// 同一个词可能跨越折行或制表位。沿着正文排版结果裁切颜色，不为不同颜色分别断行。
fn paint(
    p: &mut Painter<'_>,
    text: &str,
    colors: &[Highlight],
    rows: &[Vec<hit::Piece>],
    advance: f32,
    top: f32,
) {
    let mut marks = colors.iter().peekable();
    for (i, row) in rows.iter().enumerate() {
        let y = top + i as f32 * advance;
        for piece in row {
            if &text[piece.bytes.clone()] == "\t" {
                continue;
            }
            let mut x = piece.left;
            let mut from = piece.bytes.start;
            while from < piece.bytes.end {
                while marks.peek().is_some_and(|mark| mark.bytes.end <= from) {
                    marks.next();
                }
                let (end, kind) = match marks.peek() {
                    Some(mark) if mark.bytes.start <= from => (mark.bytes.end, mark.kind),
                    Some(mark) => (mark.bytes.start, TokenKind::Text),
                    None => (piece.bytes.end, TokenKind::Text),
                };
                let to = end.min(piece.bytes.end);
                let run = &text[from..to];
                p.text(piece.font, (x, y), run, ink(p.theme(), kind));
                x += p.measure(piece.font, run);
                from = to;
            }
        }
    }
}

fn label(ui: &mut Ui<'_>, text: &str, colors: &[Highlight]) -> Response {
    let theme = ui.theme();
    let font = Font::mono(theme.font_size);
    let width = ui.available_width();
    let rows = hit::layout(ui, text, hit::Content::Raw(font), width);
    let advance = code_line_height(theme);
    let m = ui.font_system().metrics(font);
    let top = (advance - m.ascent - m.descent) / 2.;
    ui.canvas(Sizing::FILL, rows.len() as f32 * advance)
        .pointer_events_none()
        .aria_role(Role::Label)
        .aria_value(text)
        .paint(|p| paint(p, text, colors, &rows, advance, top))
}

pub(super) fn show(ui: &mut Ui<'_>, name: &str, text: &str, colors: &[Highlight]) -> Response {
    let theme = ui.theme();
    let size = theme.font_size / theme.text_scale;
    let pad = theme.font_size / CODE_SCALE;
    let small = code_size(size).round();
    let width = ui.available_width();
    let name = name.to_ascii_lowercase();
    let label_width = ui
        .font_system()
        .measure(Font::mono(small * theme.text_scale), &name);
    let show_label =
        !name.is_empty() && name.len() <= 24 && width > 160. && label_width + 2. * pad < width;
    // 语言名不独占一行。仅在首行文字会碰到它时增加一点上边距。
    let first = text.split('\n').next().unwrap_or_default();
    let crowded = show_label
        && ui.font_system().measure(Font::mono(theme.font_size), first) + label_width + 2.5 * pad
            > width;
    let top = if crowded { 1.5 * pad } else { pad };
    ui.stack().w_fill().bg_muted().rounded(6).children(|ui| {
        let area = ui
            .column()
            .w_fill()
            .px(pad)
            .pt(top)
            .pb(pad)
            .children(|ui| label(ui, text, colors));
        if show_label {
            ui.column()
                .absolute()
                .right(pad * 0.75)
                .top(pad * 0.5)
                .children(|ui| {
                    ui.text(&name).mono().text_size(small).muted();
                });
        }
        area
    })
}
