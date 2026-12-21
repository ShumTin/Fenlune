use std::mem;
use std::ops::Range;
use std::thread;

use cpui::{Font, Key, Response, Ui};
use fenlune_editor::splice;
use unicode_segmentation::GraphemeCursor;

use crate::reader::hit;
use crate::style::{Palette, metrics};

use super::{Editor, PREVIOUS_BUFFER_LIMIT, Reflow, TextUpdate, View, selection};

pub(super) const THRESHOLD: usize = 256 * 1024;

// 通常在换行处分段，屏幕上下各多留一段，让原生输入框处理跨行按键、拖选和组词。
const ROWS: usize = 128;
const BYTES: usize = 16 * 1024;

// 一行可能长达数兆。估算分界时跳过整个字素，避免切开组合字符或表情序列。
fn next_boundary(source: &str, at: usize) -> usize {
    let at = source.floor_char_boundary(at.min(source.len()));
    GraphemeCursor::new(at, source.len(), true)
        .next_boundary(source, 0)
        .ok()
        .flatten()
        .unwrap_or(source.len())
}

struct Page {
    start: usize,
    row: usize,
    measured: bool,
    soft: bool,
}

#[derive(Default)]
pub(super) struct Window {
    pages: Vec<Page>,
    layout: (u32, u32, u64),
    pub range: Range<usize>,
    pub viewport: Option<Response>,
    pub parked: bool,
    pub pending: Option<Range<usize>>,
}

impl Window {
    pub fn contains(&self, selection: &Range<usize>) -> bool {
        selection.start.min(selection.end) >= self.range.start
            && selection.start.max(selection.end) <= self.range.end
    }

    pub fn local(&self, selection: &Range<usize>) -> Range<usize> {
        let at = |byte: usize| byte.clamp(self.range.start, self.range.end) - self.range.start;
        at(selection.start)..at(selection.end)
    }

    // 只向输入框投影选区与当前片段重合的部分。未移动的一端仍指向文稿中的真实位置。
    pub fn selection(&self, ui: &Ui<'_>, input: &Response, wanted: Range<usize>) -> Range<usize> {
        let Some(cursor) = ui.text_selection(input) else {
            return wanted;
        };
        if self.parked {
            return wanted;
        }
        let mut global = self.range.start + cursor.anchor..self.range.start + cursor.caret;
        if !self.contains(&wanted) && (!ui.input().pressed || ui.input().shift) {
            let local = self.local(&wanted);
            if local == (cursor.anchor..cursor.caret) {
                return wanted;
            }
            if local.start == cursor.anchor && (cursor.anchor != cursor.caret || ui.input().shift) {
                global.start = wanted.start;
            }
        }
        global
    }

    // 替换跨窗口的选区时，片段外被选中的前后缀也属于同一次修改和撤销。
    pub fn edit_range(&self, ui: &Ui<'_>, selection: &Range<usize>) -> Range<usize> {
        // 拖放先在指针处建立全新的插入点，和拖入前的选区无关。
        if ui.dropped_text().is_some() || ui.input().pressed {
            return self.range.clone();
        }
        let start = selection.start.min(selection.end);
        let end = selection.start.max(selection.end);
        if start >= self.range.end || end <= self.range.start {
            return self.range.clone();
        }
        start.min(self.range.start)..end.max(self.range.end)
    }

    // 即时视图的跨段按键不需要排版整篇。保留选区两端的相邻行，同一段内移动不换起点。
    pub fn around(source: &str, selection: &Range<usize>) -> Range<usize> {
        let caret = selection.end.min(source.len());
        let anchor = if selection.start.abs_diff(caret) <= BYTES {
            selection.start.min(source.len())
        } else {
            caret
        };
        let left = anchor.min(caret);
        let right = anchor.max(caret);
        let from = source.floor_char_boundary((left / BYTES * BYTES).saturating_sub(BYTES));
        let to = source.ceil_char_boundary((right / BYTES * BYTES + 2 * BYTES).min(source.len()));
        let lower = source.floor_char_boundary(from.saturating_sub(BYTES));
        let upper = source.ceil_char_boundary((to + BYTES).min(source.len()));
        let start = source[lower..from].rfind('\n').map_or_else(
            || {
                GraphemeCursor::new(lower, source.len(), true)
                    .prev_boundary(source, 0)
                    .ok()
                    .flatten()
                    .unwrap_or(0)
            },
            |i| lower + i + 1,
        );
        let end = source[to..upper]
            .find('\n')
            .map_or_else(|| next_boundary(source, upper), |i| to + i);
        start..end
    }

    fn index(&mut self, source: &str, columns: f32) {
        self.pages.clear();
        let mut line = 0;
        let mut rows = 0;
        for end in source
            .match_indices('\n')
            .map(|(at, _)| at)
            .chain([source.len()])
        {
            if end - line > BYTES * 2 {
                // 先估算超长行高度，等分段进入视口再校正到实际折行处。
                let mut start = line;
                while start < end {
                    self.pages.push(Page {
                        start,
                        row: rows,
                        measured: false,
                        soft: start != line,
                    });
                    let next = if end - start > BYTES * 2 {
                        next_boundary(&source[..end], start + BYTES)
                    } else {
                        end
                    };
                    rows += ((next - start) as f32 / (columns * 2.)).ceil() as usize;
                    start = next;
                }
            } else {
                if self
                    .pages
                    .last()
                    .is_none_or(|p| p.soft || rows - p.row >= ROWS || line - p.start >= BYTES)
                {
                    self.pages.push(Page {
                        start: line,
                        row: rows,
                        measured: false,
                        soft: false,
                    });
                }
                rows += 1;
            }
            line = end + 1;
        }
        self.pages.push(Page {
            start: source.len(),
            row: rows,
            measured: true,
            soft: true,
        });
    }

    fn page_at_row(&self, row: usize) -> usize {
        (self.pages.partition_point(|p| p.row <= row) - 1).min(self.pages.len() - 2)
    }

    // 未显示的段只估算行高，重建索引后总高度可能不同。保存光标或正在阅读的段在屏幕上的位置。
    pub(super) fn anchor(&self, ui: &Ui<'_>, input: &Response, caret: usize) -> Reflow {
        let Some(view) = self
            .viewport
            .filter(|view| view.rect().h > 0. && !self.pages.is_empty())
        else {
            return Reflow::Stable;
        };
        let offset = ui.scroll_offset(&view);
        let advance = metrics(ui, Font::mono(ui.theme().font_size)).1;
        if !self.parked
            && let Some(selection) = ui.text_selection(input)
            && view.rect().intersect(selection.caret_rect).h > 0.
        {
            let row = ((selection.caret_rect.y - view.rect().y + offset) / advance).round();
            return Reflow::Anchor {
                byte: caret,
                y: row * advance - offset,
            };
        }
        let page = &self.pages[self.page_at_row((offset / advance) as usize)];
        Reflow::Anchor {
            byte: page.start,
            y: page.row as f32 * advance - offset,
        }
    }

    // 视口上下各保留一段。全选或长距离拖选时不让输入框随着选区增长。
    fn visible_pages(&self, visible: Range<usize>, selection: &Range<usize>) -> Range<usize> {
        let mut first = visible.start;
        let mut end = visible.end;
        if selection.start.abs_diff(selection.end) <= BYTES
            && visible.contains(&self.page(selection.end))
        {
            let anchor = self.page(selection.start);
            first = first.min(anchor);
            end = end.max(anchor + 1);
        }
        first.saturating_sub(1)..(end + 1).min(self.pages.len() - 1)
    }

    fn page(&self, byte: usize) -> usize {
        (self.pages.partition_point(|p| p.start <= byte) - 1).min(self.pages.len() - 2)
    }

    fn span(&self, pages: Range<usize>) -> Range<usize> {
        let end = self.pages[pages.end].start - usize::from(!self.pages[pages.end].soft);
        self.pages[pages.start].start..end
    }

    pub fn edited(&mut self, change: &TextUpdate) {
        let TextUpdate::Line {
            inserted,
            removed_bytes,
            ..
        } = change
        else {
            self.pages.clear();
            return;
        };
        if self.pages.is_empty() {
            return;
        }
        let page = self.page(inserted.start);
        if inserted.start + removed_bytes > self.pages[page + 1].start || inserted.len() > BYTES {
            self.pages.clear();
            return;
        }
        self.pages[page].measured = false;
        if inserted.len() != *removed_bytes {
            for item in &mut self.pages[page + 1..] {
                item.start = item.start - removed_bytes + inserted.len();
            }
        }
    }

    // 换行或跨段修改后索引会重建，旧的滚动高度已不能用来定位光标。
    pub fn after_input(&mut self, selection: Range<usize>) {
        if self.viewport.is_some() && self.pages.is_empty() {
            self.pending = Some(selection);
        }
    }

    // 未显示的段先按逻辑行估高。只测即将进入视口的段，并保留当前首行相对视口的位置。
    fn measure(&mut self, ui: &mut Ui<'_>, source: &str, width: f32, pages: Range<usize>) {
        if self.pages[pages.clone()].iter().all(|p| p.measured) {
            return;
        }
        let span = self.span(pages.clone());
        let font = Font::mono(ui.theme().font_size);
        let lines = hit::input_lines(ui, &source[span.clone()], font, width);
        let first = self.pages[pages.start].row;
        let old = self.pages[pages.end].row - first;
        for i in pages.clone() {
            let start = self.pages[i].start - span.start;
            let row = lines.partition_point(|&at| at < start);
            if self.pages[i].soft
                && let Some(&at) = lines.get(row)
                && span.start + at < self.pages[i + 1].start
            {
                self.pages[i].start = span.start + at;
            }
            self.pages[i].row = first + row;
            self.pages[i].measured = true;
        }
        if lines.len() != old {
            for page in &mut self.pages[pages.end..] {
                page.row = page.row - old + lines.len();
            }
        }
    }
}

impl Editor {
    // 大型预览有大量独立分配的段落和样式。并行释放它们，缩短切回源码的等待时间。
    // 只移交已脱离编辑器的数据，无需常驻线程。创建失败时闭包在当前线程释放。
    pub(super) fn release_preview(&mut self) {
        let rows = mem::take(&mut self.live_rows);
        let Some(reader) = self.reader.take() else {
            return;
        };
        if mem::size_of_val(reader.blocks.as_slice()) > PREVIOUS_BUFFER_LIMIT {
            let _ = thread::Builder::new()
                .name("fenlune-release-preview".into())
                .spawn(move || drop((reader, rows)));
        }
    }

    // 原生复制和剪切只能看到当前片段。跨片段的操作按全文坐标处理。
    pub(super) fn extended_selection(&mut self, ui: &mut Ui<'_>, source: &str, field: &Response) {
        let selected = self.selection();
        if selected.start == selected.end
            || self.window.as_ref().is_none_or(|w| w.contains(&selected))
            || !ui.input().preedit.is_empty()
        {
            return;
        }
        let range = selected.start.min(selected.end)..selected.start.max(selected.end);
        for key in [Key::Copy, Key::Cut] {
            if ui.key_pressed_on(field, key) {
                ui.take_key(key);
                ui.copy_text(&source[range.clone()]);
                if key == Key::Cut {
                    self.apply_edit(ui, splice(range, ""));
                }
                return;
            }
        }
        if !ui.input().shift && !ui.input().command {
            for (key, at) in [(Key::Left, range.start), (Key::Right, range.end)] {
                if ui.key_pressed_on(field, key) {
                    ui.take_key(key);
                    self.jump(at);
                    return;
                }
            }
        }
    }

    // 同步输入框的局部选区和文稿跳转是两件事。鼠标选字或窗口换段时保留预览滚动位置。
    pub(super) fn prepare_window(
        &mut self,
        source: &str,
        previous: View,
        change: Option<&TextUpdate>,
    ) -> Option<Range<usize>> {
        if source.len() < THRESHOLD {
            return self.window.take().map(|_| self.selection());
        }
        if self.window.is_none() || self.view != previous {
            self.input_text = None;
            if self.view == View::Source {
                self.release_preview();
            }
            self.window = Some(Window::default());
        }
        let selection = self.selection();
        let window = self.window.get_or_insert_default();
        if let Some(change) = change {
            window.edited(change);
        }
        let mut target = window.pending.take();
        if window.range.is_empty() || change.is_some() {
            target = Some(selection.clone());
        }
        if !self.view.shows_source() {
            let wanted = self
                .jump_to
                .as_ref()
                .or(target.as_ref())
                .unwrap_or(&selection);
            let range = Window::around(source, wanted);
            if range.start != window.range.start {
                target.get_or_insert(selection);
            }
            window.range = range;
        }
        target
    }

    pub(super) fn window_field(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        target: Option<&Range<usize>>,
    ) -> (Response, String) {
        let font = Font::mono(ui.theme().font_size);
        let advance = metrics(ui, font).1;
        let width = ui.available_width().max(1.);
        let layout = (
            width.to_bits(),
            font.size.to_bits(),
            ui.font_system().revision(),
        );
        let selection = target.cloned().unwrap_or_else(|| self.selection());
        let input = self.input;
        let typing = input.is_some_and(|r| r.focused()) && {
            let keys = ui.input();
            !keys.text.is_empty() || !keys.preedit.is_empty() || !keys.keys.is_empty()
        };
        let window = self.window.get_or_insert_default();
        let resized = window.layout != layout;
        if window.pages.is_empty() {
            window.index(source, (width / font.size).max(1.));
        } else if resized {
            if let Some(field) = &input
                && target.is_none()
                && matches!(self.reflow, Reflow::Stable)
            {
                self.reflow = window.anchor(ui, field, selection.end);
            }
            // 折行变化不改变原文分段。沿用未显示段的估高，进入视口再测量，避免拖动时反复扫描全文。
            for page in &mut window.pages {
                page.measured = false;
            }
        }
        window.layout = layout;
        let offset = window.viewport.map_or(0., |r| ui.scroll_offset(&r));
        let height = window.viewport.map_or(0., |r| r.rect().h);
        let total = window.pages.len() - 1;
        // 组词临时覆盖选区，输入法的插入点位于选区左端，即使光标在文末。
        let composing =
            typing && !ui.input().preedit.is_empty() && selection.start != selection.end;
        let caret = if composing {
            selection.start.min(selection.end)
        } else {
            selection.end
        };
        // 初次布局只能拿到窗口宽度，等正文栏完成排版再按锚点校正一次。
        let anchor = match self.reflow {
            Reflow::Anchor { byte, y } if !typing => Some((byte, y)),
            _ => None,
        };
        if height > 0. && !resized || typing {
            self.reflow = Reflow::Stable;
        }
        let locate = anchor.map_or(caret, |(byte, _)| byte);
        let seek = target.is_some()
            || height == 0.
            || anchor.is_some()
            || composing
            || typing && window.parked;
        let first = if seek {
            window.page(locate)
        } else {
            window.page_at_row((offset / advance) as usize)
        };
        let last = if seek {
            first
        } else {
            window.page_at_row(((offset + height) / advance) as usize)
        };
        let pages = window.visible_pages(first..last + 1, &selection);
        let old_row = window.pages[first].row;
        window.measure(ui, source, width, pages.clone());
        let before = window.pages[pages.start].row as f32 * advance;
        let body = (window.pages[pages.end].row - window.pages[pages.start].row) as f32 * advance;
        let after = (window.pages[total].row - window.pages[pages.end].row) as f32 * advance;
        let range = window.span(pages);
        let base = range.start;
        let mut text = source[range.clone()].to_owned();
        let reposition = target.is_some()
            || window.range.start != base
            || window.range.end != range.end && !window.contains(&selection);
        window.parked = selection.end < base || selection.end > range.end;
        window.range = range.clone();
        if reposition && let Some(field) = input {
            ui.select_text(&field, window.local(&selection));
        }

        let (field, scroll) = ui.scroll().fill().gap(0).children_with_response(|ui| {
            ui.column().w_fill().h(before);
            let field = ui.stack().w_fill().children(|ui| {
                if let Some(input) = input {
                    self.search
                        .source_background(ui, source, range.clone(), &input);
                }
                let colors = Palette::get(ui);
                // 输入框需要容纳最后一行的行距，否则原生滚轮会停在内层的几像素溢出上。
                let mut field = ui.textarea(&mut text).mono().unframed().h(body);
                for hit in self.search.highlights(range.clone(), colors) {
                    field =
                        field.highlight(hit.range.start - base..hit.range.end - base, hit.color);
                }
                let field = field.aria_label("Markdown 源码").autofocus().response();
                selection::input(ui, &field, &text, font);
                field
            });
            ui.column().w_fill().h(after);
            field
        });
        window.viewport = Some(scroll);
        if field.clicked()
            || field.secondary_clicked()
            || field.hovered() && ui.input().pressed
            || field.changed()
        {
            window.parked = false;
        }
        if seek {
            let at = locate.clamp(base, range.end);
            let row = hit::source_rows(ui, &source[base..at], width) - 1;
            let top = before + row as f32 * advance;
            let y = if let Some((_, y)) = anchor {
                top - y.min((height - advance).max(0.))
            } else if top < offset || height == 0. {
                top
            } else {
                offset.max(top + advance - height)
            };
            ui.set_scroll_offset(&scroll, y.max(0.));
        } else if old_row != window.pages[first].row {
            let delta = window.pages[first].row as f32 - old_row as f32;
            ui.set_scroll_offset(&scroll, (offset + delta * advance).max(0.));
        } else if field.pressed()
            && ui.input().down
            && let Some((_, y)) = ui.pointer()
        {
            let area = scroll.rect();
            let beyond = (y - area.y).min(0.) + (y - area.bottom()).max(0.);
            selection::scroll_drag(ui, &scroll, beyond);
        } else if (typing || resized || field.changed()) && !window.parked {
            Self::follow_caret(ui, &field, &scroll);
        }
        (field, text)
    }
}
