use std::ops::Range;
use std::sync::Arc;

use cpui::Align;

use super::{Block, Inline, Run};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HtmlImage {
    pub dark: Option<String>,
    pub link: Option<Arc<str>>,
    pub height: Option<u32>,
    pub percent: Option<f32>,
    pub align: Align,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Picture {
    pub span: Range<usize>,
    pub alt: String,
    pub target: String,
    pub width: Option<u32>,
    pub html: Option<Box<HtmlImage>>,
    label_end: usize,
    width_start: usize,
    implicit_id: Option<Box<str>>,
}

impl Picture {
    // 解析器已经区分了代码、转义符和真正的图片。这里只找说明文字末尾及可选的宽度。
    pub(super) fn new(source: &str, span: Range<usize>, target: &str) -> Option<Self> {
        let raw = source.get(span.clone())?.strip_prefix("![")?;
        let mut level = 0;
        let mut quoted = false;
        let mut end = None;
        for (at, ch) in raw.char_indices() {
            if quoted {
                quoted = false;
                continue;
            }
            match ch {
                '\\' => quoted = true,
                '[' => level += 1,
                ']' if level == 0 => {
                    end = Some(at);
                    break;
                }
                ']' => level -= 1,
                _ => {}
            }
        }
        let end = end?;
        let label = &raw[..end];
        let (alt, width) = label
            .rsplit_once('|')
            .filter(|(alt, _)| {
                alt.bytes()
                    .rev()
                    .take_while(|&b| b == b'\\')
                    .count()
                    .is_multiple_of(2)
            })
            .and_then(|(alt, text)| {
                let width = text.parse::<u32>().ok()?;
                (1..=32768).contains(&width).then_some((alt, Some(width)))
            })
            .unwrap_or((label, None));
        Some(Self {
            span,
            alt: alt
                .replace("\\[", "[")
                .replace("\\]", "]")
                .replace("\\|", "|")
                .replace("\\\\", "\\"),
            target: target.to_owned(),
            width,
            html: None,
            label_end: label.len() + 2,
            width_start: alt.len() + 2,
            implicit_id: matches!(&raw[end + 1..], "" | "[]").then(|| label.into()),
        })
    }

    pub(super) fn from_html(
        span: Range<usize>,
        alt: String,
        target: String,
        width: Option<u32>,
        html: HtmlImage,
    ) -> Self {
        Self {
            span,
            alt,
            target,
            width,
            html: Some(Box::new(html)),
            label_end: 0,
            width_start: 0,
            implicit_id: None,
        }
    }

    pub(crate) fn display_width(&self, (w, h): (u32, u32), available: f32) -> Option<u32> {
        let Some(html) = &self.html else {
            return self.width;
        };
        if let Some(percent) = html.percent {
            return Some((available * percent).round().max(1.) as u32);
        }
        self.width.or_else(|| {
            html.height
                .map(|height| (height as f32 * w as f32 / h.max(1) as f32).round().max(1.) as u32)
        })
    }

    pub(crate) fn width_range(&self) -> Range<usize> {
        self.span.start + self.width_start..self.span.start + self.label_end
    }

    pub(crate) fn width_change(&self, width: Option<u32>) -> (Range<usize>, String) {
        let mut text = width
            .map(|w| format!("|{}", w.clamp(1, 32768)))
            .unwrap_or_default();
        let mut range = self.width_range();
        // 缩略引用以说明本身为标识。改宽前把原标识写全，以免图片找不到定义。
        if let Some(id) = &self.implicit_id {
            range.end = self.span.end;
            text.push_str(&format!("][{id}]"));
        }
        (range, text)
    }

    // 宽度与图片路径一起折叠。混排时预览和当前段落都只显示说明文字。
    pub(super) fn fold_width(&self, source: &str, mark: &mut Inline, runs: &mut Vec<Run>) {
        let width = self.width_range();
        if !width.is_empty()
            && width.end == mark.inner.end
            && let Some(last) = runs.last_mut()
            && last.span.end == width.end
            && last.span.start <= width.start
            && last.text.ends_with(&source[width.clone()])
        {
            mark.inner.end = width.start;
            last.span.end = width.start;
            last.text.truncate(last.text.len() - width.len());
            if last.text.is_empty() {
                runs.pop();
            }
        }
    }

    // 只替换目标部分，保留说明、宽度、标题及原有空白。引用式图片在替换时单独转为行内引用。
    pub(crate) fn destination(&self, source: &str) -> Option<Range<usize>> {
        if self.html.is_some() {
            return None;
        }
        let raw = source.get(self.span.clone())?;
        let tail = raw
            .get(self.label_end..)?
            .strip_prefix("](")?
            .strip_suffix(')')?
            .trim_start();
        let start = self.span.end - 1 - tail.len();
        let mut escaped = false;
        let angled = tail.starts_with('<');
        for (at, ch) in tail.char_indices() {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if angled && ch == '>' {
                return Some(start..start + at + 1);
            } else if !angled && ch.is_whitespace() {
                return Some(start..start + at);
            }
        }
        Some(start..start + tail.len())
    }

    pub(crate) fn replace(&self, source: &str, address: &str) -> String {
        let mut raw = source[self.span.clone()].to_owned();
        if let Some(range) = self.destination(source) {
            raw.replace_range(
                range.start - self.span.start..range.end - self.span.start,
                address,
            );
        } else {
            raw.truncate(self.label_end + 1);
            raw.push_str(&format!("({address})"));
        }
        raw
    }
}

pub(super) enum Part<'a> {
    Text(&'a [Run]),
    Image(&'a Picture),
}

impl Block {
    pub(crate) fn picture_row(&self) -> bool {
        self.pictures.len() > 1
            && self.pictures.iter().all(|p| p.html.is_some())
            && matches!(&self.body, super::Body::Prose(_, runs) if runs.is_empty())
    }

    pub(crate) fn images_only(&self, source: &str) -> bool {
        if self.pictures.is_empty() {
            return false;
        }
        if self.html_align.is_some() || self.pictures.iter().all(|p| p.html.is_some()) {
            return matches!(&self.body, super::Body::Prose(_, runs) if runs.is_empty());
        }
        let mut cursor = self.content_range().start;
        for picture in &self.pictures {
            if !source
                .get(cursor..picture.span.start)
                .is_some_and(|s| s.trim().is_empty())
            {
                return false;
            }
            cursor = picture.span.end;
        }
        source
            .get(cursor..self.range.end)
            .is_some_and(|s| s.trim().is_empty())
    }

    // 正文与图片按源码顺序交替显示。块级图片自身占行，避免额外绘制说明和目标。
    pub(super) fn parts<'a>(&'a self, mut runs: &'a [Run]) -> Vec<Part<'a>> {
        let mut parts = Vec::new();
        for picture in &self.pictures {
            let n = runs.partition_point(|r| r.span.end <= picture.span.start);
            let before = &runs[..n];
            if let Some(text) = trimmed(before) {
                parts.push(Part::Text(text));
            }
            parts.push(Part::Image(picture));
            runs = &runs[n..];
            let n = runs.partition_point(|r| r.span.start < picture.span.end);
            runs = &runs[n..];
        }
        if let Some(text) = trimmed(runs) {
            parts.push(Part::Text(text));
        }
        parts
    }
}

fn trimmed(mut runs: &[Run]) -> Option<&[Run]> {
    while runs.first().is_some_and(|r| r.text.trim().is_empty()) {
        runs = &runs[1..];
    }
    while runs.last().is_some_and(|r| r.text.trim().is_empty()) {
        runs = &runs[..runs.len() - 1];
    }
    (!runs.is_empty()).then_some(runs)
}
