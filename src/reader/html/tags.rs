use std::ops::Range;

use cpui::Align;
use pulldown_cmark::{Event, LinkType, Tag, TagEnd};
use pulldown_cmark_escape::escape_html;

use crate::document::images;
use crate::reader::markup::inline::{Mark, parse};
use crate::reader::{Block, Body, Picture, Run, Style, links};

use super::{Html, Media};

fn link(address: &str) -> Event<'static> {
    let address = address
        .strip_prefix('#')
        .and_then(links::fragment)
        .map_or_else(|| address.to_owned(), |name| format!("#{name}"));
    Event::Start(Tag::Link {
        link_type: LinkType::Inline,
        dest_url: address.into(),
        title: "".into(),
        id: "".into(),
    })
}

fn image(picture: &Picture, media: &mut Media<'_>) -> Event<'static> {
    if media.kind == Html::Offline && images::remote_url(&picture.target).is_some() {
        Event::Text(format!("{}（网络图片）", picture.alt).into())
    } else {
        media.image(picture, "")
    }
}

pub(super) struct Pending {
    pub index: usize,
    pub span: Range<usize>,
    pub link: bool,
}

pub(super) fn inline(
    source: &str,
    events: &mut [Event<'_>],
    pending: &[Pending],
    media: &mut Media<'_>,
) {
    let Some(marks) = parse(source, pending.iter().map(|p| p.span.clone())) else {
        return;
    };
    let mut anchor = false;
    for (item, mark) in pending.iter().zip(marks) {
        events[item.index] = match mark {
            Mark::Open(name, format) if name == "a" => {
                if let Some(url) = format.link.filter(|_| !item.link) {
                    anchor = true;
                    link(&url)
                } else {
                    Event::Text("".into())
                }
            }
            Mark::Close(name) if name == "a" => {
                if std::mem::take(&mut anchor) {
                    Event::End(TagEnd::Link)
                } else {
                    Event::Text("".into())
                }
            }
            Mark::Open(name, _) => Event::InlineHtml(format!("<{name}>").into()),
            Mark::Close(name) => Event::InlineHtml(format!("</{name}>").into()),
            Mark::Break => Event::HardBreak,
            Mark::Image(pic) if item.link || anchor => image(&pic, media),
            Mark::Image(pic) => media.image(&pic, ""),
            Mark::Hidden => Event::Text("".into()),
        };
    }
}

fn text(run: &Run, out: &mut Vec<Event<'_>>) {
    if let Some(url) = &run.target {
        out.push(link(url));
    }
    let tags = [
        (run.bold, "strong"),
        (run.italic, "em"),
        (run.strike, "del"),
        (run.marked, "mark"),
        (run.style == Style::Code, "code"),
    ];
    for (_, name) in tags.iter().filter(|(on, _)| *on) {
        out.push(Event::InlineHtml(format!("<{name}>").into()));
    }
    if run.text == "\n" {
        out.push(Event::HardBreak);
    } else {
        out.push(Event::Text(run.text.clone().into()));
    }
    for (_, name) in tags.iter().rev().filter(|(on, _)| *on) {
        out.push(Event::InlineHtml(format!("</{name}>").into()));
    }
    if run.target.is_some() {
        out.push(Event::End(TagEnd::Link));
    }
}

// 只从已解析的排版数据重建标签，文稿中的脚本、事件属性和样式表不会进入导出页面。
pub(super) fn block(
    block: Block,
    id: Option<String>,
    out: &mut Vec<Event<'_>>,
    media: &mut Media<'_>,
) {
    let align = match block.align() {
        Align::Center => "center",
        Align::End => "right",
        _ => "left",
    };
    let row = block.picture_row();
    let Body::Prose(level, runs) = block.body else {
        return;
    };
    let name = level.map_or_else(|| "p".to_owned(), |level| level.to_string());
    let mut tag = format!("<{name} align=\"{align}\"");
    if let Some(id) = id {
        tag.push_str(" id=\"");
        escape_html(&mut tag, &id).unwrap();
        tag.push('"');
    }
    tag.push('>');
    out.push(Event::Html(tag.into()));
    let mut runs = runs.iter().peekable();
    for (i, picture) in block.pictures.into_iter().enumerate() {
        if i > 0 && row {
            out.push(Event::Text(" ".into()));
        }
        while let Some(run) = runs.next_if(|r| r.span.end <= picture.span.start) {
            text(run, out);
        }
        if let Some(url) = picture.html.as_ref().and_then(|img| img.link.as_deref()) {
            out.push(link(url));
            out.push(image(&picture, media));
            out.push(Event::End(TagEnd::Link));
        } else {
            out.push(media.image(&picture, ""));
        }
    }
    for run in runs {
        text(run, out);
    }
    out.push(Event::Html(format!("</{name}>\n").into()));
}
