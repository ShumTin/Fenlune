use std::ops::Range;

use cpui::accesskit::Role;
use cpui::{CursorIcon, Element, Key, Rect, Response, Shortcut, TextInput, Ui};
use serde::{Deserialize, Serialize};

use crate::app::shortcuts::Binding;
use crate::reader::{Reader, hit};
use crate::style::{PageLayout, Palette};

use self::format::Edit;
use self::history::History;
pub(crate) use self::history::TextUpdate;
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
mod table;
pub(crate) mod title;
mod toolbar;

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

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum View {
    Source,
    #[default]
    Live,
    Read,
    Split,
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
}

pub(crate) const DEFAULT_INDENT: u8 = 2;
pub(crate) const TAB_COLUMNS: std::ops::RangeInclusive<u8> = 1..=8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EditorSettings {
    pub default_view: View,
    pub auto_pair: bool,
    pub continue_lists: bool,
    pub indent: u8,
    pub use_tabs: bool,
    pub layout: PageLayout,
}

impl Default for EditorSettings {
    fn default() -> Self {
        Self {
            default_view: View::default(),
            auto_pair: true,
            continue_lists: true,
            indent: DEFAULT_INDENT,
            use_tabs: false,
            layout: PageLayout::default(),
        }
    }
}

enum HistoryAction {
    Undo,
    Redo,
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
    jump_to: Option<Range<usize>>,
    history: History,
    history_action: Option<HistoryAction>,
    snapshot: Option<String>,
}

impl Editor {
    pub(crate) fn relinked(&mut self, old: String, new: &str) {
        self.history.relink(old, new);
        self.rebuild_after_replace();
    }

    pub(crate) fn restore_version(&mut self, ui: &Ui<'_>, source: &mut String, restored: &str) {
        let before = self.location(ui);
        self.history.split();
        self.history.record(source, restored, before, 0..0);
        if self.view == View::Read {
            self.view = View::Live;
        }
        self.rebuild_after_replace();
        self.jump(0);
    }

    fn rebuild_after_replace(&mut self) {
        self.snapshot = None;
        self.reader = None;
        self.live_rows.clear();
        self.search.invalidate();
        self.activate();
    }

    pub fn saved(&mut self) {
        self.history.split();
    }

    pub fn activate(&mut self) {
        self.focus_pending = true;
        self.active = None;
        self.drag = None;
        self.history.split();
    }

    pub fn jump(&mut self, offset: usize) {
        self.reveal(offset..offset);
    }

    pub(crate) fn reveal(&mut self, selection: Range<usize>) {
        self.activate();
        self.jump_to = Some(selection);
        self.scroll = None;
        self.page_scroll = None;
    }

    pub(crate) fn location(&self, ui: &Ui<'_>) -> Range<usize> {
        if self.view == View::Read
            && let Some((row, _)) = self.page_scroll
            && let Some(block) = self.reader.as_ref().and_then(|r| r.blocks.get(row))
        {
            let at = block.range.start;
            return at..at;
        }
        self.selection(ui)
    }

    pub fn caret(&self, ui: &Ui<'_>) -> usize {
        self.selection(ui).end
    }

    pub fn outline(&self, source: &str) -> Vec<crate::reader::Heading> {
        self.reader
            .as_ref()
            .and_then(Reader::headings)
            .unwrap_or_else(|| crate::reader::outline(source))
    }

    pub(crate) fn selection(&self, ui: &Ui<'_>) -> Range<usize> {
        self.input
            .and_then(|r| ui.text_selection(&r))
            .map_or(0..0, |s| s.anchor..s.caret)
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
        if let Some(input) = self.input {
            ui.replace_text(&input, edit.target, &edit.text);
            ui.select_text(&input, edit.selection);
        }
    }

    fn document_boundary(&mut self, ui: &mut Ui<'_>, len: usize) {
        let Some(field) = self.editing_field() else {
            return;
        };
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
            let anchor = if extend {
                self.selection(ui).start
            } else {
                end
            };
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
            if chord == Binding::InsertRow.default_key() {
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
                if chord == Binding::Indent.default_key() || chord == Binding::Outdent.default_key()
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
        let Some(selection) = ui.text_selection(&input) else {
            return;
        };
        let height = live::line_metrics(ui).1;
        let rows = (input.rect().h / height).floor().max(1.) as isize;
        let delta = if key == Key::PageDown { rows } else { -rows };
        let end = hit::move_lines(ui, source, selection.caret, input.rect().w, delta);
        let start = if ui.input().shift {
            selection.anchor
        } else {
            end
        };
        ui.take_key(key);
        self.reveal(start..end);
    }

    pub fn inactive(&mut self, ui: &mut Ui<'_>, source: &mut String) {
        if self.snapshot.take().is_some()
            && self.view.shows_source()
            && let Some(input) = self.input
        {
            self.scroll = Some(ui.scroll_offset(&input));
        }
        let width = ui.window_size().0;
        let limit = self.settings.layout.width.limit(ui);
        // 保留控件标识和原宽度，后台文稿不接收输入，也无需重新折行。
        ui.row()
            .absolute()
            .inset(0)
            .offset(-width, 0)
            .overflow_hidden()
            .children(|ui| {
                ui.column().fill().children(|ui| {
                    source_area(ui, limit, |ui| {
                        hidden_input(ui.textarea(source).mono().unframed().h_fill().read_only());
                    })
                });
                if self.view == View::Split {
                    ui.column().w(1);
                    ui.column().fill();
                }
            });
    }

    fn replay(&mut self, ui: &mut Ui<'_>, source: &mut String) -> Option<TextUpdate> {
        let input = self.input?;
        let field = self.editing_field();
        for (key, command) in [
            (Key::Undo, HistoryAction::Undo),
            (Key::Redo, HistoryAction::Redo),
        ] {
            if field.is_some_and(|r| ui.key_pressed_on(&r, key)) {
                self.history_action = Some(command);
            }
            ui.take_key(key);
        }
        let command = self.history_action.take()?;
        if self.view == View::Read || !ui.input().preedit.is_empty() {
            return None;
        }
        let (range, change) = match command {
            HistoryAction::Undo => self.history.undo(source),
            HistoryAction::Redo => self.history.redo(source),
        }?;
        ui.select_text(&input, range);
        // 撤销和重做时只将本次差量同步到旧稿，避免复制整篇长文。
        if let (
            Some(old),
            TextUpdate::Line {
                inserted,
                removed_bytes,
                ..
            },
        ) = (&mut self.snapshot, &change)
        {
            old.replace_range(
                inserted.start..inserted.start + removed_bytes,
                &source[inserted.clone()],
            );
        } else {
            self.snapshot = None;
        }
        self.activate();
        Some(change)
    }

    fn record(&mut self, ui: &Ui<'_>, source: &str, before: Range<usize>) -> TextUpdate {
        let after = self.selection(ui);
        self.snapshot.as_mut().map_or(TextUpdate::Rebuild, |old| {
            self.history.record(old, source, before, after)
        })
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
        source: &mut String,
        previous: View,
        title: &mut title::FileTitle,
        gallery: &mut Gallery<'_>,
    ) -> Option<TextUpdate> {
        let naming = title.state == title::TitleState::Blur;
        // 点击导航控件可能早于本帧文字写回，保留组词或刚上屏时的输入目标。
        if !naming
            && !self.search.focused
            && let Some(input) = self.editing_field()
            && input.focused()
            && (!ui.input().preedit.is_empty() || !ui.input().text.is_empty())
        {
            ui.focus(&input);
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
        self.document_boundary(ui, source.len());
        let replayed = if naming {
            None
        } else {
            self.replay(ui, source)
        };
        let jump = self.jump_to.take();
        if let (Some(selection), Some(input)) = (&jump, self.input) {
            ui.select_text(&input, selection.clone());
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
            self.active = None;
        }
        let before = self.selection(ui);
        let caret = before.end;
        self.snapshot.get_or_insert_with(|| source.clone());
        // 分栏时源码与阅读列表平分空间，其他视图仍复用相同的全文输入框。
        ui.row().fill().overflow_hidden().children(|ui| {
            let input = self.source_field(ui, source, title);
            self.history.observe(ui, &input);
            let opening = self.input.is_none() && !source.is_empty();
            if opening {
                ui.select_text(&input, jump.clone().unwrap_or(0..0));
            }
            if self.view.shows_source() && input.focused() {
                self.follow_reflow(ui, &input);
            }
            self.input = Some(input);
            if focus && self.view == View::Live {
                ui.focus(&input);
            }
            let change = if input.changed() {
                let edit = self.record(ui, source, before);
                // 同一帧既撤销又输入，后一处偏移针对的是中间版本。
                Some(if replayed.is_some() {
                    TextUpdate::Rebuild
                } else {
                    edit
                })
            } else {
                replayed
            };
            let changed = change.is_some();
            let rows_before = self.live_rows.len();
            if let Some(edit) = &change {
                self.update_reader(source, edit);
                self.search.invalidate();
            }
            if self.view.shows_source() {
                if input.hovered() && !ui.dropped_files().is_empty() {
                    self.image_action = pictures::dropped(ui, self.caret(ui));
                }
                self.source_link(ui, source, &input);
                self.source_menu(ui, source, &input);
                if focus {
                    ui.focus(&input);
                    if let Some(scroll) = self.scroll.take() {
                        ui.set_scroll_offset(&input, scroll);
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
            // CPUI 首次创建输入框时光标在文末，待定位生效后再判断首段能否即时编辑。
            if opening && self.view == View::Live {
                return change;
            }
            let positioning = self.active.is_some_and(|p| p.positioning);
            let Some((list, index)) = self.preview(ui, source, &input, title, gallery) else {
                return change;
            };
            let moved = (self.view == View::Split || input.focused() || self.search.focused)
                && caret != self.caret(ui);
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

    fn follow_reflow(&self, ui: &mut Ui<'_>, input: &Response) {
        let Some(previous) = self.input else { return };
        let area = input.rect();
        let old = previous.rect();
        if area.w == old.w && area.h == old.h {
            return;
        }
        // 分栏或缩放会改变折行位置，CPUI 仅在移动光标或输入时自动追踪。
        if let Some(selection) = ui.text_selection(input) {
            let caret = selection.caret_rect;
            let delta = (caret.y - area.y).min(0.) + (caret.bottom() - area.bottom()).max(0.);
            if delta != 0. {
                ui.set_scroll_offset(input, ui.scroll_offset(input) + delta);
            }
        }
    }

    fn preview(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        input: &Response,
        title: &mut title::FileTitle,
        gallery: &mut Gallery<'_>,
    ) -> Option<(Response, usize)> {
        let selection = ui.text_selection(input)?;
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
                if row == 0 && self.view == View::Read {
                    title.show_reading(ui, limit);
                }
                let link =
                    reader.blocks[row].show(ui, self.settings.layout.spacing, |ui, picture| {
                        gallery.show(ui, picture);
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
        )?;
        let index = paragraph.index;
        let result = paragraph.show(ui, input, self.active, &mut self.drag, title, gallery);
        if let Some(active) = result.active {
            self.history.observe(ui, &active.input);
        }
        if result.link_hovered {
            ui.set_cursor(CursorIcon::Pointer);
        } else if result.list.hovered() && !gallery.captured {
            ui.set_cursor(CursorIcon::Text);
        }
        if let Some(request) = result.request {
            self.perform(ui, source, request);
        } else if let Some(range) = result.selection {
            ui.select_text(input, range);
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
        source: &mut String,
        title: &mut title::FileTitle,
    ) -> Response {
        let width = ui.window_size().0;
        let limit = self.settings.layout.width.limit(ui);
        let pane = ui.column().fill();
        let pane = if self.view.shows_source() {
            pane
        } else {
            pane.absolute().inset(0).offset(-width, 0)
        };
        let (input, area) = pane.children_with_response(|ui| {
            source_area(ui, limit, |ui| {
                match self.view {
                    View::Source => title.show(ui, limit),
                    View::Split => title.show_reading(ui, limit),
                    View::Live | View::Read => {}
                }
                let len = source.len();
                let colors = Palette::get(ui);
                let mut field = ui.textarea(source).mono().unframed().h_fill();
                match self.view {
                    View::Source | View::Split => {
                        for hit in self.search.highlights(0..len, colors) {
                            field = field.highlight(hit.range, hit.color);
                        }
                        field.aria_label("Markdown 源码").autofocus().response()
                    }
                    View::Read => hidden_input(field.read_only()),
                    View::Live => hidden_input(field),
                }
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
            let rect = input.rect();
            let offset = if y < rect.y {
                0
            } else if y >= rect.bottom() {
                source.len()
            } else {
                self.caret(ui)
            };
            // 按下和松开可能在同一帧，等全文选区生效时再聚焦。
            self.focus_pending = true;
            let anchor = if ui.input().shift {
                self.selection(ui).start
            } else {
                offset
            };
            ui.select_text(&input, anchor..offset);
        }
        input
    }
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

fn source_area<T>(ui: &mut Ui<'_>, limit: f32, build: impl FnOnce(&mut Ui<'_>) -> T) -> T {
    ui.column()
        .fill()
        .self_center()
        .max_w(limit + 2. * PAGE_PADDING_X)
        .px(PAGE_PADDING_X)
        .pt(28)
        .pb(18)
        .children(build)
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
