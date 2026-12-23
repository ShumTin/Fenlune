use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use percent_encoding::percent_decode_str;

use super::markup::inline::Mark;
use super::{Body, Heading, Picture, markup};

pub(crate) enum Reference {
    Image(String),
    Link(String),
}

pub(crate) type References = Vec<(Range<usize>, Reference)>;

fn image_targets(items: &mut References, picture: Picture) {
    items.push((picture.span.clone(), Reference::Image(picture.target)));
    if let Some(dark) = picture.html.and_then(|html| html.dark) {
        items.push((picture.span, Reference::Image(dark)));
    }
}

// 检查只使用实际参与排版的地址，跳过脚本、代码示例及未能配对的标签。
pub(crate) fn block_targets(source: &str, span: Range<usize>, items: &mut References) {
    let Some(blocks) = markup::blocks(source, span) else {
        return;
    };
    for block in blocks {
        let mut previous = None;
        if let Body::Prose(_, runs) = block.body {
            for run in runs {
                if let Some(url) = run.target
                    && previous.as_ref().is_none_or(|p| !Arc::ptr_eq(p, &url))
                {
                    items.push((run.span, Reference::Link(url.to_string())));
                    previous = Some(url);
                }
            }
        }
        for picture in block.pictures {
            if let Some(url) = picture.html.as_ref().and_then(|html| html.link.as_ref()) {
                items.push((picture.span.clone(), Reference::Link(url.to_string())));
            }
            image_targets(items, picture);
        }
    }
}

pub(crate) fn inline_targets(source: &str, spans: &[Range<usize>], items: &mut References) {
    let Some(marks) = markup::inline::parse(source, spans.iter().cloned()) else {
        return;
    };
    for (span, mark) in spans.iter().zip(marks) {
        match mark {
            Mark::Open(name, ref format)
                if name == "a"
                    && let Some(url) = &format.link =>
            {
                items.push((span.clone(), Reference::Link(url.to_string())));
            }
            Mark::Image(picture) => image_targets(items, *picture),
            _ => {}
        }
    }
}

pub(crate) fn web_address(address: &str) -> bool {
    let Some((scheme, rest)) = address.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !host.is_empty()
        && !host.contains('@')
        && !host.contains(char::is_whitespace)
        && !address.contains(['"', '\\', '<', '>'])
        && !address.contains(char::is_control)
}

pub(crate) fn external(address: &str) -> bool {
    if web_address(address) {
        return true;
    }
    let Some((scheme, rest)) = address.split_once(':') else {
        return false;
    };
    if address.contains(['"', '\\', '<', '>']) || address.contains(char::is_control) {
        return false;
    }
    match scheme.to_ascii_lowercase().as_str() {
        "mailto" => rest
            .split('?')
            .next()
            .is_some_and(|email| email.contains('@')),
        "tel" => {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_digit() || "+-(). ".contains(c))
        }
        _ => false,
    }
}

pub(super) fn safe_link(address: &str) -> bool {
    if external(address) {
        return true;
    }
    let address = address.trim();
    !address.is_empty()
        && !address.starts_with("//")
        && !address.contains(['\\', ':'])
        && !address.contains(char::is_control)
}

fn slug(title: &str) -> String {
    let mut result = String::new();
    for ch in title.trim().chars() {
        if ch.is_whitespace() {
            result.push('-');
        } else if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
            result.extend(ch.to_lowercase());
        }
    }
    if result.is_empty() {
        "section".into()
    } else {
        result
    }
}

pub(crate) fn fragment(text: &str) -> Option<String> {
    let title = percent_decode_str(text).decode_utf8().ok()?;
    (!title.is_empty()).then(|| slug(&title))
}

// 文内跳转和导出共用一套标题编号，同名标题依次追加 -1、-2。
pub(crate) fn anchors(headings: &[Heading]) -> impl Iterator<Item = (usize, String)> {
    let mut used = HashMap::new();
    headings.iter().map(move |heading| {
        let base = slug(&heading.title);
        let mut id = base.clone();
        let mut index = *used.get(&base).unwrap_or(&0);
        while used.contains_key(&id) {
            index += 1;
            id = format!("{base}-{index}");
        }
        used.insert(base, index);
        if index != 0 {
            used.insert(id.clone(), 0);
        }
        (heading.offset, id)
    })
}
