use std::iter::Peekable;
use std::ops::Range;
use std::sync::OnceLock;

use cpui::accesskit::Role;
use cpui::{Color, Element, Font, Rect, Response, RichText, Sizing, Ui};
use pulldown_cmark::{
    CodeBlockKind, Event, HeadingLevel, OffsetIter, Options, Parser, Tag, TagEnd,
};

mod code;
pub(crate) mod hit;
pub(crate) mod mixed;
#[path = "pdf.rs"]
pub(crate) mod pdf;
mod update;

#[cfg(test)]
mod tests;

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Reader {
    pub(crate) blocks: Vec<Block>,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Block {
    pub(crate) range: Range<usize>,
    pub(crate) bullet: Option<Bullet>,
    pub(crate) inline: Vec<Inline>,
    body: Body,
    depth: usize,
    marker: Option<String>,
    pub(crate) quotes: usize,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Bullet {
    pub marker: usize,
    pub content: usize,
}

impl Bullet {
    // 圆点只在首行居中绘制，不让字体的符号字形决定缩进和行高。
    pub(crate) fn draw(ui: &mut Ui<'_>, line: f32) {
        let size = ui.theme().font_size;
        let diameter = (size * 0.3).round();
        ui.canvas(size, line)
            .pointer_events_none()
            .aria_role(Role::Label)
            .aria_value("•")
            .paint(|p| {
                let (w, h) = p.size();
                let dot = Rect::new((w - diameter) / 2., (h - diameter) / 2., diameter, diameter);
                let color = p.theme().foreground.alpha(0.4);
                p.rounded(dot, diameter / 2., color);
            });
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inline {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub style: InlineStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineStyle {
    Bold,
    Italic,
    Code,
    Link,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum Body {
    Prose(Option<HeadingLevel>, Vec<Run>),
    Code {
        language: String,
        text: String,
        spans: Vec<CodeSpan>,
        syntax: OnceLock<Vec<code::Highlight>>,
    },
    Literal(String),
    Rule,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
struct CodeSpan {
    visible: Range<usize>,
    source: Range<usize>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Run {
    span: Range<usize>,
    text: String,
    bold: bool,
    italic: bool,
    link: bool,
    style: Style,
}

impl Run {
    fn fragment(&self, ui: &Ui<'_>, heading: Option<HeadingLevel>) -> Fragment<'_> {
        let part = Fragment {
            text: &self.text,
            code: self.style == Style::Code,
            italic: self.italic,
            ..Default::default()
        };
        if self.bold || heading.is_some() {
            part.bold(ui)
        } else {
            part
        }
    }

    // 只折叠已确认能展开的行内链接目标。阅读与导出始终保留完整地址。
    fn visible(&self) -> bool {
        self.style != Style::Destination || !self.link
    }

    // 选区和点击共用文字起点，行内代码两侧的反引号不占预览字宽。
    fn origin(&self, source: &str) -> Option<usize> {
        let raw = &source[self.span.clone()];
        match self.style {
            Style::Plain if raw == self.text => Some(self.span.start),
            Style::Code => {
                let content = raw.trim_start_matches('`');
                content
                    .find(&self.text)
                    .map(|i| self.span.end - content.len() + i)
            }
            _ => None,
        }
    }

    fn selected(&self, source: &str, range: &Range<usize>) -> Option<Range<usize>> {
        if range.end <= self.span.start || range.start >= self.span.end {
            return None;
        }
        // 实体和合成的链接目标没有逐字对应的源码，命中时整体标出。
        let Some(origin) = self.origin(source) else {
            return Some(0..self.text.len());
        };
        let start = range.start.saturating_sub(origin);
        let end = range.end.saturating_sub(origin).min(self.text.len());
        (start < end).then_some(start..end)
    }
}

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
enum Style {
    Plain,
    Code,
    Destination,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Heading {
    pub offset: usize,
    pub level: usize,
    pub title: String,
}

impl Heading {
    fn new(offset: usize, level: HeadingLevel, runs: &[Run]) -> Self {
        let title: String = runs
            .iter()
            .filter(|run| run.style != Style::Destination)
            .map(|run| run.text.as_str())
            .collect();
        Self {
            offset,
            level: level as usize,
            title: title.replace(['\n', '\r'], " "),
        }
    }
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
        if let Some(Body::Prose(Some(level), runs)) =
            prose(source, event, &mut range, &mut events, &mut Vec::new())
            && let Some(line) = source_lines(source, range)
        {
            headings.push(Heading::new(line.start, level, &runs));
        }
    }
    headings
}

impl Reader {
    pub(crate) fn headings(&self) -> Option<Vec<Heading>> {
        // 整篇以原文兜底时无法从排版块推断标题，改由大纲单独解析。
        if let [block] = self.blocks.as_slice()
            && matches!(block.body, Body::Literal(_))
        {
            return None;
        }
        let mut headings = Vec::new();
        for block in &self.blocks {
            if let Body::Prose(Some(level), runs) = &block.body {
                headings.push(Heading::new(block.range.start, *level, runs));
            }
        }
        Some(headings)
    }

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
                bullet: None,
                inline: Vec::new(),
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
        let mut bullet = None;
        let mut quotes = 0;
        let mut previous_end = 0;
        while let Some((event, mut range)) = events.next() {
            // 已闭合的围栏范围止于结束标记。未闭合时，文末的换行仍是代码的一部分。
            let open_fence = range.end == source.len()
                && source.ends_with('\n')
                && quotes == 0
                && lists.is_empty()
                && matches!(
                    &event,
                    Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)))
                );
            let mut inline = Vec::new();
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
                        _ => {
                            bullet = bullet_prefix(source, range.start);
                            "•".into()
                        }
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
                first => prose(source, first, &mut range, &mut events, &mut inline)?,
            };
            let mut range = source_lines(source, range)?;
            if open_fence {
                range.end = source.len();
            }
            if range.start < previous_end {
                return None;
            }
            previous_end = range.end;
            blocks.push(Block {
                bullet: bullet.take().filter(|p| {
                    matches!(body, Body::Prose(..))
                        && range.start <= p.marker
                        && p.content <= range.end
                }),
                range,
                inline,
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

// 只在解析器确认的无序项上折叠标记。单独输入的星号或横线仍可继续组成其他语法。
fn bullet_prefix(source: &str, start: usize) -> Option<Bullet> {
    let tail = source.get(start..)?;
    let item = tail.trim_start_matches([' ', '\t']);
    let marker = source.len() - item.len();
    let after = item.strip_prefix(['-', '*', '+'])?;
    let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
    (spaces > 0).then_some(Bullet {
        marker,
        content: marker + 1 + spaces,
    })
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
    let mut spans = Vec::new();
    for (event, source) in events.by_ref() {
        match event {
            Event::Text(line) => {
                let start = text.len();
                text.push_str(&line);
                spans.push(CodeSpan {
                    visible: start..text.len(),
                    source,
                });
            }
            Event::End(TagEnd::CodeBlock) => break,
            _ => {}
        }
    }
    Body::Code {
        language,
        text,
        spans,
        syntax: OnceLock::new(),
    }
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

impl Inline {
    fn from_event(
        source: &str,
        event: &Event<'_>,
        outer: Range<usize>,
        previous_end: usize,
    ) -> Option<Self> {
        // 强调的开始与结束事件拥有相同的完整范围，只取一次。代码里的空白保持源码原样。
        let (style, width) = match event {
            Event::Start(Tag::Strong) => (InlineStyle::Bold, 2),
            Event::Start(Tag::Emphasis) => (InlineStyle::Italic, 1),
            Event::Code(_) => {
                let raw = source.get(outer.clone())?;
                let width = raw.bytes().take_while(|&b| b == b'`').count();
                if width == 0 || !raw.ends_with(&raw[..width]) {
                    return None;
                }
                (InlineStyle::Code, width)
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                return Self::link(source, outer, previous_end);
            }
            _ => return None,
        };
        let inner = outer.start + width..outer.end.checked_sub(width)?;
        (!inner.is_empty()).then_some(Self {
            outer,
            inner,
            style,
        })
    }

    fn link(source: &str, outer: Range<usize>, label_end: usize) -> Option<Self> {
        // 最后一个子事件结束处才是标签的右边界，标签内的代码和嵌套图片也可能包含 ](。
        let raw = source.get(outer.clone())?;
        let prefix = match raw.as_bytes() {
            [b'!', b'[', ..] => 2,
            [b'[', ..] => 1,
            _ => return None,
        };
        let inner = outer.start + prefix..label_end;
        let suffix = source.get(label_end..outer.end)?;
        if !suffix.starts_with("](")
            || !suffix.ends_with(')')
            || source.get(inner.clone())?.trim().is_empty()
        {
            return None;
        }
        Some(Self {
            outer,
            inner,
            style: InlineStyle::Link,
        })
    }
}

fn prose<'a>(
    source: &str,
    first: Event<'a>,
    range: &mut Range<usize>,
    events: &mut Peekable<OffsetIter<'a>>,
    inline: &mut Vec<Inline>,
) -> Option<Body> {
    let mut heading = None;
    let mut bold = 0;
    let mut italic = 0;
    let mut destinations = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut previous_end = range.start;
    let first = std::iter::once((first, range.clone()));
    let rest = std::iter::from_fn(|| events.next_if(|(event, _)| is_inline(event)));
    for (event, mut span) in first.chain(rest) {
        range.end = range.end.max(span.end);
        let mut destination = false;
        if let Some(mark) = Inline::from_event(source, &event, span.clone(), previous_end) {
            // 结束事件包含整个链接，预览中补出的目标只对应标签后面的源码。
            if mark.style == InlineStyle::Link {
                span.start = mark.inner.end;
                destination = true;
            }
            inline.push(mark);
        }
        previous_end = span.end;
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
            link: destination || !destinations.is_empty(),
            style,
        };
        if let Some(last) = runs.last_mut()
            && last.bold == run.bold
            && last.italic == run.italic
            && last.link == run.link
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
    // 链接在标签内容之后才确定范围，统一按源码顺序排列，外层标记在前。
    inline.sort_unstable_by_key(|mark| mark.outer.start);
    Some(Body::Prose(heading, runs))
}

const QUOTE_PADDING: f32 = 6.;

impl Block {
    pub(crate) fn is_heading(&self) -> bool {
        matches!(self.body, Body::Prose(Some(_), _))
    }

    pub(crate) fn is_code(&self) -> bool {
        matches!(self.body, Body::Code { .. })
    }

    pub(crate) fn ordered_item(&self) -> bool {
        self.marker.is_some() && self.bullet.is_none()
    }

    pub(crate) fn content_range(&self) -> Range<usize> {
        let start = self.bullet.map_or(self.range.start, |p| p.content);
        start..self.range.end
    }

    pub(crate) fn editable(&self) -> bool {
        matches!(self.body, Body::Prose(..))
    }

    pub(crate) fn show(&self, ui: &mut Ui<'_>) {
        let draw = |ui: &mut Ui<'_>| {
            self.layout(ui, |ui, heading, runs| {
                show_prose(ui, heading, runs);
                None
            });
        };
        // 即时视图在整行进入布局前已调整字号，阅读与分栏预览在这里调整一次。
        if self.is_code() {
            let theme = ui.theme();
            let size = self.live_size(theme.font_size / theme.text_scale);
            ui.with_theme(theme.with_font_size(size), draw);
        } else {
            draw(ui);
        }
    }

    pub(crate) fn live_size(&self, base: f32) -> f32 {
        match self.body {
            Body::Prose(Some(level), _) => heading_size(base, level),
            Body::Code { .. } => crate::style::code_size(base),
            _ => base,
        }
    }

    pub(crate) fn source_top(&self) -> f32 {
        if self.bullet.is_some() {
            return 0.;
        }
        self.heading_margin() + if self.quotes > 0 { QUOTE_PADDING } else { 0. }
    }

    fn heading_margin(&self) -> f32 {
        if self.is_heading() && self.range.start != 0 {
            10.
        } else {
            0.
        }
    }

    pub(crate) fn show_live(
        &self,
        ui: &mut Ui<'_>,
        source: &str,
        selection: Option<&Range<usize>>,
    ) -> Option<Response> {
        self.live_body(ui, |ui, heading, runs| {
            let (_, area) = ui.stack().w_fill().children_with_response(|ui| {
                let selected = |run: &Run| selection.and_then(|range| run.selected(source, range));
                let parts = live_fragments(ui, heading, runs, selected);
                if parts.iter().any(|p| p.code) {
                    mixed::Layout::live(ui, &parts).label(ui);
                } else {
                    draw_fragments(ui, &parts);
                }
            });
            Some(area)
        })
    }

    pub(crate) fn measure_live(&self, ui: &mut Ui<'_>) {
        self.live_body(ui, |ui, heading, runs| {
            ui.stack().w_fill().children(|ui| {
                let parts = live_fragments(ui, heading, runs, |_| None);
                if parts.iter().any(|p| p.code) {
                    let height = mixed::Layout::live(ui, &parts).height();
                    ui.column().w_fill().h(height);
                } else {
                    draw_fragments(ui, &parts).aria_value("");
                }
            });
            None
        });
    }

    fn live_body(
        &self,
        ui: &mut Ui<'_>,
        render: impl FnOnce(&mut Ui<'_>, Option<HeadingLevel>, &[Run]) -> Option<Response>,
    ) -> Option<Response> {
        if self.bullet.is_some()
            && let Body::Prose(heading, runs) = &self.body
        {
            render(ui, *heading, runs)
        } else {
            self.layout(ui, render)
        }
    }

    fn marker(ui: &mut Ui<'_>, text: &str) {
        let theme = ui.theme();
        let size = theme.font_size / theme.text_scale;
        if text == "•" {
            Bullet::draw(ui, (size * 1.9).round() * theme.text_scale);
            return;
        }
        ui.text(text)
            .font_semibold()
            .text_color(theme.accent)
            .text_size(size)
            .line_height((size * 1.9).round());
    }

    pub(crate) fn frame<T>(
        &self,
        ui: &mut Ui<'_>,
        show_marker: impl FnOnce(&mut Ui<'_>, &str),
        content: impl FnOnce(&mut Ui<'_>) -> T,
    ) -> T {
        let level = self.depth.saturating_sub(1) + self.quotes.saturating_sub(1);
        let theme = ui.theme();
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
        if self.bullet.is_some() {
            row = row.gap(0);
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
                if self.bullet.is_some() {
                    let inset = if self.quotes > 0 {
                        14.
                    } else {
                        theme.font_size / 2.
                    };
                    ui.stack().ml(inset).children(|ui| show_marker(ui, marker));
                } else {
                    show_marker(ui, marker);
                }
            } else if self.depth > 0 {
                ui.column().w(8).children(|_| {});
            }
            content(ui)
        })
    }

    fn layout(
        &self,
        ui: &mut Ui<'_>,
        render: impl FnOnce(&mut Ui<'_>, Option<HeadingLevel>, &[Run]) -> Option<Response>,
    ) -> Option<Response> {
        self.frame(ui, Self::marker, |ui| {
            let theme = ui.theme();
            let size = theme.font_size / theme.text_scale;
            match &self.body {
                Body::Prose(heading, runs) => render(ui, *heading, runs),
                Body::Code {
                    language,
                    text,
                    syntax,
                    ..
                } => {
                    let name = code::language_name(language);
                    let text = text.strip_suffix('\n').unwrap_or(text);
                    let colors = syntax.get_or_init(|| code::highlight(name, text));
                    Some(code::show(ui, name, text, colors))
                }
                Body::Literal(text) => Some(mono_text(ui, text, size)),
                Body::Rule => {
                    ui.separator();
                    None
                }
            }
        })
    }
}

// 普通标签不提供命中区域，使用只包住代码正文的容器定位鼠标。
fn mono_text(ui: &mut Ui<'_>, text: &str, size: f32) -> Response {
    // 让长标识符按可用行宽折行，避免最长单词反过来撑宽整个编辑区。
    let (_, bounds) = ui
        .row()
        .w_fill()
        .overflow_hidden()
        .children_with_response(|ui| {
            ui.text(text)
                .mono()
                .line_height((size * 1.5).round())
                .w(Sizing::Percent(1.));
        });
    bounds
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
    if runs.iter().any(|r| r.style == Style::Code) {
        ui.with_theme(theme.with_font_size(size), |ui| {
            let parts: Vec<_> = runs.iter().map(|run| run.fragment(ui, heading)).collect();
            ui.column().w_fill().children(|ui| {
                mixed::Layout::new(ui, &parts, height * theme.text_scale).label(ui);
            });
        });
        return;
    }
    ui.rich_text::<()>(|line| {
        for run in runs {
            let mut span = line.text(&run.text);
            if run.style == Style::Destination {
                span = span.text_color(theme.accent);
            }
            if run.bold || heading.is_some() {
                span = span.font_bold();
            }
            if run.italic {
                span.italic();
            }
        }
    })
    .text_size(size)
    .line_height(height)
    .w_fill();
}

// 即时模式的预览、选区和编辑框使用同一套字形与字宽。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Weight {
    #[default]
    Normal,
    Bold,
    Overprint,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Fragment<'a> {
    pub text: &'a str,
    pub weight: Weight,
    pub italic: bool,
    pub link: bool,
    pub syntax: bool,
    pub code: bool,
    pub background: Option<Color>,
}

impl<'a> Fragment<'a> {
    // 在折行和选区切分前逐段确定字重，只有改变字宽的片段才需要原位重描。
    pub fn bold(mut self, ui: &Ui<'_>) -> Self {
        if self.code {
            return self;
        }
        let fonts = ui.font_system();
        let face = Font::ui(ui.theme().font_size);
        self.weight =
            if (fonts.measure(face, self.text) - fonts.measure(face.bold(), self.text)).abs() > 0.1
            {
                Weight::Overprint
            } else {
                Weight::Bold
            };
        self
    }

    pub fn highlight(self, range: Range<usize>, color: Color) -> impl Iterator<Item = Self> {
        [
            Self {
                text: &self.text[..range.start],
                ..self
            },
            Self {
                text: &self.text[range.clone()],
                background: Some(color),
                ..self
            },
            Self {
                text: &self.text[range.end..],
                ..self
            },
        ]
        .into_iter()
        .filter(|p| !p.text.is_empty())
    }
}

fn live_fragments<'a>(
    ui: &Ui<'_>,
    heading: Option<HeadingLevel>,
    runs: &'a [Run],
    selected: impl Fn(&Run) -> Option<Range<usize>>,
) -> Vec<Fragment<'a>> {
    let theme = ui.theme();
    let mut parts = Vec::with_capacity(runs.len());
    for run in runs.iter().filter(|r| r.visible()) {
        let mut part = run.fragment(ui, heading);
        part.link = run.link;
        let Some(range) = selected(run) else {
            parts.push(part);
            continue;
        };
        parts.extend(part.highlight(range, theme.selection));
    }
    parts
}

pub(crate) fn draw_fragments<'u, 'a>(
    ui: &'u mut Ui<'a>,
    parts: &[Fragment<'_>],
) -> Element<'u, 'a, RichText<()>> {
    let theme = ui.theme();
    let layered = parts.iter().any(|part| part.weight == Weight::Overprint);
    if layered {
        ui.rich_text::<()>(|line| {
            for part in parts {
                let mut span = line.text(part.text);
                if part.italic {
                    span = span.italic();
                }
                // 选区底色只在底层画一次，避免遮住粗体的第二笔。
                if let Some(color) = part.background {
                    span = span.bg(color);
                }
                if part.weight != Weight::Overprint {
                    span.text_color(theme.foreground.alpha(0.));
                }
            }
        })
        .w_fill()
        .offset(0.8, 0.)
        .aria_value("");
    }
    ui.rich_text::<()>(|line| {
        for part in parts {
            let mut span = line.text(part.text);
            if part.syntax {
                span = span.text_color(theme.muted_foreground.alpha(0.75));
            }
            if part.weight == Weight::Bold {
                span = span.font_bold();
            }
            if part.italic {
                span = span.italic();
            }
            if part.link {
                span = span.underline();
            }
            if !layered && let Some(color) = part.background {
                span.bg(color);
            }
        }
    })
    .w_fill()
}
