use std::fmt::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cpui::ClipboardImage;
use pulldown_cmark::{Event, LinkType, Tag, TagEnd, html::push_html};
use pulldown_cmark_escape::escape_html;

use crate::document::images;
use crate::file;

use super::formula::{Export, Mode, currency_range};
use super::{InlineStyle, Picture, Reader, events, links, outline, table};

#[cfg(test)]
mod tests;

#[cfg(test)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Html {
    Standard,
    Offline,
}

impl Html {
    pub(crate) fn generate(
        self,
        source: &str,
        title: &str,
        note: Option<&Path>,
        control: &file::Control,
    ) -> Result<file::Rendered, String> {
        control.check()?;
        let mut page = String::from(
            r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:"#,
        );
        if self == Self::Standard {
            page.push_str(" https: http:");
        }
        page.push_str(
            r#"; base-uri 'none'; form-action 'none'">
<meta http-equiv="x-dns-prefetch-control" content="off">
<meta name="referrer" content="no-referrer">
<title>"#,
        );
        escape_html(&mut page, title).unwrap();
        page.push_str("</title>\n<style>\n");
        page.push_str(include_str!("html.css"));
        page.push_str("</style>\n</head>\n<body>\n<main>\n");
        let mut media = Media {
            kind: self,
            note,
            last: None,
            missing: None,
        };
        let events = body(source, &mut media, control)?;
        control.check()?;
        push_html(&mut page, events.into_iter());
        page.push_str("</main>\n</body>\n</html>\n");
        Ok(file::Rendered {
            bytes: page.into_bytes(),
            missing_image: media.missing,
        })
    }
}

struct Media<'a> {
    kind: Html,
    note: Option<&'a Path>,
    last: Option<(PathBuf, Option<String>)>,
    missing: Option<usize>,
}

impl Media<'_> {
    fn embedded(&mut self, target: &str) -> Option<&str> {
        let path = images::resolve(self.note, target)?;
        // 只复用最近一张图的编码，连续插图不会同时持有所有解码后的像素。
        if self.last.as_ref().is_none_or(|(last, _)| *last != path) {
            let data = self.encode(&path);
            self.last = Some((path, data));
        }
        self.last.as_ref()?.1.as_deref()
    }

    fn encode(&self, path: &Path) -> Option<String> {
        if self.kind == Html::Offline && !file::local_reference(path).ok()? {
            return None;
        }
        let bitmap = images::load(path)?;
        let png = ClipboardImage::from_bitmap(&bitmap)?;
        Some(STANDARD.encode(png.png()))
    }

    fn image(&mut self, picture: &Picture, title: &str) -> Event<'static> {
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
            if self.kind == Html::Offline {
                return offline_link(picture);
            }
            tag.push_str("\" loading=\"lazy\" src=\"");
            escape_html(&mut tag, &picture.target).unwrap();
        } else if let Some(encoded) = self.embedded(&picture.target) {
            tag.push_str("\" src=\"data:image/png;base64,");
            tag.push_str(encoded);
        } else {
            self.missing.get_or_insert(picture.span.start);
            return Event::Text(format!("{}（{}）", picture.alt, picture.target).into());
        }
        tag.push_str("\">");
        Event::InlineHtml(tag.into())
    }
}

fn offline_link(picture: &Picture) -> Event<'static> {
    let mut tag = String::from("<a rel=\"noreferrer\" href=\"");
    escape_html(&mut tag, &picture.target).unwrap();
    tag.push_str("\">");
    if !picture.alt.is_empty() {
        escape_html(&mut tag, &picture.alt).unwrap();
        tag.push_str(" · ");
    }
    tag.push_str("查看网络图片</a>");
    Event::InlineHtml(tag.into())
}

#[cfg(test)]
fn render(source: &str, title: &str, note: Option<&Path>) -> String {
    let result = Html::Standard
        .generate(source, title, note, &file::Control::default())
        .unwrap();
    String::from_utf8(result.bytes).unwrap()
}

fn formula(export: &mut Export, mode: Mode, raw: &str, tex: &str) -> Event<'static> {
    let mut html = String::new();
    let mut escaped = String::new();
    escape_html(&mut escaped, raw).unwrap();
    let rendered = export
        .raster(mode, tex.trim())
        .and_then(|(bitmap, dimensions)| {
            let png = ClipboardImage::from_bitmap(&bitmap).ok_or("无法编码公式图像")?;
            Ok((png, dimensions))
        });
    if mode == Mode::Display {
        html.push_str(r#"<span class="math-display">"#);
    }
    match rendered {
        Ok((png, dimensions)) => {
            write!(html,r#"<img class="math" alt="{escaped}" style="width:{:.4}em;vertical-align:-{:.4}em" src="data:image/png;base64,"#,dimensions.width,dimensions.below).unwrap();
            STANDARD.encode_string(png.png(), &mut html);
            html.push_str("\">");
        }
        Err(reason) => {
            write!(
                html,
                r#"<span class="math-error" title="{reason}">{escaped}</span>"#
            )
            .unwrap();
        }
    }
    if mode == Mode::Display {
        html.push_str("</span>");
    }
    Event::InlineHtml(html.into())
}

fn body<'a>(
    source: &'a str,
    media: &mut Media<'_>,
    control: &file::Control,
) -> Result<Vec<Event<'a>>, String> {
    let headings = outline(source);
    let mut anchors = links::anchors(&headings);
    let marks = delimiters(source);
    let mut result = Vec::new();
    let mut input = events(source);
    let mut math = Export::default();
    let mut link = false;
    let mut in_cell = false;
    let mut nested = 0;
    while let Some((mut event, span)) = input.next() {
        control.check()?;
        match &mut event {
            Event::InlineMath(_) if currency_range(source, &span) => {
                event = Event::Text(source[span].into());
            }
            Event::InlineMath(tex) => event = formula(&mut math, Mode::Inline, &source[span], tex),
            Event::DisplayMath(tex) => {
                event = formula(&mut math, Mode::Display, &source[span], tex)
            }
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
                    // 外层已经是链接时保留原本的目的地，避免生成嵌套链接。
                    if link && media.kind == Html::Offline && images::remote_url(dest_url).is_some()
                    {
                        result.push(Event::Text(format!("{}（网络图片）", picture.alt).into()));
                    } else {
                        result.push(media.image(&picture, title));
                    }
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
            Event::End(TagEnd::Link) => {
                if !link {
                    continue;
                }
                link = false;
            }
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
    Ok(result)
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
