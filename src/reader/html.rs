use std::fmt::Write;
use std::ops::Range;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cpui::ClipboardImage;
use pulldown_cmark::{Event, LinkType, Tag, TagEnd, html::push_html};
use pulldown_cmark_escape::escape_html;

use crate::document::images;
use crate::file;

use super::{InlineStyle, Picture, Reader, events, links, outline, table};

#[cfg(test)]
mod tests;

pub(crate) fn export(
    source: &str,
    title: &str,
    note: Option<&Path>,
    path: &Path,
) -> Result<(), String> {
    file::export(
        path,
        "html",
        || Ok(render(source, title, note).into_bytes()),
    )
}

fn render(source: &str, title: &str, note: Option<&Path>) -> String {
    let mut page = String::from(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data: https: http:; base-uri 'none'; form-action 'none'">
<meta name="referrer" content="no-referrer">
<title>"#,
    );
    escape_html(&mut page, title).unwrap();
    page.push_str("</title>\n<style>\n");
    page.push_str(include_str!("html.css"));
    page.push_str("</style>\n</head>\n<body>\n<main>\n");
    push_html(&mut page, body(source, note).into_iter());
    page.push_str("</main>\n</body>\n</html>\n");
    page
}

fn body<'a>(source: &'a str, note: Option<&Path>) -> Vec<Event<'a>> {
    let headings = outline(source);
    let mut anchors = links::anchors(&headings);
    let marks = delimiters(source);
    let mut result = Vec::new();
    let mut input = events(source);
    let mut link = false;
    let mut in_cell = false;
    let mut nested = 0;
    while let Some((mut event, span)) = input.next() {
        match &mut event {
            Event::Start(Tag::TableCell) => in_cell = true,
            Event::End(TagEnd::TableCell) => in_cell = false,
            Event::Start(Tag::Item | Tag::BlockQuote(_)) => nested += 1,
            Event::End(TagEnd::Item | TagEnd::BlockQuote(_)) => nested -= 1,
            Event::Start(Tag::Paragraph) if nested == 0 => {
                let line = source[..span.start].rfind('\n').map_or(0, |i| i + 1);
                result.push(event);
                push_indent(&mut result, &source[line..]);
                continue;
            }
            Event::Start(Tag::Heading { id, .. }) => {
                *id = anchors.next().map(|(_, name)| name.into());
            }
            Event::Start(Tag::Image {
                dest_url, title, ..
            }) => {
                // 图片说明已经过解析。消费整个说明，防止其中的嵌套标记重复输出。
                let mut depth = 1;
                for (child, _) in input.by_ref() {
                    match child {
                        Event::Start(Tag::Image { .. }) => depth += 1,
                        Event::End(TagEnd::Image) => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
                if let Some(picture) = Picture::new(source, span, dest_url) {
                    result.push(image(&picture, title, note));
                }
                continue;
            }
            Event::Start(Tag::Link {
                dest_url,
                link_type,
                ..
            }) => {
                link = false;
                if let Some(fragment) = dest_url.strip_prefix('#').and_then(links::fragment) {
                    *dest_url = format!("#{fragment}").into();
                } else if *link_type != LinkType::Email && !safe_link(dest_url) {
                    continue;
                }
                link = true;
            }
            Event::End(TagEnd::Link) if !link => continue,
            // 仅在单元格内将无属性的换行标签转为换行事件，其余原始 HTML 始终作为文字。
            Event::InlineHtml(tag) if in_cell && table::is_line_break(tag) => {
                event = Event::HardBreak;
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                event = Event::Text(std::mem::replace(text, "".into()));
            }
            Event::SoftBreak | Event::HardBreak => {
                result.push(Event::HardBreak);
                if nested == 0 {
                    push_indent(&mut result, &source[span.end..]);
                }
                continue;
            }
            Event::Text(text) if !marks.is_empty() && **text == source[span.clone()] => {
                marked_text(&mut result, source, span, &marks);
                continue;
            }
            _ => {}
        }
        result.push(event);
    }
    result
}

fn push_indent(events: &mut Vec<Event<'_>>, line: &str) {
    let count = line.bytes().take_while(|&b| b == b' ').count();
    if count > 0 {
        events.push(Event::Text("\u{a0}".repeat(count).into()));
    }
}

fn safe_link(address: &str) -> bool {
    if links::external(address) {
        return true;
    }
    let address = address.trim();
    !address.is_empty()
        && !address.starts_with("//")
        && !address.contains(['\\', ':'])
        && !address.contains(char::is_control)
}

fn image(picture: &Picture, title: &str, note: Option<&Path>) -> Event<'static> {
    let mut tag = String::from("<img alt=\"");
    escape_html(&mut tag, &picture.alt).unwrap();
    if !title.is_empty() {
        tag.push_str("\" title=\"");
        escape_html(&mut tag, title).unwrap();
    }
    if let Some(width) = picture.width {
        write!(tag, "\" width=\"{width}").unwrap();
    }
    if images::remote_url(&picture.target).is_some() {
        // 导出时不等待网络，保留原始地址交给打开页面的浏览器加载。
        tag.push_str("\" loading=\"lazy\" src=\"");
        escape_html(&mut tag, &picture.target).unwrap();
    } else {
        // 仅嵌入编辑器能解码的本地图像，重新编码像素，排除原文件的附加数据。
        let bitmap = images::resolve(note, &picture.target).and_then(|path| images::load(&path));
        let Some(png) = bitmap.as_ref().and_then(ClipboardImage::from_bitmap) else {
            return Event::Text(format!("{}（{}）", picture.alt, picture.target).into());
        };
        tag.push_str("\" src=\"data:image/png;base64,");
        STANDARD.encode_string(png.png(), &mut tag);
    }
    tag.push_str("\">");
    Event::InlineHtml(tag.into())
}

fn delimiters(source: &str) -> Vec<(usize, &'static str)> {
    if !source.contains("==") {
        return Vec::new();
    }
    Reader::parse(source)
        .blocks
        .into_iter()
        .flat_map(|block| block.inline)
        .filter(|mark| mark.style == InlineStyle::Highlight)
        .flat_map(|mark| [(mark.outer.start, "<mark>"), (mark.inner.end, "</mark>")])
        .collect()
}

fn marked_text<'a>(
    result: &mut Vec<Event<'a>>,
    source: &'a str,
    span: Range<usize>,
    marks: &[(usize, &'static str)],
) {
    let mut start = span.start;
    let first = marks.partition_point(|&(at, _)| at < start);
    for &(at, tag) in marks[first..]
        .iter()
        .take_while(|&&(at, _)| at + 2 <= span.end)
    {
        if start < at {
            result.push(Event::Text(source[start..at].into()));
        }
        result.push(Event::InlineHtml(tag.into()));
        start = at + 2;
    }
    if start < span.end {
        result.push(Event::Text(source[start..span.end].into()));
    }
}
