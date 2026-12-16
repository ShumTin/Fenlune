use std::iter::Peekable;
use std::ops::Range;

use cpui::{Element, Response, RichText, Ui};
use pulldown_cmark::{
    CodeBlockKind, Event, HeadingLevel, OffsetIter, Options, Parser, Tag, TagEnd,
};

pub(crate) mod hit;
#[path = "pdf.rs"]
pub(crate) mod pdf;

#[cfg(test)]
mod tests;

pub(crate) struct Reader {
    pub(crate) blocks: Vec<Block>,
}

pub(crate) struct Block {
    pub(crate) range: Range<usize>,
    body: Body,
    depth: usize,
    marker: Option<String>,
    quotes: usize,
}

enum Body {
    Prose(Option<HeadingLevel>, Vec<Run>),
    Code { language: String, text: String },
    Literal(String),
    Rule,
}

struct Run {
    span: Range<usize>,
    text: String,
    bold: bool,
    italic: bool,
    style: Style,
}

#[derive(PartialEq)]
enum Style {
    Plain,
    Code,
    Destination,
}

pub(crate) struct Heading {
    pub offset: usize,
    pub level: usize,
    pub title: String,
}

fn events(source: &str) -> Peekable<OffsetIter<'_>> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_MATH;
    Parser::new_ext(source, options)
        .into_offset_iter()
        .peekable()
}

// 大纲沿用阅读视图的标题解析，不为普通段落构造排版数据。
pub(crate) fn outline(source: &str) -> Vec<Heading> {
    let mut events = events(source);
    let mut headings = Vec::new();
    while let Some((event, mut range)) = events.next() {
        if !matches!(event, Event::Start(Tag::Heading { .. })) {
            continue;
        }
        if let Some(Body::Prose(Some(level), runs)) = prose(source, event, &mut range, &mut events)
            && let Some(line) = source_lines(source, range)
        {
            let title: String = runs
                .iter()
                .filter(|run| run.style != Style::Destination)
                .map(|run| run.text.as_str())
                .collect();
            headings.push(Heading {
                offset: line.start,
                level: level as usize,
                title: title.replace(['\n', '\r'], " "),
            });
        }
    }
    headings
}

impl Reader {
    pub(crate) fn parse(source: &str) -> Self {
        if let Some(blocks) = Self::parse_blocks(source)
            && !blocks.is_empty()
        {
            return Self { blocks };
        }
        // 偏移不可信时整篇显示原文，禁止即时视图用不完整的范围替换源码。
        let body = if source.trim().is_empty() {
            Body::Prose(None, Vec::new())
        } else {
            Body::Literal(source.to_owned())
        };
        Self {
            blocks: vec![Block {
                range: 0..source.len(),
                body,
                depth: 0,
                marker: None,
                quotes: 0,
            }],
        }
    }

    fn parse_blocks(source: &str) -> Option<Vec<Block>> {
        let mut events = events(source);
        let mut blocks = Vec::new();
        let mut lists = Vec::new();
        let mut marker = None;
        let mut quotes = 0;
        let mut previous_end = 0;
        while let Some((event, mut range)) = events.next() {
            let body = match event {
                Event::Start(Tag::List(first)) => {
                    lists.push(first);
                    continue;
                }
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                    continue;
                }
                Event::Start(Tag::Item) => {
                    marker = Some(match lists.last_mut() {
                        Some(Some(number)) => {
                            let label = format!("{number}.");
                            *number += 1;
                            label
                        }
                        _ => "•".into(),
                    });
                    continue;
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    quotes += 1;
                    continue;
                }
                Event::End(TagEnd::BlockQuote(_)) => {
                    quotes -= 1;
                    continue;
                }
                Event::End(TagEnd::Item) if marker.is_some() => Body::Prose(None, Vec::new()),
                Event::End(_) => continue,
                Event::Start(Tag::CodeBlock(kind)) => code_block(kind, &mut events),
                Event::Start(tag @ (Tag::Table(_) | Tag::HtmlBlock)) => {
                    let end = tag.to_end();
                    events.find(|(event, _)| *event == Event::End(end));
                    Body::Literal(
                        source
                            .get(range.clone())?
                            .trim_end_matches(['\n', '\r'])
                            .into(),
                    )
                }
                Event::Rule => Body::Rule,
                first => prose(source, first, &mut range, &mut events)?,
            };
            let range = source_lines(source, range)?;
            if range.start < previous_end {
                return None;
            }
            previous_end = range.end;
            blocks.push(Block {
                range,
                body,
                depth: lists.len(),
                marker: marker.take(),
                quotes,
            });
        }
        Some(blocks)
    }

    pub(crate) fn block_at(&self, offset: usize) -> usize {
        self.blocks
            .partition_point(|block| block.range.start <= offset)
            .saturating_sub(1)
    }
}

// 紧凑列表不产生段落事件。只扩展到所在行，保留缩进和列表标记，不吞掉子项。
fn source_lines(source: &str, range: Range<usize>) -> Option<Range<usize>> {
    let start = source
        .get(..range.start)?
        .rfind(['\n', '\r'])
        .map_or(0, |i| i + 1);
    let content = source.get(range.clone())?.trim_end_matches(['\n', '\r']);
    let end = range.start + content.len();
    let suffix = source.get(end..)?;
    let end = suffix.find(['\n', '\r']).map_or(source.len(), |i| end + i);
    Some(start..end)
}

fn code_block(kind: CodeBlockKind<'_>, events: &mut Peekable<OffsetIter<'_>>) -> Body {
    let language = match kind {
        CodeBlockKind::Fenced(info) => info.into_string(),
        CodeBlockKind::Indented => String::new(),
    };
    let mut text = String::new();
    for (event, _) in events.by_ref() {
        match event {
            Event::Text(line) => text.push_str(&line),
            Event::End(TagEnd::CodeBlock) => break,
            _ => {}
        }
    }
    Body::Code { language, text }
}

fn is_inline(event: &Event<'_>) -> bool {
    let tag = match event {
        Event::Start(tag) => tag.to_end(),
        Event::End(tag) => *tag,
        Event::Rule => return false,
        _ => return true,
    };
    matches!(
        tag,
        TagEnd::Emphasis | TagEnd::Strong | TagEnd::Link | TagEnd::Image
    )
}

fn prose<'a>(
    source: &str,
    first: Event<'a>,
    range: &mut Range<usize>,
    events: &mut Peekable<OffsetIter<'a>>,
) -> Option<Body> {
    let mut heading = None;
    let mut bold = 0;
    let mut italic = 0;
    let mut destinations = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let first = std::iter::once((first, range.clone()));
    let rest = std::iter::from_fn(|| events.next_if(|(event, _)| is_inline(event)));
    for (event, span) in first.chain(rest) {
        range.end = range.end.max(span.end);
        let (text, style) = match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(level);
                continue;
            }
            Event::Start(Tag::Strong) => {
                bold += 1;
                continue;
            }
            Event::End(TagEnd::Strong) => {
                bold -= 1;
                continue;
            }
            Event::Start(Tag::Emphasis) => {
                italic += 1;
                continue;
            }
            Event::End(TagEnd::Emphasis) => {
                italic -= 1;
                continue;
            }
            Event::Start(Tag::Image { dest_url, .. } | Tag::Link { dest_url, .. }) => {
                destinations.push(dest_url);
                continue;
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                let target = destinations.pop()?;
                (format!("（{target}）"), Style::Destination)
            }
            Event::Code(text) => (text.into_string(), Style::Code),
            Event::Text(text) => (text.into_string(), Style::Plain),
            Event::SoftBreak | Event::HardBreak => ("\n".into(), Style::Plain),
            Event::InlineMath(_) | Event::DisplayMath(_) | Event::InlineHtml(_) => {
                (source.get(span.clone())?.to_owned(), Style::Plain)
            }
            _ => continue,
        };
        let run = Run {
            span,
            text,
            bold: bold > 0,
            italic: italic > 0,
            style,
        };
        if let Some(last) = runs.last_mut()
            && last.bold == run.bold
            && last.italic == run.italic
            && last.style == run.style
            && last.span.end == run.span.start
            && last.span.len() == last.text.len()
            && run.span.len() == run.text.len()
        {
            last.span.end = run.span.end;
            last.text.push_str(&run.text);
        } else {
            runs.push(run);
        }
    }
    Some(Body::Prose(heading, runs))
}

const QUOTE_PADDING: f32 = 6.;

impl Block {
    pub(crate) fn editable(&self) -> bool {
        matches!(self.body, Body::Prose(..))
    }

    pub(crate) fn show(&self, ui: &mut Ui<'_>) {
        self.layout(ui, show_prose);
    }

    pub(crate) fn live_size(&self, base: f32) -> f32 {
        match self.body {
            Body::Prose(Some(level), _) => heading_size(base, level),
            _ => base,
        }
    }

    pub(crate) fn source_top(&self) -> f32 {
        self.heading_margin() + if self.quotes > 0 { QUOTE_PADDING } else { 0. }
    }

    fn heading_margin(&self) -> f32 {
        if matches!(self.body, Body::Prose(Some(_), _)) && self.range.start != 0 {
            10.
        } else {
            0.
        }
    }

    pub(crate) fn show_live(&self, ui: &mut Ui<'_>) -> Option<Response> {
        let mut bounds = None;
        self.layout(ui, |ui, heading, runs| {
            let (_, area) = ui.column().w_fill().children_with_response(|ui| {
                prose_text(ui, heading, runs).w_fill();
            });
            bounds = Some(area);
        });
        bounds
    }

    pub(crate) fn measure_live(&self, ui: &mut Ui<'_>) {
        self.layout(ui, |ui, heading, runs| {
            prose_text(ui, heading, runs).w_fill().aria_value("");
        });
    }

    fn layout(
        &self,
        ui: &mut Ui<'_>,
        render: impl FnOnce(&mut Ui<'_>, Option<HeadingLevel>, &[Run]),
    ) {
        let level = self.depth.saturating_sub(1) + self.quotes.saturating_sub(1);
        let theme = ui.theme();
        let size = theme.font_size / theme.text_scale;
        let mut row = ui
            .row()
            .w_fill()
            .items_start()
            .pl(level.min(6) * 20)
            .gap(10);
        row = row.mt(self.heading_margin());
        if self.quotes > 0 {
            row = row
                .bg(theme.muted)
                .py(QUOTE_PADDING)
                .pr(12)
                .gap(14)
                .rounded_r(4);
        }
        row.children(|ui| {
            if self.quotes > 0 {
                ui.column()
                    .w(3)
                    .self_stretch()
                    .my(-QUOTE_PADDING)
                    .bg(theme.accent)
                    .children(|_| {});
            }
            if let Some(marker) = &self.marker {
                ui.text(marker)
                    .font_semibold()
                    .text_color(theme.accent)
                    .text_size(size)
                    .line_height((size * 1.9).round());
            } else if self.depth > 0 {
                ui.column().w(8).children(|_| {});
            }
            match &self.body {
                Body::Prose(heading, runs) => render(ui, *heading, runs),
                Body::Code { language, text } => {
                    ui.column()
                        .w_fill()
                        .p(14)
                        .gap(6)
                        .bg_muted()
                        .rounded_md()
                        .children(|ui| {
                            if !language.is_empty() {
                                ui.text(language).text_sm().muted().w_fill();
                            }
                            ui.text(text.strip_suffix('\n').unwrap_or(text))
                                .mono()
                                .line_height((size * 1.5).round())
                                .w_fill();
                        });
                }
                Body::Literal(text) => {
                    ui.text(text)
                        .mono()
                        .line_height((size * 1.5).round())
                        .w_fill();
                }
                Body::Rule => ui.separator(),
            }
        });
    }
}

fn heading_size(base: f32, level: HeadingLevel) -> f32 {
    let ratio = [2., 1.375, 1.25, 1.15, 1.075, 1.][level as usize - 1];
    (base * ratio).round()
}

fn show_prose(ui: &mut Ui<'_>, heading: Option<HeadingLevel>, runs: &[Run]) {
    let theme = ui.theme();
    let base = theme.font_size / theme.text_scale;
    let (size, height) = match heading {
        Some(level) => {
            let size = heading_size(base, level);
            (size, size + 12.)
        }
        None => (base, (base * 1.9).round()),
    };
    prose_text(ui, heading, runs)
        .text_size(size)
        .line_height(height)
        .w_fill();
}

fn prose_text<'u, 'a>(
    ui: &'u mut Ui<'a>,
    heading: Option<HeadingLevel>,
    runs: &[Run],
) -> Element<'u, 'a, RichText<()>> {
    let accent = ui.theme().accent;
    ui.rich_text::<()>(|line| {
        for run in runs {
            let mut span = match run.style {
                Style::Code => line.code(&run.text),
                Style::Plain => line.text(&run.text),
                Style::Destination => line.text(&run.text).text_color(accent),
            };
            if run.bold || heading.is_some() {
                span = span.font_bold();
            }
            if run.italic {
                span.italic();
            }
        }
    })
}
