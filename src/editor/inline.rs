use std::borrow::Cow;
use std::ops::Range;

use cpui::{Font, Key, Rect, TextSelection, Ui};

use crate::reader::{Inline, InlineStyle, hit};

use super::format::Edit;
use super::history::replacement;

#[derive(PartialEq)]
enum Edge {
    Open,
    Close,
}

#[derive(Default)]
struct Fragment<'a> {
    text: &'a str,
    bold: bool,
    italic: bool,
    link: bool,
    syntax: bool,
}

struct Marker {
    source: Range<usize>,
    shown: Range<usize>,
    edge: Edge,
    style: InlineStyle,
}

// Shift 逐字扩选时跳过格式符，跨越单侧定界符时复制正文，避免复制出半对标记。
// CPUI 在首轮消耗按键，随后的布局再按新选区展开。
pub(super) fn selects_text(ui: &Ui<'_>, inline: &[Inline], selection: &Range<usize>) -> bool {
    let input = ui.input();
    match input.keys.as_slice() {
        [Key::Left | Key::Right] => input.shift,
        [Key::Copy | Key::Cut] => inline.iter().any(|part| {
            part.inner.contains(&selection.start) && selection.end >= part.outer.end
                || selection.start <= part.outer.start
                    && selection.end > part.inner.start
                    && selection.end <= part.inner.end
        }),
        _ => false,
    }
}

// 全文和历史始终使用源码字节位置。只有当前输入框使用隐藏标记后的局部位置。
pub(super) struct Projection<'a> {
    pub text: Cow<'a, str>,
    source: &'a str,
    start: usize,
    markers: Vec<Marker>,
    inline: &'a [Inline],
}

impl<'a> Projection<'a> {
    pub fn new(
        source: &'a str,
        range: Range<usize>,
        inline: &'a [Inline],
        selected: Range<usize>,
    ) -> Self {
        let mut markers = Vec::new();
        // 光标在标记内或选区与其相交就展开。停在起始标记之前或结束标记之后时收起。
        for part in inline {
            let active = selected.start < part.outer.end && selected.end > part.outer.start;
            for (edge, source) in [
                (Edge::Open, part.outer.start..part.inner.start),
                (Edge::Close, part.inner.end..part.outer.end),
            ] {
                markers.push(Marker {
                    shown: if active { source.clone() } else { 0..0 },
                    source,
                    edge,
                    style: part.style,
                });
            }
        }
        let start = range.start;
        let text = if markers.is_empty() {
            Cow::Borrowed(&source[range])
        } else {
            markers.sort_unstable_by_key(|m| m.source.start);
            let mut text = String::with_capacity(range.len());
            let mut from = start;
            for marker in &mut markers {
                text.push_str(&source[from..marker.source.start]);
                let start = text.len();
                if !marker.shown.is_empty() {
                    text.push_str(&source[marker.source.clone()]);
                }
                marker.shown = start..text.len();
                from = marker.source.end;
            }
            text.push_str(&source[from..range.end]);
            Cow::Owned(text)
        };
        Self {
            text,
            source,
            start,
            markers,
            inline,
        }
    }

    pub fn styled(&self) -> bool {
        !self.markers.is_empty()
    }

    fn hidden(&self) -> impl Iterator<Item = &Marker> {
        self.markers.iter().filter(|m| m.shown.is_empty())
    }

    pub fn folded(&self) -> bool {
        self.hidden().next().is_some()
    }

    fn visible(&self, pos: usize) -> usize {
        let hidden: usize = self
            .hidden()
            .take_while(|m| m.source.start < pos)
            .map(|m| m.source.end.min(pos) - m.source.start)
            .sum();
        pos.saturating_sub(self.start) - hidden
    }

    pub fn selection(&self, full: TextSelection) -> Range<usize> {
        self.visible(full.anchor)..self.visible(full.caret)
    }

    // 同一可见位置可能对应标记的两端。光标停在格式外，选区两端贴着选中的文字。
    fn caret(&self, pos: usize) -> usize {
        self.start
            + pos
            + self
                .hidden()
                .take_while(|m| {
                    m.shown.start < pos || m.shown.start == pos && m.edge == Edge::Close
                })
                .map(|m| m.source.len())
                .sum::<usize>()
    }

    // 折叠时标记内外看起来是同一个位置。点在文字边缘时优先进入格式内部。
    pub fn text_edge(&self, pos: usize) -> usize {
        let mut inside = None;
        for marker in self.hidden().filter(|m| m.shown.start == pos) {
            match marker.edge {
                Edge::Open => inside = Some(marker.source.end),
                Edge::Close => return marker.source.start,
            }
        }
        inside.unwrap_or_else(|| self.caret(pos))
    }

    fn selected(&self, range: Range<usize>) -> Range<usize> {
        let mut start = self.start + range.start;
        let mut end = self.start + range.end;
        for marker in self.hidden() {
            if marker.shown.start <= range.start {
                start += marker.source.len();
            }
            if marker.shown.start < range.end {
                end += marker.source.len();
            }
        }
        start..end
    }

    pub fn offset_at(&self, ui: &Ui<'_>, bounds: Rect, point: (f32, f32), advance: f32) -> usize {
        let pos = hit::offset_at(
            ui,
            &self.text,
            0..self.text.len(),
            None,
            bounds,
            point,
            advance,
        );
        self.caret(pos)
    }

    pub fn preview_selection(&self, anchor: usize, caret: usize) -> Range<usize> {
        self.source_selection(self.visible(anchor), self.visible(caret))
    }

    pub fn source_selection(&self, anchor: usize, caret: usize) -> Range<usize> {
        if anchor == caret {
            let pos = self.caret(caret);
            return pos..pos;
        }
        let mut range = self.selected(anchor.min(caret)..anchor.max(caret));
        if anchor > caret {
            std::mem::swap(&mut range.start, &mut range.end);
        }
        range
    }

    pub fn edit(&self, full: TextSelection, value: &str, caret: usize) -> Edit {
        // 先按光标和未改动的后缀确定编辑位置，避免重复文字分属不同样式时删错字符。
        let start = self.visible(full.range().start).min(caret);
        let (range, inserted) = if let Some(end) = self.text.len().checked_sub(value.len() - caret)
            && start <= end
            && self.text.get(..start) == value.get(..start)
            && self.text.get(end..) == value.get(caret..)
            && let Some(inserted) = value.get(start..caret)
        {
            (start..end, inserted)
        } else {
            replacement(&self.text, value)
        };
        let target = if range.is_empty() {
            let pos = if range.start == self.visible(full.caret) {
                full.caret.max(self.start)
            } else {
                self.caret(range.start)
            };
            pos..pos
        } else {
            self.selected(range)
        };
        self.splice(target, inserted)
    }

    fn splice(&self, mut target: Range<usize>, inserted: &str) -> Edit {
        let mut text = String::new();
        let mut reopen = Vec::new();
        if !target.is_empty() {
            // 完整替换格式内的文字时保留格式，删除全部文字时一并移除定界符。
            // 选区跨过一侧标记时，先闭合左侧剩余文字，再为右侧剩余文字恢复开标记。
            for part in self.inline.iter().rev() {
                if target.start <= part.inner.start && target.end >= part.inner.end {
                    if inserted.is_empty() || target != part.inner {
                        target.start = target.start.min(part.outer.start);
                        target.end = target.end.max(part.outer.end);
                    }
                } else if part.inner.contains(&target.start) && target.end >= part.outer.end {
                    text.push_str(&self.source[part.inner.end..part.outer.end]);
                } else if target.start <= part.outer.start
                    && target.end > part.inner.start
                    && target.end < part.inner.end
                {
                    reopen.push(&self.source[part.outer.start..part.inner.start]);
                }
            }
        }
        text.push_str(inserted);
        let caret = target.start + text.len();
        for marker in reopen.into_iter().rev() {
            text.push_str(marker);
        }
        Edit {
            target,
            text,
            selection: caret..caret,
        }
    }

    fn fragments(&self) -> Vec<Fragment<'_>> {
        let mut from = 0;
        let mut styles = Vec::new();
        let mut fragments = Vec::new();
        for marker in &self.markers {
            if marker.shown.start > from {
                fragments.push(Fragment {
                    text: &self.text[from..marker.shown.start],
                    bold: styles.contains(&InlineStyle::Bold),
                    italic: styles.contains(&InlineStyle::Italic),
                    link: styles.contains(&InlineStyle::Link),
                    syntax: false,
                });
            }
            if !marker.shown.is_empty() {
                fragments.push(Fragment {
                    text: &self.text[marker.shown.clone()],
                    syntax: true,
                    ..Default::default()
                });
            }
            match marker.edge {
                Edge::Open => styles.push(marker.style),
                Edge::Close => {
                    styles.pop();
                }
            }
            from = marker.shown.end;
        }
        if from < self.text.len() {
            fragments.push(Fragment {
                text: &self.text[from..],
                ..Default::default()
            });
        }
        fragments
    }

    // 行内代码内部没有嵌套语法。底色由输入框绘制，始终在选区和光标下方。
    pub fn code_ranges(&self) -> impl Iterator<Item = Range<usize>> {
        self.markers
            .windows(2)
            .filter(|pair| pair[0].style == InlineStyle::Code && pair[0].edge == Edge::Open)
            .map(|pair| pair[0].shown.end..pair[1].shown.start)
    }

    pub fn show_styles(&self, ui: &mut Ui<'_>) {
        let theme = ui.theme();
        let parts = self.fragments();
        let fonts = ui.font_system();
        let face = Font::ui(theme.font_size);
        // 有些字体的粗体会变宽。此时沿用输入框的字宽，在原位重描粗体，避免光标错位。
        let overprint = parts.iter().any(|p| {
            p.bold && (fonts.measure(face, p.text) - fonts.measure(face.bold(), p.text)).abs() > 0.1
        });
        ui.rich_text::<()>(|line| {
            for part in &parts {
                let mut span = line.text(part.text);
                if part.syntax {
                    span = span.text_color(theme.muted_foreground.alpha(0.75));
                }
                if part.bold && !overprint {
                    span = span.font_bold();
                }
                if part.italic {
                    span = span.italic();
                }
                if part.link {
                    span.underline();
                }
            }
        })
        .w_fill()
        .aria_value("");
        if overprint {
            ui.rich_text::<()>(|line| {
                for part in &parts {
                    let mut span = line.text(part.text);
                    if part.italic {
                        span = span.italic();
                    }
                    if !part.bold {
                        span.text_color(theme.foreground.alpha(0.));
                    }
                }
            })
            .w_fill()
            .offset(0.8, 0.)
            .aria_value("");
        }
    }
}

// 输入法下划线和系统编辑菜单取自输入框的前景色，这两种情况下由原生控件绘制文字。
pub(super) fn native_text(ui: &mut Ui<'_>) -> bool {
    let input = ui.input();
    let open = input.secondary;
    let dismiss = input.pressed || input.keys.contains(&Key::Escape);
    let composing = !input.preedit.is_empty();
    let menu = ui.local_mut(
        "text-menu",
        || false,
        |menu| {
            if open || dismiss {
                *menu = open;
            }
            *menu
        },
    );
    composing || menu
}
