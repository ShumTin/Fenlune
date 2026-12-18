use html5gum::{DefaultEmitter, StartTag, Token, Tokenizer};

use crate::editor::format::{HEADINGS, code_marker, inline_code};

use super::inline::{MarkerFont, Style, attr, image};
use super::{Markdown, table};

#[derive(Default)]
struct Element {
    tag: StartTag<()>,
    text: String,
    number: usize,
    word_list: Option<WordList>,
}

struct WordList {
    id: u32,
    end: usize,
}

#[derive(Default)]
struct Fragment {
    root: Element,
    stack: Vec<Element>,
    rich: bool,
    block: bool,
}

pub(super) fn convert(html: &str) -> Option<Markdown> {
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    let mut tokens = Tokenizer::new_with_emitter(html, emitter).flatten();
    let mut doc = Fragment::default();
    while let Some(token) = tokens.next() {
        match token {
            Token::StartTag(tag) => match tag.name.as_slice() {
                name if hidden(name) => skip(&mut tokens, &tag)?,
                b"br" => doc.current().text.push_str("  \n"),
                b"hr" => {
                    doc.block = true;
                    paragraph(&mut doc.current().text, "---");
                }
                b"img" => doc.current().text.push_str(&image(&tag)),
                b"input"
                    if attr(&tag, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) =>
                {
                    let mark = if attr(&tag, "checked").is_some() {
                        "[x] "
                    } else {
                        "[ ] "
                    };
                    doc.current().text.push_str(mark);
                }
                b"area" | b"base" | b"col" | b"embed" | b"input" | b"link" | b"meta" | b"param"
                | b"source" | b"track" | b"wbr" => {}
                b"pre" | b"code" => {
                    let (text, lang) = code(&mut tokens, &tag)?;
                    if tag.name == b"pre" {
                        // 只有代码着色外壳时仍优先使用原始文字和缩进。
                        let fence = code_marker(&text, 3);
                        let text = text.strip_suffix('\n').unwrap_or(&text);
                        paragraph(
                            &mut doc.current().text,
                            &format!("{fence}{lang}\n{text}\n{fence}"),
                        );
                    } else {
                        doc.current().text.push_str(&inline_code(&text).0);
                        doc.rich = true;
                    }
                }
                _ if !tag.self_closing => {
                    if doc.stack.len() >= 64 {
                        return None;
                    }
                    let number = attr(&tag, "start")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1);
                    doc.stack.push(Element {
                        tag,
                        number,
                        ..Element::default()
                    });
                }
                _ => {}
            },
            Token::EndTag(tag) => {
                if let Some(i) = doc.stack.iter().rposition(|e| e.tag.name == tag.name) {
                    doc.close_to(i)?;
                }
            }
            Token::String(bytes) => doc.current().append(std::str::from_utf8(&bytes).ok()?),
            _ => {}
        }
    }
    doc.close_to(0)?;
    let text = doc.root.text.trim();
    if text.is_empty() {
        return None;
    }
    if doc.block {
        Some(Markdown::Block(text.to_owned()))
    } else {
        doc.rich.then(|| Markdown::Inline(text.to_owned()))
    }
}

impl Fragment {
    fn current(&mut self) -> &mut Element {
        self.stack.last_mut().unwrap_or(&mut self.root)
    }

    // Word 有时用 Wingdings 字体中的小写 l 绘制圆点，只识别段首的列表标记。
    fn wingdings_bullet(&self, style: &Style) -> bool {
        let mut font = style.marker_font;
        for parent in self.stack.iter().rev() {
            if !parent.text.trim().is_empty() {
                return false;
            }
            let inherited = Style::of(&parent.tag);
            font = font.or(inherited.marker_font);
            match parent.tag.name.as_slice() {
                b"span" => {}
                b"p" => {
                    return inherited.word_list.is_some() && font == Some(MarkerFont::Wingdings);
                }
                _ => return false,
            }
        }
        false
    }

    fn close_to(&mut self, depth: usize) -> Option<()> {
        while self.stack.len() > depth {
            let element = self.stack.pop()?;
            let tag = &element.tag;
            let text = element.text.trim();
            match tag.name.as_slice() {
                b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                    self.block = true;
                    let prefix = HEADINGS[(tag.name[1] - b'1') as usize];
                    paragraph(&mut self.current().text, &format!("{prefix}{text}"));
                }
                b"p" | b"div" | b"o:p" => {
                    let style = Style::of(tag);
                    if let Some(id) = style.word_list
                        && let Some((marker, body)) = word_item(text)
                    {
                        self.block = true;
                        let styled = style.wrap(tag, body);
                        self.current().push_word_item(
                            id,
                            marker,
                            styled.as_deref().unwrap_or(body),
                        );
                        continue;
                    }
                    let styled = style.wrap(tag, text);
                    self.rich |= tag.name != b"div" || styled.is_some();
                    paragraph(&mut self.current().text, styled.as_deref().unwrap_or(text));
                }
                b"blockquote" => {
                    self.block = true;
                    paragraph(
                        &mut self.current().text,
                        &format!("> {}", text.replace('\n', "\n> ")),
                    );
                }
                b"ul" | b"ol" => {
                    self.block = true;
                    let parent = self.current();
                    if parent.tag.name == b"li" {
                        parent.text.truncate(parent.text.trim_end().len());
                        parent.text.push('\n');
                        parent.text.push_str(text);
                    } else {
                        paragraph(&mut parent.text, text);
                    }
                }
                b"li" => self.current().list_item(text),
                b"td" | b"th" => {
                    let row = &mut self.current().text;
                    row.push_str(&text.replace(['\n', '\t'], " "));
                    row.push('\t');
                }
                b"tr" => {
                    let table = &mut self.current().text;
                    table.push_str(element.text.strip_suffix('\t')?);
                    table.push('\n');
                }
                b"table" => {
                    self.block = true;
                    paragraph(&mut self.current().text, &table::render(&element.text)?);
                }
                _ => {
                    let style = Style::of(tag);
                    if style.word_marker && text == "l" && self.wingdings_bullet(&style) {
                        self.current().text.push_str("• ");
                        continue;
                    }
                    let styled = style.wrap(tag, &element.text);
                    self.rich |= styled.is_some();
                    self.current()
                        .text
                        .push_str(styled.as_deref().unwrap_or(&element.text));
                }
            }
        }
        Some(())
    }
}

impl Element {
    fn append(&mut self, text: &str) {
        if matches!(
            self.tag.name.as_slice(),
            b"tr" | b"thead" | b"tbody" | b"tfoot" | b"table"
        ) {
            return;
        }
        for c in text.chars() {
            if c.is_ascii_whitespace() || c == '\u{a0}' {
                if !self.text.ends_with([' ', '\n']) {
                    self.text.push(' ');
                }
            } else {
                if matches!(c, '\\' | '*' | '`' | '[' | ']') {
                    self.text.push('\\');
                }
                self.text.push(c);
            }
        }
    }

    fn list_item(&mut self, text: &str) {
        if self.tag.name == b"ol" {
            let number = self.number;
            self.number = number.saturating_add(1);
            self.push_item(&format!("{number}."), text);
        } else {
            self.push_item("-", text);
        }
    }

    // 只有同一列表的相邻段落才共用行距，避免跨过正文合并两个列表。
    fn push_word_item(&mut self, id: u32, marker: &str, text: &str) {
        let adjacent = self
            .word_list
            .as_ref()
            .is_some_and(|last| last.id == id && last.end == self.text.len());
        if !adjacent {
            separate(&mut self.text);
        }
        self.push_item(marker, text);
        self.word_list = Some(WordList {
            id,
            end: self.text.len(),
        });
    }

    fn push_item(&mut self, marker: &str, text: &str) {
        let indent = format!("\n{}", " ".repeat(marker.len() + 1));
        self.text.push_str(marker);
        self.text.push(' ');
        self.text.push_str(&text.replace('\n', &indent));
        self.text.push('\n');
    }
}

// 仅在 Word 列表段落中识别可见的项目符号或编号，保留选区原有的起始数字。
fn word_item(text: &str) -> Option<(&str, &str)> {
    let (marker, body) = text.split_once(char::is_whitespace)?;
    let marker = match marker {
        "·" | "•" | "●" | "○" | "■" | "\u{f0b7}" => "-",
        _ => {
            let digits = marker.strip_suffix(['.', ')'])?;
            if !(1..=9).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            marker
        }
    };
    Some((marker, body.trim_start()))
}

fn separate(out: &mut String) {
    out.truncate(out.trim_end().len());
    if !out.is_empty() {
        out.push_str("\n\n");
    }
}

fn paragraph(out: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    separate(out);
    out.push_str(text);
    out.push_str("\n\n");
}

fn hidden(name: &[u8]) -> bool {
    matches!(
        name,
        b"head" | b"script" | b"style" | b"noscript" | b"iframe" | b"object" | b"svg" | b"template"
    )
}

fn skip(tokens: &mut impl Iterator<Item = Token>, tag: &StartTag<()>) -> Option<()> {
    if !tag.self_closing {
        tokens.find(|t| matches!(t, Token::EndTag(end) if end.name == tag.name))?;
    }
    Some(())
}

fn code(tokens: &mut impl Iterator<Item = Token>, tag: &StartTag<()>) -> Option<(String, String)> {
    let mut text = String::new();
    let mut language = String::new();
    while let Some(token) = tokens.next() {
        match token {
            Token::String(bytes) => text.push_str(std::str::from_utf8(&bytes).ok()?),
            Token::StartTag(child) if hidden(&child.name) => skip(tokens, &child)?,
            Token::StartTag(child) if child.name == b"br" => text.push('\n'),
            Token::StartTag(child) if child.name == b"code" => {
                if let Some(lang) = attr(&child, "class")
                    .unwrap_or_default()
                    .split_whitespace()
                    .find_map(|c| c.strip_prefix("language-"))
                    && !lang.contains('`')
                {
                    lang.clone_into(&mut language);
                }
            }
            Token::EndTag(end) if end.name == tag.name => return Some((text, language)),
            _ => {}
        }
    }
    None
}
