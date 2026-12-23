use std::ops::Range;
use std::sync::Arc;

use cpui::Align;
use html5gum::{DefaultEmitter, StartTag, Token, Tokenizer};
use pulldown_cmark::HeadingLevel;

use crate::document::images;

use super::picture::HtmlImage;
use super::{Block, Body, Picture, Run, Style, links, source_lines};

pub(super) mod inline;

type Tag = StartTag<usize>;

fn attr<'a>(tag: &'a Tag, name: &str) -> Option<&'a str> {
    std::str::from_utf8(&tag.attributes.get(name.as_bytes())?.value).ok()
}

fn property<'a>(tag: &'a Tag, name: &str) -> Option<&'a str> {
    attr(tag, "style")?
        .split(';')
        .filter_map(|s| s.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

fn align(tag: &Tag, inherited: Align) -> Align {
    let value = property(tag, "text-align")
        .or_else(|| attr(tag, "align"))
        .unwrap_or("");
    match value.trim().to_ascii_lowercase().as_str() {
        "center" => Align::Center,
        "right" => Align::End,
        "left" => Align::Start,
        _ if tag.name == b"center" => Align::Center,
        _ => inherited,
    }
}

fn pixels(value: &str) -> Option<u32> {
    value
        .trim()
        .trim_end_matches("px")
        .parse()
        .ok()
        .filter(|n| (1..=32768).contains(n))
}

fn image_url(url: &str) -> Option<&str> {
    let url = url.trim();
    (images::remote_url(url).is_some() || images::decoded_path(url).is_some()).then_some(url)
}

#[derive(Default)]
struct Sources {
    light: Option<String>,
    dark: Option<String>,
}

impl Sources {
    fn add(&mut self, tag: &Tag) {
        let Some(src) = attr(tag, "srcset")
            .and_then(|s| s.split(',').next()?.split_ascii_whitespace().next())
            .and_then(image_url)
        else {
            return;
        };
        let media = attr(tag, "media").unwrap_or("").to_ascii_lowercase();
        match media.split_ascii_whitespace().collect::<String>().as_str() {
            "(prefers-color-scheme:dark)" => {
                self.dark.get_or_insert_with(|| src.to_owned());
            }
            "(prefers-color-scheme:light)" | "" => {
                self.light.get_or_insert_with(|| src.to_owned());
            }
            _ => {}
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Format {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    marked: bool,
    pub(super) link: Option<Arc<str>>,
}

impl Format {
    fn open(&mut self, tag: &Tag) -> Option<()> {
        match tag.name.as_slice() {
            b"strong" | b"b" => self.bold = true,
            b"em" | b"i" => self.italic = true,
            b"del" | b"s" | b"strike" => self.strike = true,
            b"code" | b"kbd" | b"tt" => self.code = true,
            b"mark" => self.marked = true,
            b"a" if self.link.is_none() => {
                self.link = attr(tag, "href")
                    .map(str::trim)
                    .filter(|url| links::safe_link(url))
                    .map(Arc::from);
            }
            b"span" => {}
            _ => return None,
        }
        Some(())
    }

    fn apply(&self, run: &mut Run) {
        run.bold |= self.bold;
        run.italic |= self.italic;
        run.strike |= self.strike;
        run.marked |= self.marked;
        if self.code && run.style == Style::Plain {
            run.style = Style::Code;
        }
        if run.target.is_none() && self.link.is_some() {
            run.target = self.link.clone();
            run.link = true;
        }
    }

    fn picture(
        &self,
        tag: &Tag,
        span: Range<usize>,
        sources: Sources,
        parent: Align,
    ) -> Option<Picture> {
        let target = sources
            .light
            .or_else(|| attr(tag, "src").and_then(image_url).map(str::to_owned))?;
        let width = property(tag, "width")
            .or_else(|| attr(tag, "width"))
            .unwrap_or("")
            .trim();
        let height = property(tag, "height")
            .or_else(|| attr(tag, "height"))
            .and_then(pixels);
        let percent = width
            .strip_suffix('%')
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|n| *n > 0. && n.is_finite())
            .map(|n| n.min(100.) / 100.);
        let html = HtmlImage {
            dark: sources.dark,
            link: self.link.clone(),
            height,
            percent,
            align: align(tag, parent),
        };
        Some(Picture::from_html(
            span,
            attr(tag, "alt").unwrap_or("").into(),
            target,
            pixels(width),
            html,
        ))
    }
}

#[derive(Clone)]
struct Context {
    format: Format,
    align: Align,
    heading: Option<HeadingLevel>,
}

fn container(name: &[u8]) -> bool {
    matches!(
        name,
        b"div" | b"center" | b"p" | b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6"
    )
}

// 单个 Markdown 的 HTML 块可能包含多段。只在真实换行处切开，保证即时编辑的源码范围互不重叠。
struct Flow<'a> {
    source: &'a str,
    range: Range<usize>,
    blocks: Vec<Block>,
    context: Context,
    previous: usize,
    boundary: bool,
    space: Option<Range<usize>>,
}

impl Flow<'_> {
    fn separate(&mut self) {
        self.boundary = true;
        self.space = None;
    }

    fn prepare(&mut self, span: &Range<usize>) -> Option<&mut Block> {
        let mut start = self.range.start;
        let mut new = self.blocks.is_empty();
        if let Some(last) = self.blocks.last_mut()
            && self.boundary
        {
            let gap = self.source.get(self.previous..span.start)?;
            if let Some(i) = gap.find('\n') {
                start = self.previous + i + 1;
                last.range.end = start - 1;
                if self.source[..last.range.end].ends_with('\r') {
                    last.range.end -= 1;
                }
                new = true;
            } else if let Body::Prose(_, runs) = &mut last.body
                && !runs.is_empty()
            {
                runs.push(Run::plain(self.previous..span.start, "\n".into()));
            }
        }
        if new {
            self.blocks.push(Block {
                range: start..self.range.end,
                bullet: None,
                inline: Vec::new(),
                pictures: Vec::new(),
                html_align: Some(self.context.align),
                body: Body::Prose(self.context.heading, Vec::new()),
                depth: 0,
                marker: None,
                quotes: 0,
            });
        }
        self.previous = span.end;
        self.boundary = false;
        self.blocks.last_mut()
    }

    fn text(&mut self, span: Range<usize>, value: String) -> Option<()> {
        let mut run = Run::plain(span.clone(), value);
        self.context.format.apply(&mut run);
        let space = self.space.take();
        let block = self.prepare(&span)?;
        let Body::Prose(_, runs) = &mut block.body else {
            return None;
        };
        if let Some(space) = space
            && runs.last().is_some_and(|r| !r.text.ends_with('\n'))
        {
            runs.push(Run::plain(space, " ".into()));
        }
        runs.push(run);
        Some(())
    }

    fn words(&mut self, span: Range<usize>, text: &str) -> Option<()> {
        let raw = self.source.get(span.clone())?;
        let blank = |c: char| matches!(c, ' ' | '\n' | '\r' | '\t' | '\x0c');
        let trimmed = text.trim_matches(blank);
        if trimmed.is_empty() {
            self.space = Some(span);
            return Some(());
        }
        let start = span.end - raw.trim_start_matches(blank).len();
        let end = span.start + raw.trim_end_matches(blank).len();
        if start > span.start {
            self.space = Some(span.start..start);
        }
        let visible = trimmed
            .split(blank)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.text(start..end, visible)?;
        if end < span.end {
            self.space = Some(end..span.end);
        }
        Some(())
    }
}

// 仅将已知结构映射成原生段落。无法配对、超出限制或包含未知结构时整块显示原文。
pub(super) fn blocks(source: &str, range: Range<usize>) -> Option<Vec<Block>> {
    let raw = source.get(range.clone())?;
    let mut flow = Flow {
        source,
        range: source_lines(source, range.clone())?,
        blocks: Vec::new(),
        context: Context {
            format: Format::default(),
            align: Align::Start,
            heading: None,
        },
        previous: range.start,
        boundary: false,
        space: None,
    };
    let mut stack = Vec::new();
    let mut sources = None;
    let offset = |span: html5gum::Span| range.start + span.start..range.start + span.end;
    let emitter = DefaultEmitter::<usize>::new_with_span();
    for token in Tokenizer::new_with_emitter(raw, emitter) {
        match token.ok()? {
            Token::StartTag(tag) => {
                let span = offset(tag.span);
                let name = tag.name.as_slice();
                match name {
                    b"br" => {
                        flow.space = None;
                        flow.text(span, "\n".into())?;
                        continue;
                    }
                    b"img" => {
                        let image = flow.context.format.picture(
                            &tag,
                            span.clone(),
                            sources.take().unwrap_or_default(),
                            flow.context.align,
                        )?;
                        flow.space = None;
                        flow.prepare(&span)?.pictures.push(image);
                        continue;
                    }
                    b"source" => {
                        sources.as_mut()?.add(&tag);
                        continue;
                    }
                    _ => {}
                }
                if stack.len() >= 64 || tag.self_closing {
                    return None;
                }
                stack.push((tag.name.clone(), flow.context.clone()));
                if container(name) {
                    flow.separate();
                    flow.context.align = align(&tag, flow.context.align);
                    if let [b'h', level] = name {
                        flow.context.heading = HeadingLevel::try_from((level - b'0') as usize).ok();
                    }
                } else if name == b"picture" && sources.is_none() {
                    sources = Some(Sources::default());
                } else {
                    flow.context.format.open(&tag)?;
                }
            }
            Token::EndTag(tag) => {
                let (name, context) = stack.pop()?;
                if name != tag.name {
                    return None;
                }
                if container(&name) {
                    flow.separate();
                }
                if name == b"picture" {
                    sources = None;
                }
                flow.context = context;
            }
            Token::String(text) => {
                flow.words(offset(text.span), std::str::from_utf8(&text.value).ok()?)?;
            }
            Token::Comment(_) => {}
            _ => return None,
        }
    }
    (stack.is_empty() && !flow.blocks.is_empty()).then_some(flow.blocks)
}
