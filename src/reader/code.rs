use std::ops::Range;

use cpui::accesskit::Role;
use cpui::{Color, Font, Painter, Rect, Response, Sizing, Theme, Ui};
use winc_syntax::{Language, MAX_LINE_CHARS, TokenKind, detect, find, highlight_line};

use self::Kind::{Operator, Punctuation, Token};
#[cfg(test)]
use super::Reader;
use super::{Block, Body, TextHighlight, hit};
use crate::style::{CODE_SCALE, code_line_height, code_size};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Token(TokenKind),
    Operator,
    Punctuation,
}

#[derive(Debug, PartialEq)]
pub(super) struct Highlight {
    bytes: Range<usize>,
    kind: Kind,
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
    let key = match name.to_ascii_lowercase().as_str() {
        "pwsh" => "powershell",
        "console" => "shell",
        "golang" => "go",
        "objc" => "objective-c",
        "docker" => "dockerfile",
        "make" => "makefile",
        "terraform" => "hcl",
        _ => name,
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
    // Winc 不单列运算符。只在未标记区间补色，保留字符串和注释的原色。
    let symbols = matches!(
        language.id,
        "javascript"
            | "typescript"
            | "rust"
            | "python"
            | "powershell"
            | "go"
            | "c"
            | "cpp"
            | "java"
            | "kotlin"
            | "swift"
            | "csharp"
    );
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
        let mut from = base;
        for token in &tokens {
            let bytes = offsets[token.start]..offsets[token.end];
            if symbols && from < bytes.start {
                mark_symbols(language, text, from..bytes.start, &mut highlights);
            }
            from = bytes.end;
            // 字符串中的反斜杠转义沿用字符串颜色。标记语言中的实体仍保留独立配色。
            let kind = match token.kind {
                TokenKind::Escape if chars[token.start] == '\\' => TokenKind::String,
                kind => kind,
            };
            highlights.push(Highlight {
                bytes,
                kind: Token(kind),
            });
        }
        if symbols && from < base + line.len() {
            mark_symbols(language, text, from..base + line.len(), &mut highlights);
        }
    }
    highlights
}

fn mark_symbols(language: &Language, text: &str, range: Range<usize>, marks: &mut Vec<Highlight>) {
    let letter = |c: char| c.is_alphabetic() || c == '_';
    for (offset, byte) in text[range.clone()].bytes().enumerate() {
        let at = range.start + offset;
        // Get-Process 可能被分词器拆开，判断名称中的连字符要看原文两侧。
        if byte == b'-'
            && language.name_chars.contains(&'-')
            && text[..at].ends_with(letter)
            && text[at + 1..].starts_with(letter)
        {
            continue;
        }
        let kind = if b"+-*/%=!<>&|^~?".contains(&byte) {
            Operator
        } else if b"()[]{},.;:".contains(&byte) {
            Punctuation
        } else {
            continue;
        };
        if let Some(last) = marks.last_mut()
            && last.kind == kind
            && last.bytes.end == at
        {
            last.bytes.end += 1;
        } else {
            marks.push(Highlight {
                bytes: at..at + 1,
                kind,
            });
        }
    }
}

fn ink(theme: &Theme, kind: Kind) -> Color {
    let (light, dark) = match kind {
        Token(TokenKind::Keyword) => (0xb32c70, 0xfa99cd),
        Token(TokenKind::String | TokenKind::Inserted) => (0x187541, 0x66d88b),
        Token(TokenKind::Function | TokenKind::Link) => (0x896008, 0xe0de71),
        Token(TokenKind::Number | TokenKind::Builtin | TokenKind::Type) => (0x7044c2, 0xbd9bff),
        Token(TokenKind::Attribute | TokenKind::Property | TokenKind::Variable) => {
            (0x007779, 0x64d6d4)
        }
        Operator | Token(TokenKind::Tag | TokenKind::Deleted) => (0xbd3246, 0xff7880),
        Token(TokenKind::Escape | TokenKind::Decorator | TokenKind::Warning) => {
            (0xa2500a, 0xe9a153)
        }
        Punctuation | Token(TokenKind::Comment | TokenKind::Separator) => {
            return theme.muted_foreground;
        }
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
        runs.contains(&("仍是注释 */", Token(TokenKind::Comment))),
        "{runs:?}"
    );
    assert!(
        runs.contains(&("let", Token(TokenKind::Keyword))),
        "{runs:?}"
    );
    assert!(
        runs.contains(&("\"中文🌙\"", Token(TokenKind::String))),
        "{runs:?}"
    );
}

#[test]
fn language_rules_color_command_prefixes_without_splitting_windows_paths() {
    let code = r#"cargo run --release --locked -- "D:\笔记\月光 -- 草稿.md""#;
    let path = code.find('"').unwrap();
    for lang in [
        "javascript",
        "JS",
        "ts",
        "powershell",
        "pwsh",
        "ps1",
        "bash",
        "console",
    ] {
        let marks = highlight(lang, code);
        let operators: Vec<_> = marks
            .iter()
            .filter(|m| m.kind == Operator)
            .map(|m| &code[m.bytes.clone()])
            .collect();
        if matches!(lang, "bash" | "console") {
            assert!(operators.is_empty(), "{lang}");
        } else {
            assert_eq!(operators, ["--"; 3], "{lang}");
        }
        for (i, _) in code[path..].char_indices() {
            let mark = marks
                .iter()
                .find(|m| m.bytes.contains(&(path + i)))
                .unwrap();
            assert_eq!(mark.kind, Token(TokenKind::String), "{lang} {i}");
        }
    }
}

#[test]
fn powershell_dashes_distinguish_options_from_names_strings_and_comments() {
    let code = r"Get-ChildItem -Path 'D:\草稿-1' # --说明
Get-Process
ForEach-Object
cargo run --no-default-features
5-2";
    let marks = highlight("PowerShell", code);
    let dashes: Vec<_> = marks
        .iter()
        .filter(|m| m.kind == Operator)
        .map(|m| (m.bytes.start, &code[m.bytes.clone()]))
        .collect();
    assert_eq!(
        dashes,
        [
            (code.find("-Path").unwrap(), "-"),
            (code.find("--no").unwrap(), "--"),
            (code.rfind('-').unwrap(), "-"),
        ]
    );
}

#[test]
fn javascript_operators_do_not_leak_into_strings_or_comments() {
    let code = r#"const msg = "a + b"; // x -- y"#;
    let marks = highlight("js", code);
    assert_eq!(marks, highlight("JavaScript", code));
    let ops: Vec<_> = marks
        .iter()
        .filter(|m| m.kind == Operator)
        .map(|m| &code[m.bytes.clone()])
        .collect();
    assert_eq!(ops, ["="]);
    assert!(
        marks
            .iter()
            .any(|m| m.kind == Token(TokenKind::Keyword) && &code[m.bytes.clone()] == "const")
    );
    assert!(!highlight("py", code).iter().any(|m| m.bytes.contains(&0)));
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
            .any(|t| t.kind == Token(TokenKind::Number) && &input[t.bytes.clone()] == "123")
    );
}

pub(crate) struct Source<'a> {
    text: &'a str,
    colors: Vec<Highlight>,
}

impl Block {
    // 编辑态显示围栏、引用和缩进。只把能精确对应到原文的颜色范围移过去。
    pub(crate) fn highlighted_source<'a>(&self, source: &'a str) -> Option<Source<'a>> {
        if self.is_html() {
            let text = source.get(self.range.clone())?;
            return Some(Source {
                text,
                colors: highlight("html", text),
            });
        }
        let Body::Code(code) = &self.body else {
            return None;
        };
        let marks = code
            .syntax
            .get_or_init(|| highlight(language_name(&code.language), &code.text));
        if marks.is_empty() {
            return None;
        }
        let mut colors = Vec::with_capacity(marks.len());
        let mut spans = code.spans.iter().peekable();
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
                if source.get(start..end) == code.text.get(mark.bytes.clone()) {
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
                    Some(mark) => (mark.bytes.start, Token(TokenKind::Text)),
                    None => (piece.bytes.end, Token(TokenKind::Text)),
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

// 沿用语法着色的折行和制表位，只在文字下面画查找底色。
fn paint_highlights(
    p: &mut Painter<'_>,
    text: &str,
    rows: &[Vec<hit::Piece>],
    advance: f32,
    highlights: &[TextHighlight],
) {
    for (i, row) in rows.iter().enumerate() {
        for piece in row {
            for hit in TextHighlight::overlapping(highlights, &piece.bytes) {
                let x = |at: usize| {
                    if at >= piece.bytes.end {
                        piece.right
                    } else {
                        let start = piece.bytes.start;
                        piece.left + p.measure(piece.font, &text[start..at.max(start)])
                    }
                };
                let left = x(hit.range.start);
                let width = x(hit.range.end) - left;
                p.rect(
                    Rect::new(left, i as f32 * advance, width, advance),
                    hit.color,
                );
            }
        }
    }
}

// 历史对比沿用代码的折行与底色，原文只排版一次，行内差异不会改变字间距。
pub(crate) fn source_line(ui: &mut Ui<'_>, text: &str, highlights: &[TextHighlight]) {
    label(ui, text, &[], highlights);
}

fn label(
    ui: &mut Ui<'_>,
    text: &str,
    colors: &[Highlight],
    highlights: &[TextHighlight],
) -> Response {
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
        .paint(|p| {
            if !highlights.is_empty() {
                paint_highlights(p, text, &rows, advance, highlights);
            }
            paint(p, text, colors, &rows, advance, top);
        })
}

pub(super) fn show(
    ui: &mut Ui<'_>,
    name: &str,
    text: &str,
    colors: &[Highlight],
    highlights: &[TextHighlight],
) -> Response {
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
            .children(|ui| label(ui, text, colors, highlights));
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
