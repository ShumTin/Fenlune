use html5gum::StartTag;

use crate::editor::link;

pub(super) fn attr<'a>(tag: &'a StartTag<()>, name: &str) -> Option<&'a str> {
    std::str::from_utf8(tag.attributes.get(name.as_bytes())?).ok()
}

fn destination(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.contains(char::is_control) {
        return None;
    }
    if let Some((scheme, _)) = url.split_once(':')
        && !scheme.contains(['/', '?', '#'])
        && !matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "mailto" | "tel"
        )
    {
        return None;
    }
    Some(link::address(url))
}

pub(super) fn image(tag: &StartTag<()>) -> String {
    let alt = attr(tag, "alt").unwrap_or_default();
    match attr(tag, "src").and_then(destination) {
        Some(src) => link::image_reference(alt, &src),
        None => alt.to_owned(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MarkerFont {
    Wingdings,
    Other,
}

#[derive(Default)]
pub(super) struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    highlight: bool,
    pub word_list: Option<u32>,
    pub word_marker: bool,
    pub marker_font: Option<MarkerFont>,
}

impl Style {
    pub fn of(tag: &StartTag<()>) -> Self {
        let name = tag.name.as_slice();
        let mut style = Self {
            bold: matches!(name, b"strong" | b"b"),
            italic: matches!(name, b"em" | b"i"),
            strike: matches!(name, b"s" | b"del" | b"strike"),
            highlight: name == b"mark",
            ..Self::default()
        };
        // 浏览器和办公软件也会把行内格式直接写在 span 的样式中。
        let css = attr(tag, "style").unwrap_or_default().to_ascii_lowercase();
        for rule in css.split(';') {
            let Some((key, value)) = rule.split_once(':') else {
                continue;
            };
            let value = value.trim().trim_end_matches("!important").trim_end();
            match key.trim() {
                "font-weight" => {
                    style.bold = matches!(value, "bold" | "bolder")
                        || value.parse::<u16>().is_ok_and(|weight| weight >= 600);
                }
                "font-style" => style.italic = matches!(value, "italic" | "oblique"),
                "mso-highlight" => style.highlight = !matches!(value, "" | "none" | "auto"),
                "font-family" => {
                    let first = value.split(',').next().unwrap_or_default().trim();
                    style.marker_font = Some(match first.trim_matches(['\'', '"']) {
                        "wingdings" => MarkerFont::Wingdings,
                        _ => MarkerFont::Other,
                    });
                }
                "mso-list" if name == b"span" => style.word_marker = value == "ignore",
                "mso-list" if name == b"p" => {
                    // Word 以 lfo 后的编号区分列表，编号所在的 span 只有 Ignore 样式。
                    style.word_list = value
                        .split_ascii_whitespace()
                        .find_map(|part| part.strip_prefix("lfo")?.parse().ok());
                }
                "text-decoration" | "text-decoration-line" => {
                    style.strike = value.split_whitespace().any(|v| v == "line-through");
                }
                _ => {}
            }
        }
        style
    }

    pub fn wrap(&self, tag: &StartTag<()>, text: &str) -> Option<String> {
        let body = text.trim();
        if body.is_empty() {
            return None;
        }
        let mut marker = String::new();
        if self.highlight {
            marker.push_str("==");
        }
        if self.strike {
            marker.push_str("~~");
        }
        if self.bold {
            marker.push_str("**");
        }
        if self.italic {
            marker.push('*');
        }
        let link = (tag.name == b"a")
            .then(|| attr(tag, "href").and_then(destination))
            .flatten();
        if marker.is_empty() && link.is_none() {
            return None;
        }
        let closing: String = marker.chars().rev().collect();
        let label = format!("{marker}{body}{closing}");
        let label = match link {
            Some(url) => format!("[{label}]({url})"),
            None => label,
        };
        Some(text.replacen(body, &label, 1))
    }
}
