use std::ops::Range;

use cpui::{Key, Shortcut, Ui};

use crate::reader::{InlineStyle, Reader};

use super::inline::Projection;
use super::menu::{Request, splice};
use super::{Editor, ImageAction, View, insert};

mod clipboard;
mod html;
mod inline;
mod table;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::with_html;

enum Markdown {
    Inline(String),
    Block(String),
}

impl Markdown {
    fn read(plain: &str) -> Option<Self> {
        clipboard::html()
            .and_then(|fragment| html::convert(&fragment))
            .or_else(|| table::from_tsv(plain).map(Self::Block))
    }

    fn at(self, source: &str, reader: &Reader, target: &Range<usize>) -> Option<String> {
        if literal(reader, target) {
            return None;
        }
        Some(match self {
            Self::Inline(text) => text,
            Self::Block(text) => insert::block(source, target.clone(), &text).text,
        })
    }
}

// 代码、原文表格内不额外生成标记。选中整个块替换时仍可粘贴富文本。
pub(super) fn literal(reader: &Reader, target: &Range<usize>) -> bool {
    let block = &reader.blocks[reader.block_at(target.start)];
    (!block.editable() && block.range.end >= target.end && block.range != *target)
        || block.inline.iter().any(|part| {
            part.style == InlineStyle::Code
                && part.inner.start <= target.start
                && target.end <= part.inner.end
        })
}

pub(super) fn screenshot(ui: &Ui<'_>, reader: &Reader, range: &Range<usize>) -> Option<Request> {
    if literal(reader, range) || !ui.input().preedit.is_empty() {
        return None;
    }
    let image = ui.clipboard_image()?;
    Some(Request::Image(ImageAction::Paste(range.clone(), image)))
}

pub(super) fn clipboard(
    ui: &Ui<'_>,
    source: &str,
    reader: &Reader,
    target: &Range<usize>,
) -> Option<String> {
    let plain = ui.clipboard_text();
    Markdown::read(plain.as_deref().unwrap_or_default())
        .and_then(|md| md.at(source, reader, target))
        .or(plain)
}

impl Editor {
    pub(super) fn paste_shortcut(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let [key] = input.shortcuts.as_slice() else {
            return;
        };
        if ![Shortcut::command('v'), Shortcut::new(Key::Insert).shift()].contains(key)
            || !input.preedit.is_empty()
            || !self.editing_field().is_some_and(|field| field.focused())
        {
            return;
        }
        let selection = self.selection(ui);
        let target = selection.start.min(selection.end)..selection.start.max(selection.end);
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let Some(md) = Markdown::read(&input.text) else {
            if input.text.is_empty()
                && let Some(request) = screenshot(ui, reader, &target)
            {
                ui.clear_focus();
                self.perform(ui, source, request);
            }
            return;
        };
        let Some(text) = md.at(source, reader, &target) else {
            return;
        };
        let block = &reader.blocks[reader.block_at(target.start)];
        let edit = if self.view == View::Live
            && !target.is_empty()
            && !block.inline.is_empty()
            && target.end <= block.range.end
        {
            Projection::new(source, block.range.clone(), Some(block), target.clone())
                .splice(target, &text)
        } else {
            splice(target, &text)
        };
        // CPUI 已把剪贴板文字放进本帧输入。改写全文后再恢复焦点，避免重复插入。
        ui.clear_focus();
        self.perform(ui, source, Request::Replace(edit));
    }
}
