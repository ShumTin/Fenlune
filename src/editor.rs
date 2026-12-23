use std::ops::Range;

use cpui::accesskit::Role;
use cpui::{
    Color, CursorIcon, Element, Font, FontKind, Key, Rect, Response, Shortcut, TextInput, Theme, Ui,
};
pub(crate) use fenlune_editor::TextUpdate;
use fenlune_editor::{Edit, EditorCore};
use serde::{Deserialize, Serialize};

use crate::app::shortcuts::Binding;
use crate::file::Text;
use crate::reader::{Reader, hit};
use crate::style::{PageLayout, Palette};

pub(crate) use self::link::image_reference;
pub(crate) use self::link::{Decision as LinkDecision, Link};
use self::live::Paragraph;
pub(crate) use self::menu::EditCommand;
pub(crate) use self::pictures::{Gallery, ImageAction, ImageCache, ImagePreview};

mod commands;
mod format;
mod history;
mod inline;
mod insert;
mod link;
mod live;
mod menu;
mod pairs;
mod paste;
mod pictures;
mod search;
mod selection;
mod table;
pub(crate) mod title;
mod toolbar;
mod window;

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod pair_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod shortcut_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod update_tests;

const BLOCK_PADDING: f32 = 8.;
const PAGE_PADDING_X: f32 = 24.;
const PREVIOUS_BUFFER_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum View {
    Source,
    #[default]
    Live,
    Read,
    Split,
}

pub(crate) struct PageMetrics {
    pub body_font: FontKind,
    pub slide_width: Option<f32>,
}

impl View {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Live | Self::Source => Self::Read,
            Self::Read => Self::Split,
            Self::Split => Self::Live,
        }
    }

    fn shows_source(self) -> bool {
        matches!(self, Self::Source | Self::Split)
    }

    // 不同视图和后台页的标题结构不同，全文输入框须保留同一份选区、滚动位置和折行结果。
    fn source_stack(
        self,
        ui: &mut Ui<'_>,
        build: impl FnOnce(&mut Ui<'_>) -> Response,
    ) -> Response {
        ui.key("source-text", |ui| {
            ui.stack()
                .fill()
                .when(self.shows_source(), |stack| stack.overflow_hidden())
                .children(build)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EditorSettings {
    pub default_view: View,
    pub show_file_title: bool,
    pub auto_pair: bool,
    pub continue_lists: bool,
    pub layout: PageLayout,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            default_view: View::default(),
            show_file_title: true,
            auto_pair: true,
            continue_lists: true,
            layout: PageLayout::default(),
        }
    }
}

enum PendingEdit {
    Replace(Edit),
    Undo,
    Redo,
}

#[derive(Default)]
enum Reflow {
    #[default]
    Stable,
    KeepScroll,
    CheckCaret,
    Anchor {
        byte: usize,
        y: f32,
    },
}

#[derive(Default)]
pub(crate) struct Editor {
    pub view: View,
    pub settings: EditorSettings,
    pub link: Option<Link>,
    pub(crate) open_link: Option<String>,
    pub(crate) image_action: Option<ImageAction>,
    reading_picture: Range<usize>,
    search: search::Search,
    input: Option<Response>,
    reader: Option<Reader>,
    live_rows: Vec<live::Row>,
    scroll: Option<f32>,
    page_scroll: Option<(usize, f32)>,
    page_font_size: f32,
    page_font_revision: u64,
    page_layout: PageLayout,
    active: Option<live::ActiveParagraph>,
    drag: Option<live::Drag>,
    focus_pending: bool,
    pub(crate) pending_input: bool,
    jump_to: Option<Range<usize>>,
    core: EditorCore,
    pending_edit: Option<PendingEdit>,
    // 仅当前页和最近离开的一页可保留工作副本，文稿正文只由内核提交。
    input_text: Option<String>,
    window: Option<window::Window>,
    inactive_width: f32,
    reflow: Reflow,
}

impl Editor {
    pub(crate) fn relinked(&mut self, old: String, new: &str) {
        self.core.relink(old, new);
        self.rebuild_after_replace();
    }

    pub(crate) fn restore_version(&mut self, source: &mut String, restored: &str) {
        self.core.select(source, self.location());
        self.core.split();
        self.core.reconcile(source, restored, 0..0);
        if self.view == View::Read {
            self.view = View::Live;
        }
        self.rebuild_after_replace();
        self.jump(0);
    }

    fn rebuild_after_replace(&mut self) {
        self.input_text = None;
        self.window = None;
        self.reader = None;
        self.live_rows.clear();
        self.search.invalidate();
        self.activate();
    }

    pub fn saved(&mut self) {
        self.core.split();
    }

    pub fn activate(&mut self) {
        self.focus_pending = true;
        self.active = None;
        self.drag = None;
        self.core.split();
    }

    pub fn jump(&mut self, offset: usize) {
        self.reveal(offset..offset);
    }

    pub(crate) fn reveal(&mut self, selection: Range<usize>) {
        self.activate();
        self.jump_to = Some(selection);
        self.scroll = None;
        self.reflow = Reflow::Stable;
        self.page_scroll = None;
    }

    pub(crate) fn location(&self) -> Range<usize> {
        if self.view == View::Read
            && let Some((row, _)) = self.page_scroll
            && let Some(block) = self.reader.as_ref().and_then(|r| r.blocks.get(row))
        {
            let at = block.range.start;
            return at..at;
        }
        self.selection()
    }

    pub fn caret(&self) -> usize {
        self.selection().end
    }

    pub fn outline(&self, source: &str) -> Vec<crate::reader::Heading> {
        self.reader
            .as_ref()
            .and_then(Reader::headings)
            .unwrap_or_else(|| crate::reader::outline(source))
    }

    pub(crate) fn selection(&self) -> Range<usize> {
        self.core.selection()
    }

    fn select_document(&mut self, ui: &mut Ui<'_>, input: &Response, range: Range<usize>) {
        if let Some(window) = &mut self.window {
            ui.select_text(input, window.local(&range));
            if !window.contains(&range) {
                window.pending = Some(range);
            }
        } else {
            ui.select_text(input, range);
        }
    }

    fn editing_field(&self) -> Option<Response> {
        match self.view {
            View::Source | View::Split => self.input,
            View::Live => self
                .active
                .map(|paragraph| paragraph.input)
                .or(self.input.filter(Response::focused)),
            View::Read => None,
        }
    }

    fn apply_edit(&mut self, ui: &mut Ui<'_>, edit: Edit) {
        // 工具栏和快捷键交给内核提交，原生控件只同步提交后的选区。
        if let Some(input) = self.input {
            ui.select_text(&input, self.input_selection(&edit.selection));
        }
        self.pending_edit = Some(PendingEdit::Replace(edit));
    }

    fn document_boundary(&mut self, ui: &mut Ui<'_>, source: &str) {
        let Some(field) = self.editing_field() else {
            return;
        };
        let len = source.len();
        self.extended_selection(ui, source, &field);
        if self.window.is_some() && ui.key_pressed_on(&field, Key::SelectAll) {
            ui.take_key(Key::SelectAll);
            self.reveal(0..len);
        }
        for (key, end) in [(Key::Home, 0), (Key::End, len)] {
            // 原生输入框只处理行首和行尾，从原始组合键区分整篇跳转。
            let shortcut = Shortcut::command(key);
            let extend = ui.input().shortcuts.contains(&shortcut.shift());
            if !ui.key_pressed_on(&field, key)
                || !extend && !ui.input().shortcuts.contains(&shortcut)
            {
                continue;
            }
            ui.take_key(key);
            if !ui.input().preedit.is_empty() || !ui.input().text.is_empty() {
                return;
            }
            let anchor = if extend { self.selection().start } else { end };
            self.reveal(anchor..end);
        }
    }

    fn edit_key(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let Some(field) = self.editing_field() else {
            return;
        };
        if self.search.focused || !field.focused() {
            return;
        }
        let typing =
            !input.preedit.is_empty() || !input.text.is_empty() && !paste::displaced_text(ui);
        if typing
            && input.keys.contains(&Key::Enter)
            && self.view == View::Live
            && self
                .active
                .is_some_and(|paragraph| paragraph.cell.is_some())
        {
            // 选词时的回车只确认输入，不能让单元格输入框再插入换行。
            ui.take_key(Key::Enter);
            return;
        }
        if let &[chord] = input.shortcuts.as_slice() {
            if Some(chord) == Binding::InsertRow.key(ui) {
                if typing {
                    // 组词或上屏时不让底层输入框把组合键当作换行。
                    ui.take_key(Key::Enter);
                } else {
                    self.insert_row_below(ui, source);
                }
                return;
            }
            if Some(chord) == Binding::InsertRow.default_key() {
                // 改键后不让输入框把旧的 Ctrl+Enter 写成换行。
                ui.take_key(Key::Enter);
                return;
            }
            if !typing {
                if self.view == View::Live && self.table_shortcut(ui, source, chord) {
                    return;
                }
                if let Some(action) = [Binding::Indent, Binding::Outdent]
                    .into_iter()
                    .find(|binding| binding.key(ui) == Some(chord))
                {
                    self.indent_key(ui, source, action);
                    return;
                }
                if Some(chord) == Binding::Indent.default_key()
                    || Some(chord) == Binding::Outdent.default_key()
                {
                    // 取消或改绑缩进后，旧按键不能把焦点移出正文。
                    ui.take_key(Key::Tab);
                    return;
                }
            }
        }
        let input = ui.input();
        let &[key] = input.keys.as_slice() else {
            return;
        };
        if !ui.key_pressed_on(&field, key) {
            return;
        }
        if input.command || typing {
            return;
        }
        if self.view == View::Live && self.table_key(ui, source, key) {
            return;
        }
        match key {
            Key::Escape if matches!(self.view, View::Live | View::Split) => {
                self.leave_picture(ui);
            }
            Key::PageUp | Key::PageDown => self.page_key(ui, source, key),
            Key::Enter if matches!(self.view, View::Live | View::Split) => {
                self.enter_key(ui, source);
            }
            Key::Left | Key::Right
                if self.view == View::Live && self.step_over_picture(ui, key) => {}
            Key::Left | Key::Right | Key::Delete | Key::Backspace if self.view == View::Live => {
                self.bullet_key(ui, key)
            }
            _ => {}
        }
    }

    fn page_key(&mut self, ui: &mut Ui<'_>, source: &str, key: Key) {
        let Some(input) = self.input else { return };
        let selection = self.selection();
        let viewport = self.viewport(input);
        let height = live::line_metrics(ui).1;
        let rows = (viewport.rect().h / height).floor().max(1.) as isize;
        let delta = if key == Key::PageDown { rows } else { -rows };
        let area = match &self.window {
            Some(window) if !(window.range.start..=window.range.end).contains(&selection.end) => {
                window::Window::around(source, &selection)
            }
            _ => self.input_range(source),
        };
        let end = area.start
            + hit::move_lines(
                ui,
                &source[area.clone()],
                selection.end - area.start,
                input.rect().w,
                delta,
            );
        let start = if ui.input().shift {
            selection.start
        } else {
            end
        };
        ui.take_key(key);
        self.reveal(start..end);
    }

    fn viewport(&self, input: Response) -> Response {
        self.window
            .as_ref()
            .and_then(|w| w.viewport)
            .unwrap_or(input)
    }

    fn input_range(&self, source: &str) -> Range<usize> {
        self.window
            .as_ref()
            .map_or(0..source.len(), |w| w.range.clone())
    }

    fn input_selection(&self, selection: &Range<usize>) -> Range<usize> {
        self.window
            .as_ref()
            .map_or_else(|| selection.clone(), |w| w.local(selection))
    }

    fn leave(&mut self, ui: &Ui<'_>) {
        let Some(input) = self.input.take() else {
            return;
        };
        self.inactive_width = input.rect().w;
        self.reflow = Reflow::Stable;
        if let Some(window) = &self.window {
            self.reflow = window.anchor(ui, &input, self.caret());
            self.scroll = None;
        } else if self.view.shows_source() {
            self.scroll = Some(ui.scroll_offset(&input));
            // 用户主动滚离光标时，切回来仍停在阅读的位置。
            if let Some(selection) = ui.text_selection(&input)
                && input.rect().intersect(selection.caret_rect).h <= 0.
            {
                self.reflow = Reflow::KeepScroll;
            }
        }
        self.active = None;
        self.window = None;
        self.drag = None;
        self.core.end_composition();
    }

    pub fn inactive(&mut self, ui: &Ui<'_>) {
        self.leave(ui);
        self.input_text = None;
    }

    // CPUI 在帧末释放未声明的输入框折行结果。只给上一页保留同宽的只读控件，
    // 不绘制预览或接收按键。按正文长度限额，避免输入一次导致容量翻倍就丢弃折行结果。
    pub fn keep_layout(&mut self, ui: &mut Ui<'_>) {
        self.leave(ui);
        let Some(mut buffer) = self
            .input_text
            .take()
            .filter(|s| s.len() <= PREVIOUS_BUFFER_LIMIT)
        else {
            return;
        };
        if buffer.capacity() > PREVIOUS_BUFFER_LIMIT {
            buffer.shrink_to_fit();
        }
        // 沿用离开时的实际栏宽，拖动窗口和开关侧栏时不重排后台正文。
        let width = self.inactive_width + 2. * PAGE_PADDING_X;
        let input = ui
            .row()
            .absolute()
            .w(width)
            .h_fill()
            .offset(-width, 0)
            .overflow_hidden()
            .disabled(true)
            .children(|ui| {
                ui.column().fill().children(|ui| {
                    source_area(ui, self.inactive_width, None, |ui| {
                        self.view.source_stack(ui, |ui| {
                            hidden_input(
                                ui.textarea(&mut buffer)
                                    .mono()
                                    .unframed()
                                    .h_fill()
                                    .read_only(),
                            )
                        })
                    })
                })
            });
        if !input.changed() {
            self.input_text = Some(buffer);
        }
    }

    fn commit_pending(&mut self, ui: &mut Ui<'_>, source: &mut Text) -> Option<TextUpdate> {
        let input = self.input?;
        let field = self.editing_field();
        for (key, command) in [
            (Key::Undo, PendingEdit::Undo),
            (Key::Redo, PendingEdit::Redo),
        ] {
            if field.is_some_and(|r| ui.key_pressed_on(&r, key)) {
                self.pending_edit = Some(command);
            }
            ui.take_key(key);
        }
        let command = self.pending_edit.take()?;
        let change = match command {
            PendingEdit::Replace(edit) => self.core.apply(source, edit),
            _ if self.view == View::Read || !ui.input().preedit.is_empty() => None,
            PendingEdit::Undo => self.core.undo(source),
            PendingEdit::Redo => self.core.redo(source),
        }?;
        ui.select_text(&input, self.input_selection(&self.core.selection()));
        // 只把本次差量同步给输入控件，大文稿不需要重新复制。
        if let Some(buffer) = &mut self.input_text {
            change.sync_text(buffer, source);
        }
        self.activate();
        Some(change)
    }

    fn update_reader(&mut self, source: &str, change: &TextUpdate) {
        if let TextUpdate::Line {
            inserted,
            removed_bytes,
            ..
        } = change
            && let Some(reader) = self.reader.as_mut()
            && reader.try_edit(source, inserted.clone(), *removed_bytes)
        {
            live::shift_rows(&mut self.live_rows, inserted, *removed_bytes);
            return;
        }
        self.reader = None;
        self.live_rows.clear();
    }

    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        source: &mut Text,
        previous: View,
        metrics: PageMetrics,
        title: &mut title::FileTitle,
        gallery: &mut Gallery<'_>,
    ) -> Option<TextUpdate> {
        self.pending_input = false;
        let naming = title.state == title::TitleState::Blur;
        // 点击导航控件可能早于本帧文字写回，保留组词或刚上屏时的输入目标。
        if !naming
            && !self.search.focused
            && let Some(input) = self.editing_field()
            && input.focused()
            && (!ui.input().preedit.is_empty() || !ui.input().text.is_empty())
        {
            let submitted = !ui.input().text.is_empty();
            ui.focus(&input);
            self.pending_input = submitted && ui.input().text.is_empty();
        }
        if previous != self.view {
            self.reading_picture = 0..0;
            self.activate();
        }
        if !naming && !self.search.focused {
            let ignore_paste = paste::displaced_text(ui)
                && self.editing_field().is_some_and(|field| field.focused());
            self.text_shortcuts(ui, source);
            self.paste_shortcut(ui, source);
            self.pair_input(ui, source);
            self.edit_key(ui, source);
            if ignore_paste {
                ui.clear_focus();
                self.activate();
            }
        }
        self.document_boundary(ui, source);
        let committed = if naming {
            None
        } else {
            self.commit_pending(ui, source)
        };
        let sync = self.prepare_window(source, previous, committed.as_ref());
        let jump = self.jump_to.take();
        let target = jump.as_ref().or(sync.as_ref());
        if let (Some(selection), Some(input)) = (target, self.input)
            && (self.window.is_none() || !self.view.shows_source())
        {
            ui.select_text(&input, self.input_selection(selection));
            // 光标已在端点但视口滚离时，重复跳转也要显示该端点。
            if selection.end == 0 {
                ui.set_scroll_offset(&input, 0);
            } else if selection.end == source.len() {
                ui.scroll_to_end(&input);
            }
        }
        let focus = std::mem::take(&mut self.focus_pending) && !self.search.focused;
        if focus && !self.view.shows_source() {
            ui.clear_focus();
        }
        let forward =
            self.view == View::Live && self.active.is_some_and(|p| p.uses_document_keys(ui));
        if forward && let Some(input) = self.input {
            ui.focus(&input);
            self.pending_input = true;
            self.active = None;
        }
        let caret = self.caret();
        // 分栏时源码与阅读列表平分空间，其他视图仍复用相同的全文输入框。
        ui.row().fill().overflow_hidden().children(|ui| {
            let mut theme = ui.theme();
            if self.view.shows_source() && self.search.current().is_some() {
                theme.selection = selection_tint(theme);
            }
            let (input, input_text) = ui.with_theme(theme, |ui| {
                self.source_field(ui, source, title, metrics.slide_width, target)
            });
            history::observe(&mut self.core, ui, &input);
            let opening = self.input.is_none_or(|old| old.id() != input.id()) && !source.is_empty();
            let wanted = target.cloned().unwrap_or_else(|| self.selection());
            if opening {
                ui.select_text(&input, self.input_selection(&wanted));
                // 首帧只创建控件，选区在下一轮布局生效。保留恢复稿或链接指定的全文位置。
                if self.window.is_some() && wanted != self.selection() {
                    self.jump_to = Some(wanted.clone());
                }
            }
            if self.window.is_none()
                && self.view.shows_source()
                && (input.focused() || self.search.focused && self.search.current().is_some())
            {
                self.follow_reflow(ui, &input);
            }
            self.input = Some(input);
            if focus && self.view == View::Live {
                ui.focus(&input);
            }
            let change = if input.changed() {
                let range = self
                    .window
                    .as_ref()
                    .map_or(0..source.len(), |w| w.edit_range(ui, &wanted));
                let selection = ui
                    .text_selection(&input)
                    .map_or(wanted, |s| range.start + s.anchor..range.start + s.caret);
                let base = range.start;
                let edit = self
                    .core
                    .reconcile_range(source, range, &input_text, selection);
                if let Some(window) = &mut self.window
                    && let Some(change) = &edit
                {
                    window.edited(change);
                    window.range = base..base + input_text.len();
                    window.after_input(self.core.selection());
                }
                // 同一帧既执行命令又输入，后一处偏移针对的是中间版本。
                match (committed, edit) {
                    (Some(_), Some(_)) => Some(TextUpdate::Rebuild),
                    (first, second) => first.or(second),
                }
            } else {
                if !opening {
                    let selection = if let Some(window) = &self.window {
                        window.selection(ui, &input, wanted)
                    } else {
                        ui.text_selection(&input)
                            .map_or(wanted, |s| s.anchor..s.caret)
                    };
                    self.core.select(source, selection);
                }
                committed
            };
            if self.window.is_none() {
                self.input_text = Some(input_text);
            }
            let changed = change.is_some();
            let rows_before = self.live_rows.len();
            if let Some(edit) = &change {
                self.update_reader(source, edit);
                self.search.invalidate();
            }
            if self.view.shows_source() {
                if input.hovered() && !ui.dropped_files().is_empty() {
                    self.image_action = pictures::dropped(ui, self.caret());
                }
                self.source_link(ui, source, &input);
                self.source_menu(ui, source, &input);
                if focus {
                    ui.focus(&input);
                    if let Some(scroll) = self.scroll.take() {
                        ui.set_scroll_offset(&self.viewport(input), scroll);
                    }
                }
                if self.view == View::Source {
                    return change;
                }
                let line = ui.theme().border;
                ui.column().w(1).h_fill().bg(line);
            } else if previous != self.view {
                self.scroll = (previous.shows_source() && self.view == View::Read)
                    .then(|| ui.scroll_offset(&input));
            }
            // CPUI 0.4 在控件声明后才转交焦点和暂存的按键。先让全文接收跨段操作，避免局部输入框抢回焦点。
            if opening && self.view == View::Live || forward && !input.focused() {
                return change;
            }
            let positioning = self.active.is_some_and(|p| p.positioning);
            let Some((list, index)) =
                self.preview(ui, source, &input, metrics.body_font, title, gallery)
            else {
                return change;
            };
            let moved = (self.view == View::Split || input.focused() || self.search.focused)
                && caret != self.caret();
            let font_size = ui.theme().font_size;
            let resized = self.page_font_size != font_size
                || self.page_layout != self.settings.layout
                || self.page_font_revision != ui.font_system().revision();
            self.page_font_revision = ui.font_system().revision();
            self.page_layout = self.settings.layout;
            self.page_font_size = font_size;
            if jump.as_ref().is_some_and(|range| range.end == source.len()) {
                ui.scroll_to_end(&list);
            } else if previous != self.view || jump.is_some() {
                ui.set_top_row(&list, index, 0);
            } else if changed
                && !focus
                && self.view == View::Live
                && self.active.is_some()
                && rows_before > 0
                && self.live_rows.len() != rows_before
            {
                // 段落拆合时，列表暂按单行估算新段的高度，先保留本轮布局前的滚动距离。
                ui.set_scroll_offset(&list, ui.scroll_offset(&list));
            } else if let Some(p) = self.active
                && (positioning || p.input.focused() && !ui.input().preedit.is_empty())
                && self.drag.is_none()
            {
                // 选区和折行高度在下一轮布局生效。只滚动到光标，避免长段落回到段首。
                p.reveal_caret(ui, &list, index);
            } else if (forward || changed || moved) && self.drag.is_none() {
                if self
                    .active
                    .is_none_or(|p| p.input.rect().h <= list.rect().h)
                {
                    ui.scroll_to_row(&list, index);
                }
            } else if (focus || resized)
                && let Some((row, offset)) = self.page_scroll
            {
                // 文字缩放会重置列表的估算行高，恢复原来的首行及行内偏移。
                ui.set_top_row(&list, row, offset);
            }
            self.page_scroll = Some(ui.top_row(&list));
            change
        })
    }

    fn follow_reflow(&mut self, ui: &mut Ui<'_>, input: &Response) {
        let Some(previous) = self.input else { return };
        let area = input.rect();
        let old = previous.rect();
        let pending = std::mem::take(&mut self.reflow);
        if matches!(pending, Reflow::KeepScroll) {
            return;
        }
        if area.w != old.w || area.h != old.h {
            // 恢复滚动偏移和按新栏宽折行可能晚于首次布局，再核对一次最终光标。
            self.reflow = Reflow::CheckCaret;
        } else if !matches!(pending, Reflow::CheckCaret) {
            return;
        }
        Self::follow_caret(ui, input, input);
    }

    // 原生输入框和分段输入框共用相同的可见区域判断。
    fn follow_caret(ui: &mut Ui<'_>, input: &Response, viewport: &Response) {
        if let Some(selection) = ui.text_selection(input) {
            let area = viewport.rect();
            let caret = selection.caret_rect;
            let delta = (caret.y - area.y).min(0.) + (caret.bottom() - area.bottom()).max(0.);
            if delta != 0. {
                ui.set_scroll_offset(viewport, ui.scroll_offset(viewport) + delta);
            }
        }
    }

    fn preview(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        input: &Response,
        body_font: FontKind,
        title: &mut title::FileTitle,
        gallery: &mut Gallery<'_>,
    ) -> Option<(Response, usize)> {
        let mut selection = ui.text_selection(input)?;
        let position = self.selection();
        selection.anchor = position.start;
        selection.caret = position.end;
        gallery.selection = if self.view == View::Read {
            self.reading_picture.clone()
        } else {
            selection.range()
        };
        // 用同栏正文输入框的实际宽度限幅，避免上一帧大图反过来撑大预览区。
        let limit = self.settings.layout.width.limit(ui);
        gallery.viewport = input.rect().w.clamp(1., limit);
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        if matches!(self.view, View::Read | View::Split) {
            let index = reader.block_at(selection.caret);
            let list = page(ui, reader, limit, |ui, row| {
                if row == 0 && self.view == View::Read && self.settings.show_file_title {
                    title.show(ui, limit);
                }
                let link =
                    reader.blocks[row].show(ui, self.settings.layout.spacing, |ui, pictures| {
                        gallery.show(ui, pictures);
                    });
                if let Some(address) = link {
                    self.open_link = Some(address);
                }
            });
            // 阅读时只记录图片边框，不移动源码光标。
            match gallery.request.take() {
                Some(menu::Request::Select(range)) if self.view == View::Read => {
                    self.reading_picture = range;
                    ui.request_repaint();
                }
                Some(request) => self.perform(ui, source, request),
                None if self.view == View::Read
                    && !self.reading_picture.is_empty()
                    && (ui.key_pressed(Key::Escape) || ui.input().pressed && !gallery.captured) =>
                {
                    self.reading_picture = 0..0;
                    ui.request_repaint();
                }
                None => {}
            }
            return Some((list, index));
        }
        let paragraph = Paragraph::from_selection(
            source,
            reader,
            &mut self.live_rows,
            selection,
            &self.search,
            self.settings,
            body_font,
        )?;
        let index = paragraph.index;
        let result = paragraph.show(ui, input, self.active, &mut self.drag, title, gallery);
        if let Some(active) = result.active {
            history::observe(&mut self.core, ui, &active.input);
        }
        match result.write_back {
            Some(live::WriteBack::Select(range)) => self.select_document(ui, input, range),
            Some(live::WriteBack::Replace(edit)) => {
                let range = self.input_range(source);
                let base = range.start;
                if edit.target.start < base
                    || edit.target.end > range.end
                    || edit.selection.start.min(edit.selection.end) < base
                {
                    self.apply_edit(ui, edit);
                } else {
                    ui.replace_text(
                        input,
                        edit.target.start - base..edit.target.end - base,
                        &edit.text,
                    );
                    ui.select_text(
                        input,
                        edit.selection.start - base..edit.selection.end - base,
                    );
                }
            }
            None => {}
        }
        if result.link_hovered {
            ui.set_cursor(CursorIcon::Pointer);
        } else if result.list.hovered() && !gallery.captured {
            ui.set_cursor(CursorIcon::Text);
        }
        if let Some(request) = result.request {
            self.perform(ui, source, request);
        } else if let Some(range) = result.selection {
            self.select_document(ui, input, range);
            ui.focus(input);
            self.active = None;
        } else {
            // 跨段选择与滚出可见区域的段落由全文输入框处理，保留用户选择的视图。
            if result.active.is_none() && self.active.is_some_and(|p| p.input.focused()) {
                ui.focus(input);
            }
            self.active = result.active;
        }
        Some((result.list, index))
    }

    fn source_field(
        &mut self,
        ui: &mut Ui<'_>,
        text: &str,
        title: &mut title::FileTitle,
        slide_width: Option<f32>,
        target: Option<&Range<usize>>,
    ) -> (Response, String) {
        // 初次打开和工作副本已释放的标签都没有可复用的折行。先测栏宽，
        // 由同帧的选区恢复触发第二次布局，避免先按无限宽排整篇正文。
        let measure = self.input.is_none() && self.window.is_none() && !text.is_empty();
        let windowed = self.view.shows_source() && self.window.is_some();
        let mut source = if windowed {
            String::new()
        } else if let Some(window) = &self.window {
            text[window.range.clone()].to_owned()
        } else {
            self.input_text.take().unwrap_or_else(|| text.to_owned())
        };
        let width = ui.window_size().0;
        let limit = self.settings.layout.width.limit(ui);
        // 滑动期间沿用侧栏展开时的栏宽，避免全文输入框随动画逐帧折行。
        let pane_width = slide_width.map(|w| match self.view {
            View::Split => (w - 1.) / 2.,
            _ => w,
        });
        let pane = ui.column().fill();
        let pane = if self.view.shows_source() {
            pane
        } else {
            pane.absolute().inset(0).offset(-width, 0)
        };
        let (input, area) = pane.children_with_response(|ui| {
            source_area(ui, limit, pane_width, |ui| {
                if self.view.shows_source() && self.settings.show_file_title {
                    title.show(ui, limit);
                }
                self.view.source_stack(ui, |ui| {
                    if windowed {
                        let (input, value) = self.window_field(ui, text, target);
                        source = value;
                        return input;
                    }
                    if self.view.shows_source()
                        && let Some(input) = self.input
                    {
                        self.search
                            .source_background(ui, &source, 0..source.len(), &input);
                    }
                    let len = source.len();
                    let colors = Palette::get(ui);
                    let mut empty = String::new();
                    let field = if measure {
                        ui.textarea(&mut empty).read_only()
                    } else {
                        ui.textarea(&mut source)
                    };
                    let mut field = field.mono().unframed().h_fill();
                    match self.view {
                        View::Source | View::Split => {
                            for hit in self.search.highlights(0..len, colors) {
                                field = field.highlight(hit.range, hit.color);
                            }
                            let input = field.aria_label("Markdown 源码").autofocus().response();
                            let font = Font::mono(ui.theme().font_size);
                            selection::input(ui, &input, &source, font);
                            input
                        }
                        View::Read => hidden_input(field.read_only()),
                        View::Live => hidden_input(field),
                    }
                })
            })
        });
        if self.view.shows_source() && area.hovered() {
            ui.set_cursor(CursorIcon::Text);
        }
        if self.view.shows_source()
            && area.clicked()
            && ui.input().preedit.is_empty()
            && let Some((_, y)) = ui.pointer()
        {
            let rect = self.viewport(input).rect();
            let offset = if y < rect.y {
                0
            } else if y >= rect.bottom() {
                text.len()
            } else {
                let base = self.window.as_ref().map_or(0, |w| w.range.start);
                ui.text_selection(&input)
                    .map_or(self.caret(), |s| base + s.caret)
            };
            // 按下和松开可能在同一帧，等全文选区生效时再聚焦。
            self.focus_pending = true;
            let anchor = if ui.input().shift {
                self.selection().start
            } else {
                offset
            };
            self.select_document(ui, &input, anchor..offset);
        }
        (input, source)
    }
}

// 在纸面上保持原来的选区灰度，叠在有底色的文字上时保留原来的色相。
fn selection_tint(theme: Theme) -> Color {
    theme
        .foreground
        .alpha(if theme.is_dark() { 0.19 } else { 0.15 })
}

// 屏外输入框只保存原文和选区。CPUI 不会将没有名称和值的标签加入读屏树。
fn hidden_input(field: Element<'_, '_, TextInput<'_>>) -> Response {
    field
        .tab_stop(false)
        .aria_role(Role::Label)
        .aria_value("")
        .response()
}

fn source_bounds(ui: &Ui<'_>, input: &Response) -> Rect {
    let mut bounds = input.rect();
    let scroll = ui.scroll_offset(input);
    bounds.y -= scroll;
    bounds.h += scroll;
    bounds
}

fn source_area<T>(
    ui: &mut Ui<'_>,
    limit: f32,
    pane_width: Option<f32>,
    build: impl FnOnce(&mut Ui<'_>) -> T,
) -> T {
    let max = limit + 2. * PAGE_PADDING_X;
    let page = ui.column().fill();
    let page = if let Some(w) = pane_width.filter(|w| *w < max) {
        page.self_start().max_w(w)
    } else {
        page.self_center().max_w(max)
    };
    page.px(PAGE_PADDING_X).pt(28).pb(18).children(build)
}

fn page(
    ui: &mut Ui<'_>,
    reader: &Reader,
    limit: f32,
    mut show: impl FnMut(&mut Ui<'_>, usize),
) -> Response {
    // 连续列表项共用正文行距，原文的空行仍保留段间距。
    let padding_after = |row: usize| match reader.blocks.get(row..row + 2) {
        Some([a, b]) if b.follows_list_item(a) || b.table_row().is_some_and(|r| r.index > 0) => 0.,
        _ => BLOCK_PADDING,
    };
    let mut tables = table::Viewports::default();
    let list = ui
        .list(reader.blocks.len())
        .estimated_row_height(52)
        .h_fill()
        .show(|ui, row| {
            ui.column()
                .w_fill()
                .items_center()
                .px(PAGE_PADDING_X)
                .pt(if row == 0 {
                    28.
                } else {
                    padding_after(row - 1)
                })
                .pb(padding_after(row))
                .children(|ui| {
                    ui.column().w_fill().max_w(limit).children(|ui| {
                        if let Some(grid) = reader.blocks[row].table_row() {
                            tables.show(ui, row, grid, None, |ui| show(ui, row));
                        } else {
                            show(ui, row);
                        }
                    });
                });
        });
    tables.align(ui);
    list
}
