use std::ops::Range;

use cpui::{Key, Response, TextSelection, Ui};

use crate::reader::{Block, Reader};

use super::BLOCK_PADDING;
use super::history::replacement;

#[derive(Clone, Copy)]
pub(super) struct ActiveParagraph {
    pub start: usize,
    pub input: Response,
}

pub(super) struct LivePage {
    pub list: Response,
    pub active: Option<ActiveParagraph>,
    pub selection: Option<Range<usize>>,
}

// 跨段移动和删除由全文输入框处理。
pub(super) fn uses_document_keys(ui: &Ui<'_>) -> bool {
    ui.input().preedit.is_empty()
        && ui.input().keys.iter().any(|key| {
            matches!(
                key,
                Key::SelectAll
                    | Key::Up
                    | Key::Down
                    | Key::Left
                    | Key::Right
                    | Key::WordLeft
                    | Key::WordRight
                    | Key::Backspace
                    | Key::Delete
                    | Key::PageUp
                    | Key::PageDown
            )
        })
}

pub(super) struct Paragraph<'a> {
    source: &'a str,
    start: usize,
    selection: TextSelection,
}

impl<'a> Paragraph<'a> {
    pub fn from_selection(
        source: &'a str,
        block: &Block,
        selection: TextSelection,
    ) -> Option<Self> {
        let span = selection.range();
        if !block.editable() || source.get(span.clone()).is_none() {
            return None;
        }
        // 光标在文首空行时，把它们连同首段一起编辑，保留原始换行。
        let start = if span.start < block.range.start {
            if !source.get(..block.range.start)?.trim().is_empty() {
                return None;
            }
            0
        } else {
            block.range.start
        };
        // 段尾刚输入的空行暂属当前段。选区跨过正文边界时交回源码视图。
        if span.end > block.range.end
            && (span.start != span.end || !source.get(block.range.end..span.end)?.trim().is_empty())
        {
            return None;
        }
        let end = block.range.end.max(span.end);
        Some(Self {
            source: source.get(start..end)?,
            start,
            selection,
        })
    }

    pub fn show(
        &self,
        ui: &mut Ui<'_>,
        reader: &Reader,
        index: usize,
        full: &Response,
        previous: Option<usize>,
    ) -> LivePage {
        let mut active = None;
        let mut released = false;
        let mut clicked = None;
        let mut under_pointer = None;
        let list = super::page(ui, reader, |ui, row| {
            let block = &reader.blocks[row];
            if row == index {
                let local = self.edit(ui, full, previous);
                released = local.released();
                active = Some(ActiveParagraph {
                    start: self.start,
                    input: local,
                });
                return;
            }
            let (_, area) = ui
                .column()
                .w_fill()
                .children_with_response(|ui| block.show(ui));
            if area.clicked() {
                clicked = Some(block);
            }
            // 拖到相邻段落的上下留白也算进入该段，单击仍只命中正文。
            let mut target = area.rect();
            target.y -= BLOCK_PADDING;
            target.h += 2. * BLOCK_PADDING;
            if ui.pointer().is_some_and(|(x, y)| target.contains(x, y)) {
                under_pointer = Some(block);
            }
        });
        let mut selection = None;
        if ui.input().preedit.is_empty() && !ui.input().cancel {
            let destination = if released { under_pointer } else { clicked };
            if let Some(block) = destination {
                let start = block.range.start;
                if released || ui.input().shift {
                    let end = if start < self.selection.anchor {
                        start
                    } else {
                        block.range.end
                    };
                    selection = Some(self.selection.anchor..end);
                } else {
                    ui.select_text(full, start..start);
                }
            }
        }
        LivePage {
            list,
            active,
            selection,
        }
    }

    fn edit(&self, ui: &mut Ui<'_>, full: &Response, previous: Option<usize>) -> Response {
        let mut value = self.source.to_owned();
        let accent = ui.theme().accent;
        let local = ui.column().w_fill().py(4).children(|ui| {
            ui.column()
                .absolute()
                .left(-17)
                .inset_y(4)
                .w(2)
                .rounded(1)
                .bg(accent)
                .children(|_| {});
            ui.textarea(&mut value)
                .aria_label("当前段落")
                .unframed()
                .multiline(1)
                .max_rows(24)
                .placeholder("开始写作…")
                .response()
        });
        if previous != Some(self.start) {
            ui.focus(&local);
            ui.select_text(
                &local,
                self.selection.anchor - self.start..self.selection.caret - self.start,
            );
            return local;
        }
        if local.changed() {
            let (range, inserted) = replacement(self.source, &value);
            ui.replace_text(
                full,
                self.start + range.start..self.start + range.end,
                inserted,
            );
        }
        if let Some(cursor) = ui.text_selection(&local) {
            let anchor = self.start + cursor.anchor;
            let caret = self.start + cursor.caret;
            if local.changed() || (anchor, caret) != (self.selection.anchor, self.selection.caret) {
                ui.select_text(full, anchor..caret);
            }
        }
        local
    }
}
