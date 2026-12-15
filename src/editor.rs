use std::ops::Range;

use cpui::{Key, Response, Ui};

use crate::reader::Reader;

use self::history::History;
use self::live::Paragraph;

mod format;
mod history;
mod live;
mod toolbar;

#[cfg(test)]
mod tests;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    #[default]
    Source,
    Live,
    Read,
}

enum HistoryAction {
    Undo,
    Redo,
}

#[derive(Default)]
pub(crate) struct Editor {
    pub view: View,
    input: Option<Response>,
    reader: Option<Reader>,
    scroll: Option<f32>,
    page_scroll: Option<(usize, f32)>,
    active: Option<live::ActiveParagraph>,
    focus_pending: bool,
    jump_to: Option<usize>,
    history: History,
    history_action: Option<HistoryAction>,
    snapshot: Option<String>,
}

impl Editor {
    pub fn saved(&mut self) {
        self.history.split();
    }

    pub fn activate(&mut self) {
        self.focus_pending = true;
        self.active = None;
        self.history.split();
    }

    pub fn jump(&mut self, offset: usize) {
        self.activate();
        self.jump_to = Some(offset);
        self.scroll = None;
        self.page_scroll = None;
    }

    pub fn caret(&self, ui: &Ui<'_>) -> usize {
        self.selection(ui).end
    }

    fn selection(&self, ui: &Ui<'_>) -> Range<usize> {
        self.input
            .and_then(|r| ui.text_selection(&r))
            .map_or(0..0, |s| s.anchor..s.caret)
    }

    fn editing_field(&self) -> Option<Response> {
        match self.view {
            View::Source => self.input,
            View::Live => self.active.map(|paragraph| paragraph.input),
            View::Read => None,
        }
    }

    pub fn inactive(&mut self, ui: &mut Ui<'_>, source: &mut String) {
        if self.snapshot.take().is_some()
            && self.view == View::Source
            && let Some(input) = self.input
        {
            self.scroll = Some(ui.scroll_offset(&input));
        }
        let width = ui.window_size().0;
        // 保留控件标识和原宽度，后台文稿不接收输入，也无需重新折行。
        ui.stack()
            .absolute()
            .inset(0)
            .offset(-width, 0)
            .overflow_hidden()
            .children(|ui| {
                ui.column().fill().items_center().children(|ui| {
                    source_area(ui, |ui| {
                        ui.textarea(source)
                            .aria_label("后台文稿")
                            .unframed()
                            .h_fill()
                            .read_only()
                            .tab_stop(false);
                    })
                });
            });
    }

    fn replay(&mut self, ui: &mut Ui<'_>, source: &mut String) -> bool {
        let Some(input) = self.input else {
            return false;
        };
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
        let Some(command) = self.history_action.take() else {
            return false;
        };
        if self.view == View::Read || !ui.input().preedit.is_empty() {
            return false;
        }
        let selected = match command {
            HistoryAction::Undo => self.history.undo(source),
            HistoryAction::Redo => self.history.redo(source),
        };
        let Some(range) = selected else { return false };
        ui.select_text(&input, range);
        self.snapshot = None;
        self.activate();
        true
    }

    fn record(&mut self, ui: &Ui<'_>, source: &str, before: Range<usize>, input: &Response) {
        let after = self.selection(ui);
        let typing = (self.view == View::Source && !ui.input().text.is_empty() && !input.pasted())
            .then(|| ui.elapsed());
        if let Some(snapshot) = &mut self.snapshot {
            self.history.record(snapshot, source, before, after, typing);
        }
    }

    pub fn show(&mut self, ui: &mut Ui<'_>, source: &mut String, previous: View) -> bool {
        // 点击禁用的导航控件也会让输入框失焦，组词时保留原来的输入目标。
        if !ui.input().preedit.is_empty()
            && let Some(input) = self.editing_field()
        {
            ui.focus(&input);
        }
        if previous != self.view {
            self.activate();
        }
        let replayed = self.replay(ui, source);
        let jump = self.jump_to.take();
        if let (Some(offset), Some(input)) = (jump, self.input) {
            ui.select_text(&input, offset..offset);
        }
        let focus = std::mem::take(&mut self.focus_pending);
        if focus && self.view != View::Source {
            ui.clear_focus();
        }
        let forward = self.view == View::Live
            && self.active.is_some_and(|p| p.input.focused())
            && live::uses_document_keys(ui);
        if forward && let Some(input) = self.input {
            ui.focus(&input);
            self.active = None;
        }
        let before = self.selection(ui);
        self.snapshot.get_or_insert_with(|| source.clone());
        ui.stack().fill().overflow_hidden().children(|ui| {
            let input = self.source_field(ui, source);
            if self.input.is_none() && !source.is_empty() {
                let first = jump.unwrap_or(0);
                ui.select_text(&input, first..first);
            }
            self.input = Some(input);
            if input.changed() {
                self.record(ui, source, before, &input);
            }
            let changed = input.changed() || replayed;
            if changed {
                self.reader = None;
            }
            if self.view == View::Source {
                if focus {
                    ui.focus(&input);
                    if let Some(scroll) = self.scroll.take() {
                        ui.set_scroll_offset(&input, scroll);
                    }
                }
                return changed;
            }
            if previous != self.view {
                self.scroll = (previous == View::Source && self.view == View::Read)
                    .then(|| ui.scroll_offset(&input));
            }
            let Some((list, index)) = self.preview(ui, source, &input) else {
                return changed;
            };
            if previous != self.view || jump.is_some() {
                ui.set_top_row(&list, index, 0);
            } else if forward || changed {
                ui.scroll_to_row(&list, index);
            } else if focus && let Some((row, offset)) = self.page_scroll {
                ui.set_top_row(&list, row, offset);
            }
            self.page_scroll = Some(ui.top_row(&list));
            changed
        })
    }

    fn preview(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        input: &Response,
    ) -> Option<(Response, usize)> {
        let selection = ui.text_selection(input)?;
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let index = reader.block_at(selection.caret);
        if self.view == View::Read {
            let list = page(ui, reader, |ui, row| reader.blocks[row].show(ui));
            return Some((list, index));
        }
        if let Some(paragraph) = Paragraph::from_selection(source, &reader.blocks[index], selection)
        {
            let result = paragraph.show(ui, reader, index, input, self.active.map(|p| p.start));
            if let Some(range) = result.selection {
                ui.select_text(input, range);
            } else {
                self.active = result.active;
                return Some((result.list, index));
            }
        }
        self.view = View::Source;
        self.active = None;
        ui.focus(input);
        None
    }

    fn source_field(&self, ui: &mut Ui<'_>, source: &mut String) -> Response {
        let width = ui.window_size().0;
        let pane = ui.column().fill().items_center();
        let pane = if self.view == View::Source {
            pane
        } else {
            pane.absolute().inset(0).offset(-width, 0)
        };
        pane.children(|ui| {
            source_area(ui, |ui| {
                let field = ui
                    .textarea(source)
                    .aria_label("Markdown 源码")
                    .placeholder("开始写作…")
                    .unframed()
                    .h_fill();
                match self.view {
                    View::Source => field.autofocus().response(),
                    View::Read => field.read_only().tab_stop(false).response(),
                    View::Live => field.tab_stop(false).response(),
                }
            })
        })
    }
}

fn source_area<T>(ui: &mut Ui<'_>, build: impl FnOnce(&mut Ui<'_>) -> T) -> T {
    ui.column()
        .fill()
        .max_w(688)
        .px(24)
        .pt(36)
        .pb(18)
        .children(build)
}

fn page(ui: &mut Ui<'_>, reader: &Reader, mut show: impl FnMut(&mut Ui<'_>, usize)) -> Response {
    ui.list(reader.blocks.len())
        .estimated_row_height(52)
        .h_fill()
        .show(|ui, row| {
            ui.column().w_fill().items_center().children(|ui| {
                ui.column()
                    .w_fill()
                    .max_w(688)
                    .px(24)
                    .pt(if row == 0 { 32 } else { 8 })
                    .pb(8)
                    .children(|ui| show(ui, row));
            });
        })
}
