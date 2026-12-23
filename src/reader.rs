use std::iter::Peekable;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use cpui::accesskit::Role;
use cpui::{Align, Color, Element, Rect, Response, RichText, RichTextUi, Sizing, Ui};
use pulldown_cmark::{
    CodeBlockKind, Event, HeadingLevel, LinkType, OffsetIter, Options, Parser, Tag, TagEnd,
};

use crate::style::{Icon, LineSpacing, interface_theme, popup, text_metrics};

pub(crate) use self::code::source_line;
pub(crate) use self::picture::Picture;

mod code;
pub(crate) mod formula;
pub(crate) mod hit;
pub(crate) mod html;
pub(crate) mod links;
mod marks;
mod markup;
pub(crate) mod mixed;
#[path = "pdf.rs"]
pub(crate) mod pdf;
mod picture;
pub(crate) mod table;
mod update;

#[cfg(test)]
mod tests;

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Reader {
    pub(crate) blocks: Vec<Block>,
    has_reference_marker: bool,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Block {
    pub(crate) range: Range<usize>,
    pub(crate) bullet: Option<Bullet>,
    pub(crate) inline: Vec<Inline>,
    pub(crate) pictures: Vec<Picture>,
    html_align: Option<Align>,
    body: Body,
    depth: usize,
    marker: Option<String>,
    pub(crate) quotes: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct LinkTarget<'a> {
    pub start: usize,
    pub address: &'a str,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Bullet {
    pub marker: usize,
    pub content: usize,
    pub kind: ListMarker,
    pub column_digits: usize,
    parent_extra_digits: usize,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) enum ListMarker {
    Dot,
    Task(Task),
    Number,
}

#[derive(Clone, Copy)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Task {
    pub at: usize,
    pub checked: bool,
}

impl Bullet {
    pub(crate) fn task(self) -> Option<Task> {
        match self.kind {
            ListMarker::Task(task) => Some(task),
            _ => None,
        }
    }

    // 仅折叠解析器确认的任务标记，保存方括号中间字符的原始字节位置。
    fn take_task(&mut self, source: &str, body: &mut Body) -> Option<String> {
        let Body::Prose(_, runs) = body else {
            return None;
        };
        let first = runs.first()?;
        let Style::Task(checked) = first.style else {
            return None;
        };
        if !matches!(self.kind, ListMarker::Dot) || first.span.start != self.content {
            return None;
        }
        self.kind = ListMarker::Task(Task {
            at: first.span.start + 1,
            checked,
        });
        self.content = source.len()
            - source[first.span.end..]
                .trim_start_matches([' ', '\t'])
                .len();
        runs.remove(0);
        Some(if checked { "[x]" } else { "[ ]" }.into())
    }

    // 三种标记共用首行高度和半个字号的间隔。多位编号按同级最宽的一项留位。
    fn marker_row<T>(
        ui: &mut Ui<'_>,
        width: f32,
        line: f32,
        draw: impl FnOnce(&mut Ui<'_>) -> T,
    ) -> T {
        let gap = ui.theme().font_size / 2.;
        ui.row()
            .size(width, line)
            .mr(gap)
            .items_center()
            .children(draw)
    }

    fn number_width(ui: &mut Ui<'_>, digits: usize) -> f32 {
        let size = ui.theme().font_size;
        let font = crate::style::body_font(size);
        let fonts = ui.font_system();
        let width = fonts.measure(font, "0") * digits as f32 + fonts.measure(font, ".");
        width.ceil().max(size)
    }

    pub(crate) fn draw_number(ui: &mut Ui<'_>, text: &str, digits: usize, line: f32) {
        let theme = ui.theme();
        let width = Self::number_width(ui, digits);
        Self::marker_row(ui, width, line, |ui| {
            ui.text(text)
                .w(width)
                .text_align(Align::End)
                .line_height(line / theme.text_scale)
                .text_color(theme.muted_foreground);
        });
    }

    // 子列表沿用父项进位后的缩进。同级圆点和复选框右侧与最宽的编号对齐。
    fn extra_indent(self, ui: &mut Ui<'_>) -> f32 {
        let size = ui.theme().font_size;
        let mut indent = 0.;
        if self.parent_extra_digits > 0 {
            let digit = ui.font_system().measure(crate::style::body_font(size), "0");
            indent = (digit * self.parent_extra_digits as f32).ceil();
        }
        if self.column_digits > 1 && !matches!(self.kind, ListMarker::Number) {
            indent += Self::number_width(ui, self.column_digits) - size;
        }
        indent
    }

    // 复选框和图标默认比字号大 2 像素。两种视图都按当前标记列的实际宽度绘制。
    pub(crate) fn task_row<T>(
        ui: &mut Ui<'_>,
        line: f32,
        draw: impl FnOnce(&mut Ui<'_>) -> T,
    ) -> T {
        let theme = ui.theme();
        let size = theme.font_size;
        let mut control = theme.with_font_size((size - 2.) / theme.text_scale);
        control.border_strong = theme.foreground.alpha(0.4);
        Self::marker_row(ui, size, line, |ui| ui.with_theme(control, draw))
    }

    // 圆点只在首行居中绘制，不让字体的符号字形决定缩进和行高。
    pub(crate) fn draw(ui: &mut Ui<'_>, line: f32) {
        let size = ui.theme().font_size;
        let diameter = (size * 0.3).round();
        Self::marker_row(ui, size, line, |ui| {
            ui.canvas(size, line)
                .pointer_events_none()
                .aria_role(Role::Label)
                .aria_value("•")
                .paint(|p| {
                    let (w, h) = p.size();
                    let dot =
                        Rect::new((w - diameter) / 2., (h - diameter) / 2., diameter, diameter);
                    let color = p.theme().foreground.alpha(0.4);
                    p.rounded(dot, diameter / 2., color);
                });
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
    Strike,
    Highlight,
    Code,
    Link,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
enum Body {
    Prose(Option<HeadingLevel>, Vec<Run>),
    Code(Box<CodeBlock>),
    Literal(String),
    TableRow(Box<table::TableRow>),
    Rule,
}

// 只为实际的代码块分配正文和高亮缓存，避免每个普通段落都按最大变体占位。
#[cfg_attr(test, derive(Debug, PartialEq))]
struct CodeBlock {
    language: String,
    text: String,
    spans: Vec<CodeSpan>,
    syntax: OnceLock<Vec<code::Highlight>>,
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
    strike: bool,
    marked: bool,
    link: bool,
    target: Option<Arc<str>>,
    style: Style,
}

impl Style {
    // 只有带引用前缀或表格转义时，解析出的公式才不同于定界符内的原文。
    fn formula(mode: formula::Mode, raw: &str, tex: &str) -> (String, Self) {
        let tex = tex.trim();
        let cooked = (mode.tex(raw) != tex).then(|| Box::from(tex));
        (raw.to_owned(), Self::Math(mode, cooked))
    }
}

impl Run {
    fn math(&self) -> Option<formula::Expression<'_>> {
        let Style::Math(mode, cooked) = &self.style else {
            return None;
        };
        let tex = cooked.as_deref().unwrap_or_else(|| mode.tex(&self.text));
        Some(formula::Expression { mode: *mode, tex })
    }

    fn plain(span: Range<usize>, text: String) -> Self {
        Self {
            text,
            span,
            bold: false,
            italic: false,
            strike: false,
            marked: false,
            link: false,
            target: None,
            style: Style::Plain,
        }
    }

    // 只复制切分后的源码片段，长段落含有多处高亮时不反复克隆全文。
    fn slice(&self, source: &str, span: Range<usize>) -> Self {
        Self {
            text: source[span.clone()].to_owned(),
            span,
            bold: self.bold,
            italic: self.italic,
            strike: self.strike,
            marked: self.marked,
            link: self.link,
            target: self.target.clone(),
            style: self.style.clone(),
        }
    }

    fn fragment(&self, ui: &Ui<'_>, heading: Option<HeadingLevel>) -> Fragment<'_> {
        let part = Fragment {
            text: &self.text,
            math: self.math(),
            code: self.style == Style::Code,
            italic: self.italic,
            strike: self.strike,
            background: self.marked.then(|| highlight_color(ui)),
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
            Style::Plain | Style::Raw if raw == self.text => Some(self.span.start),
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
    Raw,
    Math(formula::Mode, Option<Box<str>>),
    Task(bool),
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

pub(crate) fn events(source: &str) -> Peekable<OffsetIter<'_>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_MATH
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    Parser::new_ext(source, options)
        .into_offset_iter()
        .peekable()
}

// 大纲沿用阅读视图的标题解析，不为普通段落构造排版数据。
pub(crate) fn outline(source: &str) -> Vec<Heading> {
    let mut events = events(source);
    let mut headings = Vec::new();
    let mut nested = 0;
    while let Some((event, mut range)) = events.next() {
        match &event {
            Event::Start(Tag::Item | Tag::BlockQuote(_)) => nested += 1,
            Event::End(TagEnd::Item | TagEnd::BlockQuote(_)) => nested -= 1,
            _ => {}
        }
        if matches!(event, Event::Start(Tag::HtmlBlock)) {
            events.find(|(event, _)| *event == Event::End(TagEnd::HtmlBlock));
            if nested == 0
                && let Some(blocks) = markup::blocks(source, range)
            {
                for block in blocks {
                    if let Body::Prose(Some(level), runs) = block.body {
                        headings.push(Heading::new(block.range.start, level, &runs));
                    }
                }
            }
            continue;
        }
        if !matches!(event, Event::Start(Tag::Heading { .. })) {
            continue;
        }
        if let Some(Body::Prose(Some(level), runs)) = prose(
            source,
            event,
            &mut range,
            &mut events,
            &mut Vec::new(),
            &mut Vec::new(),
        ) && let Some(line) = source_lines(source, range)
        {
            headings.push(Heading::new(line.start, level, &runs));
        }
    }
    headings
}

const MAX_INDENT_LEVEL: usize = 6;

struct ListColumn {
    next: Option<u64>,
    largest: u64,
    first_block: usize,
}

impl ListColumn {
    fn next_marker(&mut self) -> String {
        let Some(next) = self.next else {
            return "•".into();
        };
        self.largest = self.largest.max(next);
        self.next = Some(next + 1);
        format!("{next}.")
    }

    // 列表结束时才知道最大序号，嵌套子项由各自的列表计算列宽。
    fn align(self, blocks: &mut [Block], depth: usize) {
        if self.largest < 10 {
            return;
        }
        let digits = self.largest.ilog10() as usize + 1;
        for block in &mut blocks[self.first_block..] {
            let Some(prefix) = &mut block.bullet else {
                continue;
            };
            if block.depth == depth {
                prefix.column_digits = digits;
            } else if block.depth > depth && depth <= MAX_INDENT_LEVEL {
                prefix.parent_extra_digits += digits - 1;
            }
        }
    }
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
        let has_reference_marker = source.contains("]:");
        if let Some(blocks) = Self::parse_blocks(source)
            && !blocks.is_empty()
        {
            return Self {
                blocks,
                has_reference_marker,
            };
        }
        // 偏移不可信时整篇显示原文，禁止即时视图用不完整的范围替换源码。
        let body = if source.trim().is_empty() {
            Body::Prose(None, Vec::new())
        } else {
            Body::Literal(source.to_owned())
        };
        Self {
            has_reference_marker,
            blocks: vec![Block {
                range: 0..source.len(),
                bullet: None,
                inline: Vec::new(),
                pictures: Vec::new(),
                html_align: None,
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
            let mut pictures = Vec::new();
            let mut body = match event {
                Event::Start(Tag::List(first)) => {
                    lists.push(ListColumn {
                        next: first,
                        largest: 0,
                        first_block: blocks.len(),
                    });
                    continue;
                }
                Event::End(TagEnd::List(_)) => {
                    // 切换标记类型会开启新的 Markdown 列表。相邻时只重置编号，共用这一列。
                    if let Some((Event::Start(Tag::List(first)), next)) = events.peek()
                        && source
                            .get(previous_end..next.start)
                            .is_some_and(|gap| gap.trim_end_matches([' ', '\t', '>']) == "\n")
                    {
                        lists.last_mut()?.next = *first;
                        events.next();
                    } else {
                        let column = lists.pop()?;
                        column.align(&mut blocks, lists.len() + 1);
                    }
                    continue;
                }
                Event::Start(Tag::Item) => {
                    bullet = bullet_prefix(source, range.start);
                    marker = Some(lists.last_mut()?.next_marker());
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
                Event::Start(Tag::Table(columns)) => {
                    let rows = if lists.is_empty() && quotes == 0 {
                        table::parse(source, columns, &mut events)
                    } else {
                        None
                    };
                    events.find(|(event, _)| *event == Event::End(TagEnd::Table));
                    let lines = source_lines(source, range.clone())?;
                    if let Some(rows) = rows
                        && previous_end <= lines.start
                        && rows.first()?.range.start == lines.start
                        && rows.last()?.range.end == lines.end
                    {
                        previous_end = lines.end;
                        blocks.extend(rows);
                        continue;
                    }
                    // 缺列、多列和嵌套表格无法保证逐格回写，整块保留原文。
                    Body::Literal(source.get(lines)?.into())
                }
                Event::Start(Tag::HtmlBlock) => {
                    events.find(|(event, _)| *event == Event::End(TagEnd::HtmlBlock));
                    if lists.is_empty()
                        && quotes == 0
                        && let Some(parsed) = markup::blocks(source, range.clone())
                        && parsed.first()?.range.start >= previous_end
                    {
                        previous_end = parsed.last()?.range.end;
                        blocks.extend(parsed);
                        continue;
                    }
                    Body::Literal(
                        source
                            .get(range.clone())?
                            .trim_end_matches(['\n', '\r'])
                            .into(),
                    )
                }
                Event::Rule => Body::Rule,
                first => prose(
                    source,
                    first,
                    &mut range,
                    &mut events,
                    &mut inline,
                    &mut pictures,
                )?,
            };
            let mut range = source_lines(source, range)?;
            if open_fence {
                range.end = source.len();
            }
            if range.start < previous_end {
                return None;
            }
            previous_end = range.end;
            if let Some(prefix) = &mut bullet
                && let Some(task) = prefix.take_task(source, &mut body)
            {
                marker = Some(task);
            }
            if lists.is_empty()
                && quotes == 0
                && let Body::Prose(None, runs) = &mut body
            {
                preserve_indent(source, range.clone(), runs);
            }
            blocks.push(Block {
                bullet: bullet.take().filter(|p| {
                    matches!(body, Body::Prose(..))
                        && range.start <= p.marker
                        && p.content <= range.end
                }),
                range,
                inline,
                pictures,
                html_align: None,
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

fn preserve_indent(source: &str, range: Range<usize>, runs: &mut Vec<Run>) {
    let raw = &source[range.clone()];
    if !raw.starts_with(' ') && !raw.contains("\n ") {
        return;
    }
    let mut start = range.start;
    let old = std::mem::take(runs);
    runs.reserve(old.len() + 1);
    for run in old {
        if start < run.span.start && (start == range.start || source[..start].ends_with('\n')) {
            let spaces = source[start..run.span.start]
                .bytes()
                .take_while(|&b| b == b' ')
                .count();
            if spaces > 0 {
                // 保留 Markdown 略过的段首空格及其原文位置。
                runs.push(Run::plain(start..start + spaces, " ".repeat(spaces)));
            }
        }
        start = run.span.end;
        runs.push(run);
    }
}

// 只折叠解析器确认且带分隔空白的列表项。原始编号、分隔符和缩进留在源码中。
fn bullet_prefix(source: &str, start: usize) -> Option<Bullet> {
    let tail = source.get(start..)?;
    let item = tail.trim_start_matches([' ', '\t']);
    let marker = source.len() - item.len();
    let (after, kind) = if let Some(rest) = item.strip_prefix(['-', '*', '+']) {
        (rest, ListMarker::Dot)
    } else {
        let tail = item.trim_start_matches(|c: char| c.is_ascii_digit());
        (tail.strip_prefix(['.', ')'])?, ListMarker::Number)
    };
    let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
    (spaces > 0).then_some(Bullet {
        marker,
        content: source.len() - after.len() + spaces,
        kind,
        column_digits: 1,
        parent_extra_digits: 0,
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
    Body::Code(Box::new(CodeBlock {
        language,
        text,
        spans,
        syntax: OnceLock::new(),
    }))
}

pub(crate) fn is_inline(event: &Event<'_>) -> bool {
    let tag = match event {
        Event::Start(tag) => tag.to_end(),
        Event::End(tag) => *tag,
        Event::Rule => return false,
        _ => return true,
    };
    matches!(
        tag,
        TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image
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
            Event::Start(Tag::Strikethrough) => {
                let width = if source[outer.clone()].starts_with("~~") {
                    2
                } else {
                    1
                };
                (InlineStyle::Strike, width)
            }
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
    pictures: &mut Vec<Picture>,
) -> Option<Body> {
    let mut heading = None;
    let mut bold = 0;
    let mut italic = 0;
    let mut strike = 0;
    let mut destinations = Vec::new();
    let mut link: Option<Arc<str>> = None;
    // 普通标题、列表项和纯文本段落通常只有一段，避免每段都预留四份空间。
    let mut runs: Vec<Run> = Vec::with_capacity(1);
    let mut previous_end = range.start;
    let in_cell = matches!(first, Event::Start(Tag::TableCell));
    let first = std::iter::once((first, range.clone()));
    let rest = std::iter::from_fn(|| events.next_if(|(event, _)| is_inline(event)));
    for (event, mut span) in first.chain(rest) {
        range.end = range.end.max(span.end);
        if let Event::Start(Tag::Image { dest_url, .. }) = &event
            && pictures.last().is_none_or(|p| p.span.end <= span.start)
            && let Some(picture) = Picture::new(source, span.clone(), dest_url)
        {
            pictures.push(picture);
        }
        let mut destination = false;
        if let Some(mut mark) = Inline::from_event(source, &event, span.clone(), previous_end) {
            // 结束事件包含整个链接，预览中补出的目标只对应标签后面的源码。
            if mark.style == InlineStyle::Link {
                if let Some(image) = pictures.last().filter(|p| p.span == span) {
                    image.fold_width(source, &mut mark, &mut runs);
                }
                span.start = mark.inner.end;
                destination = true;
            }
            inline.push(mark);
        }
        previous_end = span.end;
        let end_link = matches!(event, Event::End(TagEnd::Link));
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
            Event::Start(Tag::Strikethrough) => {
                strike += 1;
                continue;
            }
            Event::End(TagEnd::Strikethrough) => {
                strike -= 1;
                continue;
            }
            Event::Start(Tag::Link {
                dest_url,
                link_type,
                ..
            }) => {
                link = Some(if link_type == LinkType::Email {
                    format!("mailto:{dest_url}").into()
                } else {
                    Arc::from(dest_url.as_ref())
                });
                destinations.push(dest_url);
                continue;
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                destinations.push(dest_url);
                continue;
            }
            Event::End(TagEnd::Image | TagEnd::Link) => {
                let target = destinations.pop()?;
                (format!("（{target}）"), Style::Destination)
            }
            Event::Code(text) => (text.into_string(), Style::Code),
            Event::Text(text) => (text.into_string(), Style::Plain),
            Event::TaskListMarker(checked) => (
                format!("{} ", source.get(span.clone())?),
                Style::Task(checked),
            ),
            Event::SoftBreak | Event::HardBreak => ("\n".into(), Style::Plain),
            Event::InlineHtml(tag) if in_cell && table::is_line_break(&tag) => {
                ("\n".into(), Style::Plain)
            }
            Event::InlineMath(_) if formula::currency_range(source, &span) => {
                (source.get(span.clone())?.to_owned(), Style::Plain)
            }
            Event::InlineMath(tex) => {
                Style::formula(formula::Mode::Inline, source.get(span.clone())?, &tex)
            }
            Event::DisplayMath(tex) => {
                Style::formula(formula::Mode::Display, source.get(span.clone())?, &tex)
            }
            Event::InlineHtml(_) => (source.get(span.clone())?.to_owned(), Style::Raw),
            _ => continue,
        };
        let run = Run {
            span,
            text,
            bold: bold > 0,
            italic: italic > 0,
            strike: strike > 0,
            marked: false,
            link: destination || !destinations.is_empty(),
            target: if end_link { link.take() } else { link.clone() },
            style,
        };
        if let Some(last) = runs.last_mut()
            && last.bold == run.bold
            && last.italic == run.italic
            && last.strike == run.strike
            && last.link == run.link
            && last.target == run.target
            && last.style == run.style
            && run.style != Style::Raw
            && run.math().is_none()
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
    if !in_cell && runs.iter().any(|run| run.style == Style::Raw) {
        markup::inline::decorate(source, &mut runs, pictures);
    }
    if source.get(range.clone())?.contains("==") {
        marks::highlight(source, &mut runs, inline);
    }
    // 链接在标签内容之后才确定范围，统一按源码顺序排列，外层标记在前。
    inline.sort_unstable_by_key(|mark| mark.outer.start);
    Some(Body::Prose(heading, runs))
}

const QUOTE_PADDING: f32 = 6.;

impl Block {
    pub(crate) fn is_html(&self) -> bool {
        self.html_align.is_some()
    }

    fn align(&self) -> Align {
        self.html_align.unwrap_or(Align::Start)
    }

    pub(crate) fn is_heading(&self) -> bool {
        matches!(self.body, Body::Prose(Some(_), _))
    }

    pub(crate) fn is_code(&self) -> bool {
        matches!(self.body, Body::Code(_))
    }

    pub(crate) fn copy_code_item(&self, ui: &mut Ui<'_>) -> bool {
        let Body::Code(block) = &self.body else {
            return false;
        };
        if Icon::COPY
            .menu(ui, "复制代码内容")
            .disabled(block.text.is_empty())
            .clicked()
        {
            // 解析器已经剥离围栏和语言名，保留原有缩进、空行和末尾换行。
            ui.copy_text(&block.text);
            return true;
        }
        false
    }

    pub(crate) fn ordered_item(&self) -> bool {
        self.marker
            .as_deref()
            .is_some_and(|label| label.starts_with(|ch: char| ch.is_ascii_digit()))
    }

    pub(crate) fn follows_list_item(&self, previous: &Self) -> bool {
        self.marker.is_some()
            && previous.marker.is_some()
            && previous.range.end + 1 == self.range.start
    }

    pub(crate) fn content_range(&self) -> Range<usize> {
        let start = self.bullet.map_or(self.range.start, |p| p.content);
        start..self.range.end
    }

    pub(crate) fn editable(&self) -> bool {
        !self.is_html() && matches!(self.body, Body::Prose(..))
    }

    pub(crate) fn formulas(
        &self,
    ) -> impl Iterator<Item = (Range<usize>, formula::Expression<'_>)> + '_ {
        let runs = match &self.body {
            Body::Prose(_, runs) => runs.as_slice(),
            _ => &[],
        };
        let cells = self.table_row().into_iter().flat_map(|row| &row.cells);
        runs.iter()
            .filter_map(|r| Some((r.span.clone(), r.math()?)))
            .chain(cells.flat_map(table::Cell::formulas))
    }

    pub(crate) fn link_at(&self, offset: usize) -> Option<LinkTarget<'_>> {
        let runs = match &self.body {
            Body::Prose(_, runs) => runs,
            Body::TableRow(row) => &row.cells.iter().find(|c| c.span.contains(&offset))?.runs,
            _ => return None,
        };
        let target = runs
            .iter()
            .find(|run| run.span.contains(&offset) && run.target.is_some())?
            .target
            .as_ref()?;
        // 同一链接的各个样式片段共享地址，两个地址相同的独立链接仍有各自的起点。
        let first = runs
            .iter()
            .find(|run| run.target.as_ref().is_some_and(|t| Arc::ptr_eq(t, target)))?;
        Some(LinkTarget {
            start: first.span.start,
            address: target,
        })
    }

    pub(crate) fn has_links(&self) -> bool {
        match &self.body {
            Body::Prose(_, runs) => runs.iter().any(|run| run.target.is_some()),
            Body::TableRow(row) => row
                .cells
                .iter()
                .any(|c| c.runs.iter().any(|r| r.target.is_some())),
            _ => false,
        }
    }

    pub(crate) fn show(
        &self,
        ui: &mut Ui<'_>,
        spacing: LineSpacing,
        mut images: impl FnMut(&mut Ui<'_>, &[Picture]),
    ) -> Option<String> {
        if let Some(row) = self.table_row() {
            return row.reading(ui);
        }
        let mut clicked = None;
        let mut draw = |ui: &mut Ui<'_>| {
            self.layout(ui, spacing, &[], |ui, heading, runs| {
                if self.pictures.is_empty() {
                    clicked = show_prose(ui, spacing, heading, runs, self.align());
                } else if self.picture_row() {
                    images(ui, &self.pictures);
                } else {
                    ui.column().w_fill().gap(8).children(|ui| {
                        for part in self.parts(runs) {
                            match part {
                                picture::Part::Text(runs) => {
                                    clicked = show_prose(ui, spacing, heading, runs, self.align())
                                        .or(clicked.take());
                                }
                                picture::Part::Image(picture) => {
                                    images(ui, std::slice::from_ref(picture))
                                }
                            }
                        }
                    });
                }
                None
            });
        };
        // 即时视图在整行进入布局前已调整字号，阅读与分栏预览在这里调整一次。
        if self.is_code() {
            let theme = ui.theme();
            let size = self.live_size(theme.font_size / theme.text_scale);
            // 代码画布让出指针事件给即时编辑。阅读时由外层接收整块的右击。
            let (_, area) = ui
                .column()
                .w_fill()
                .children_with_response(|ui| ui.with_theme(theme.with_font_size(size), draw));
            ui.with_theme(interface_theme(theme), |ui| {
                popup::context_menu(ui, &area, |ui| self.copy_code_item(ui))
            });
        } else {
            draw(ui);
        }
        clicked
    }

    pub(crate) fn live_size(&self, base: f32) -> f32 {
        match self.body {
            Body::Prose(Some(level), _) => heading_metrics(base, level).0,
            Body::Code(_) => crate::style::code_size(base),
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
        highlights: &[TextHighlight],
    ) -> Option<Response> {
        let local = self.literal_highlights(source, highlights);
        self.live_body(ui, &local, |ui, heading, runs| {
            let (_, area) = ui.stack().w_fill().children_with_response(|ui| {
                let parts = live_fragments(ui, heading, runs, source, highlights);
                if parts.iter().any(Fragment::needs_layout)
                    || self.is_html() && parts.iter().any(|part| part.weight == Weight::Overprint)
                {
                    mixed::Layout::new(
                        ui,
                        &parts,
                        (ui.theme().font_size * 1.5).round(),
                        self.align(),
                    )
                    .label(ui);
                } else {
                    draw_fragments(ui, &parts).text_align(self.align());
                }
            });
            Some(area)
        })
    }

    pub(crate) fn measure_live(&self, ui: &mut Ui<'_>, source: &str) {
        self.live_body(ui, &[], |ui, heading, runs| {
            ui.stack().w_fill().children(|ui| {
                let parts = live_fragments(ui, heading, runs, source, &[]);
                if parts.iter().any(Fragment::needs_layout) {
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
        highlights: &[TextHighlight],
        render: impl FnOnce(&mut Ui<'_>, Option<HeadingLevel>, &[Run]) -> Option<Response>,
    ) -> Option<Response> {
        if self.bullet.is_some()
            && let Body::Prose(heading, runs) = &self.body
        {
            render(ui, *heading, runs)
        } else {
            self.layout(ui, LineSpacing::Standard, highlights, render)
        }
    }

    // 预览中的代码不含围栏、缩进和引用前缀，只映射能逐字对应到源码的部分。
    fn literal_highlights(&self, source: &str, highlights: &[TextHighlight]) -> Vec<TextHighlight> {
        let mut result = Vec::new();
        if highlights.is_empty() {
            return result;
        }
        let mut project = |span: Range<usize>, offset: usize| {
            for hit in TextHighlight::overlapping(highlights, &span) {
                let start = hit.range.start.max(span.start) - span.start + offset;
                let end = hit.range.end.min(span.end) - span.start + offset;
                result.push(TextHighlight {
                    range: start..end,
                    color: hit.color,
                });
            }
        };
        match &self.body {
            Body::Code(code) => {
                for span in &code.spans {
                    if source.get(span.source.clone()) == code.text.get(span.visible.clone()) {
                        project(span.source.clone(), span.visible.start);
                    }
                }
            }
            Body::Literal(text) => {
                if let Some(offset) = source[self.range.clone()].find(text) {
                    let start = self.range.start + offset;
                    project(start..start + text.len(), 0);
                }
            }
            _ => {}
        }
        result
    }

    fn marker(&self, ui: &mut Ui<'_>, spacing: LineSpacing, text: &str) {
        let theme = ui.theme();
        let size = theme.font_size / theme.text_scale;
        let line = spacing.reading(size) * theme.text_scale;
        if text == "•" {
            Bullet::draw(ui, line);
            return;
        }
        if matches!(text, "[x]" | "[ ]") {
            let icon = if text == "[x]" {
                Icon::SQUARE_CHECK
            } else {
                Icon::SQUARE
            };
            let side = theme.font_size;
            Bullet::task_row(ui, line, |ui| {
                let image = icon.bitmap(ui, theme.foreground);
                ui.image(&image)
                    .size(side, side)
                    .aria_role(Role::Label)
                    .aria_value(text);
            });
            return;
        }
        let digits = self.bullet.map_or(text.len() - 1, |p| p.column_digits);
        Bullet::draw_number(ui, text, digits, line);
    }

    pub(crate) fn frame<T>(
        &self,
        ui: &mut Ui<'_>,
        show_marker: impl FnOnce(&mut Ui<'_>, &str),
        content: impl FnOnce(&mut Ui<'_>) -> T,
    ) -> T {
        let level = self.depth.saturating_sub(1) + self.quotes.saturating_sub(1);
        let indent = level.min(MAX_INDENT_LEVEL) * 20;
        let theme = ui.theme();
        let mut row = ui.row().w_fill().items_start().pl(indent).gap(10);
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
                if let Some(prefix) = self.bullet {
                    // 编号加宽只移动列表标记，保持引用竖线的位置。
                    let inset = prefix.extra_indent(ui) + if self.quotes > 0 { 14. } else { 0. };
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
        spacing: LineSpacing,
        highlights: &[TextHighlight],
        render: impl FnOnce(&mut Ui<'_>, Option<HeadingLevel>, &[Run]) -> Option<Response>,
    ) -> Option<Response> {
        let marker = |ui: &mut Ui<'_>, text: &str| self.marker(ui, spacing, text);
        self.frame(ui, marker, |ui| {
            let theme = ui.theme();
            let size = theme.font_size / theme.text_scale;
            match &self.body {
                Body::Prose(heading, runs) => render(ui, *heading, runs),
                Body::Code(block) => {
                    let name = code::language_name(&block.language);
                    let text = block.text.strip_suffix('\n').unwrap_or(&block.text);
                    let colors = block.syntax.get_or_init(|| code::highlight(name, text));
                    Some(code::show(ui, name, text, colors, highlights))
                }
                Body::Literal(text) => Some(mono_text(ui, text, size, highlights)),
                Body::TableRow(_) => None,
                Body::Rule => {
                    ui.separator();
                    None
                }
            }
        })
    }
}

// 普通标签不提供命中区域，使用只包住代码正文的容器定位鼠标。
fn mono_text(ui: &mut Ui<'_>, text: &str, size: f32, highlights: &[TextHighlight]) -> Response {
    // 让长标识符按可用行宽折行，避免最长单词反过来撑宽整个编辑区。
    let (_, bounds) = ui
        .row()
        .mono()
        .w_fill()
        .overflow_hidden()
        .children_with_response(|ui| {
            let height = (size * 1.5).round();
            if highlights.is_empty() {
                ui.text(text).line_height(height).w(Sizing::Percent(1.));
            } else {
                highlighted_text(ui, text, 0..text.len(), highlights)
                    .line_height(height)
                    .w(Sizing::Percent(1.));
            }
        });
    bounds
}

pub(crate) fn heading_metrics(base: f32, level: HeadingLevel) -> (f32, f32) {
    let ratio = [2., 1.375, 1.25, 1.15, 1.075, 1.][level as usize - 1];
    let size = (base * ratio).round();
    (size, size + 12.)
}

fn show_prose(
    ui: &mut Ui<'_>,
    spacing: LineSpacing,
    heading: Option<HeadingLevel>,
    runs: &[Run],
    align: Align,
) -> Option<String> {
    let theme = ui.theme();
    let base = theme.font_size / theme.text_scale;
    let metrics = match heading {
        Some(level) => heading_metrics(base, level),
        None => (base, spacing.reading(base)),
    };
    reading_text(ui, heading, runs, metrics, align)
}

// CPUI 0.4 会合并两端都是非 ASCII 字符的同字体片段，后段可能从前段起点绘制。
// 插入不同字体的空片段中断合并，不向正文添加字符，也不改变链接和折行位置。
fn separate_runs<K>(line: &mut RichTextUi<'_, '_, K>, left: &str, right: &str) {
    if left.ends_with(|ch: char| !ch.is_ascii()) && right.starts_with(|ch: char| !ch.is_ascii()) {
        line.text("").mono();
    }
}

fn reading_text(
    ui: &mut Ui<'_>,
    heading: Option<HeadingLevel>,
    runs: &[Run],
    (size, height): (f32, f32),
    align: Align,
) -> Option<String> {
    let theme = ui.theme();
    let mixed = runs
        .iter()
        .any(|r| r.style == Style::Code || r.math().is_some());
    if mixed || runs.iter().any(|r| r.marked) {
        return ui.with_theme(theme.with_font_size(size), |ui| {
            let parts: Vec<_> = runs
                .iter()
                .map(|run| Fragment {
                    target: run.target.as_deref(),
                    ..run.fragment(ui, heading)
                })
                .collect();
            ui.column().w_fill().children(|ui| {
                let advance = height * theme.text_scale;
                let mut layout = mixed::Layout::new(ui, &parts, advance, align);
                if !mixed {
                    let (line, _) = text_metrics(ui, ui.theme().font_size);
                    layout = layout.with_leading(advance - line);
                }
                layout.reading(ui)
            })
        });
    }
    ui.rich_text(|line| {
        let mut previous = "";
        for run in runs {
            separate_runs(line, previous, &run.text);
            previous = &run.text;
            let mut span = match run.target.as_deref() {
                Some(target) => line.link(&run.text, target).underline(),
                None => line.text(&run.text),
            };
            if run.style == Style::Destination {
                span = span.text_color(theme.accent);
            }
            if run.bold || heading.is_some() {
                span = span.font_bold();
            }
            if run.italic {
                span = span.italic();
            }
            if run.strike {
                span = span.line_through();
            }
        }
    })
    .text_size(size)
    .line_height(height)
    .text_align(align)
    .w_fill()
    .clicked_key()
    .map(str::to_owned)
}

// 即时模式的预览、选区和编辑框使用同一套字形与字宽。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Weight {
    #[default]
    Normal,
    Bold,
    Overprint,
}

pub(crate) struct TextHighlight {
    pub range: Range<usize>,
    pub color: Color,
}

impl TextHighlight {
    // 折行与字形定位要求色块有序且不重叠。只切开选区边界处的命中，保留选区外的底色。
    pub fn with_selection(
        hits: impl Iterator<Item = Self>,
        selection: Option<&Range<usize>>,
        tint: Color,
    ) -> Vec<Self> {
        let Some(selected) = selection.filter(|range| !range.is_empty()) else {
            return hits.collect();
        };
        let mut result = Vec::new();
        let mut push = |range: Range<usize>, color| {
            if !range.is_empty() {
                result.push(Self { range, color });
            }
        };
        let mut from = selected.start;
        for hit in hits {
            let start = hit.range.start.clamp(selected.start, selected.end);
            let end = hit.range.end.clamp(selected.start, selected.end);
            push(from..start, tint);
            if start == end {
                push(hit.range, hit.color);
            } else {
                push(hit.range.start..start, hit.color);
                push(start..end, over_background(tint, Some(hit.color)));
                push(end..hit.range.end, hit.color);
            }
            from = end;
        }
        push(from..selected.end, tint);
        result
    }

    pub fn overlapping<'a>(items: &'a [Self], range: &Range<usize>) -> &'a [Self] {
        let start = items.partition_point(|hit| hit.range.end <= range.start);
        let rest = &items[start..];
        &rest[..rest.partition_point(|hit| hit.range.start < range.end)]
    }
}

fn over_background(color: Color, background: Option<Color>) -> Color {
    match background {
        Some(base) if color.a < 1. => base.mix(color.alpha(1.), color.a),
        _ => color,
    }
}

pub(crate) fn highlighted_text<'u, 'a>(
    ui: &'u mut Ui<'a>,
    source: &str,
    range: Range<usize>,
    highlights: &[TextHighlight],
) -> Element<'u, 'a, RichText<()>> {
    ui.rich_text::<()>(|line| {
        let mut from = range.start;
        for hit in highlights {
            let start = hit.range.start.max(range.start);
            let end = hit.range.end.min(range.end);
            line.text(&source[from..start]);
            line.text(&source[start..end]).bg(hit.color);
            from = end;
        }
        line.text(&source[from..range.end]);
    })
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Fragment<'a> {
    pub text: &'a str,
    pub weight: Weight,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub target: Option<&'a str>,
    pub syntax: bool,
    pub code: bool,
    pub math: Option<formula::Expression<'a>>,
    pub background: Option<Color>,
}

pub(crate) fn highlight_color(ui: &Ui<'_>) -> Color {
    if ui.theme().is_dark() {
        Color::hex(0x655421)
    } else {
        Color::hex(0xffed9e)
    }
}

impl<'a> Fragment<'a> {
    // 高亮切开的片段按整行定位，避免后面的文字从高亮起点重新绘制。
    fn needs_layout(&self) -> bool {
        self.code || self.math.is_some() || self.background.is_some()
    }

    // 在折行和选区切分前逐段确定字重，只有改变字宽的片段才需要原位重描。
    pub fn bold(mut self, ui: &Ui<'_>) -> Self {
        if self.code {
            return self;
        }
        let fonts = ui.font_system();
        let face = crate::style::body_font(ui.theme().font_size);
        self.weight =
            if (fonts.measure(face, self.text) - fonts.measure(face.bold(), self.text)).abs() > 0.1
            {
                Weight::Overprint
            } else {
                Weight::Bold
            };
        self
    }

    // 仅切开背景色变化的位置，保留原有的粗体、链接、行内代码与作者高亮。
    pub fn push_highlighted(
        self,
        parts: &mut Vec<Self>,
        highlights: impl Iterator<Item = (Range<usize>, Color)>,
    ) {
        if self.math.is_some() {
            let mut part = self;
            if let Some((_, color)) = highlights.into_iter().next() {
                part.background = Some(over_background(color, self.background));
            }
            parts.push(part);
            return;
        }
        let mut from = 0;
        for (range, color) in highlights {
            if range.end <= from {
                continue;
            }
            if from < range.start {
                parts.push(Self {
                    text: &self.text[from..range.start],
                    ..self
                });
            }
            parts.push(Self {
                text: &self.text[range.start.max(from)..range.end],
                background: Some(over_background(color, self.background)),
                ..self
            });
            from = range.end;
        }
        if from < self.text.len() {
            parts.push(Self {
                text: &self.text[from..],
                ..self
            });
        }
    }
}

fn live_fragments<'a>(
    ui: &Ui<'_>,
    heading: Option<HeadingLevel>,
    runs: &'a [Run],
    source: &str,
    highlights: &[TextHighlight],
) -> Vec<Fragment<'a>> {
    let mut parts = Vec::with_capacity(runs.len());
    for run in runs.iter().filter(|r| r.visible()) {
        let mut part = run.fragment(ui, heading);
        part.underline = run.link;
        let hits = TextHighlight::overlapping(highlights, &run.span);
        part.push_highlighted(
            &mut parts,
            hits.iter()
                .filter_map(|hit| Some((run.selected(source, &hit.range)?, hit.color))),
        );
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
            let mut previous = "";
            for part in parts {
                separate_runs(line, previous, part.text);
                previous = part.text;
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
        let mut previous = "";
        for part in parts {
            separate_runs(line, previous, part.text);
            previous = part.text;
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
            if part.underline {
                span = span.underline();
            }
            if part.strike {
                span = span.line_through();
            }
            if !layered && let Some(color) = part.background {
                span.bg(color);
            }
        }
    })
    .w_fill()
}
