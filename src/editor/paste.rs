use std::ops::Range;

use cpui::{Key, KeyCode, Shortcut, Ui};
use fenlune_editor::splice;

use crate::app::shortcuts::Binding;
use crate::reader::{InlineStyle, Reader};

use super::inline::Projection;
use super::menu::Request;
use super::table::cell_edit;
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

pub(super) fn native_paste(key: Shortcut) -> bool {
    key == Shortcut::new(Key::Insert).shift()
        || key.key == KeyCode::Char('v') && (key.mods.ctrl || key.mods.cmd)
}

// CPUI 在按下 Ctrl+V 时就将剪贴板文字放入输入队列，改键后要保留按键并忽略这段文字。
pub(super) fn displaced_text(ui: &Ui<'_>) -> bool {
    let input = ui.input();
    let &[key] = input.shortcuts.as_slice() else {
        return false;
    };
    !input.text.is_empty()
        && input.preedit.is_empty()
        && key.key == KeyCode::Char('v')
        && native_paste(key)
        && Binding::Paste.key(ui) != Some(key)
        && Binding::PastePlain.key(ui) != Some(key)
}

impl Editor {
    pub(super) fn paste_shortcut(&mut self, ui: &mut Ui<'_>, source: &str) {
        let input = ui.input();
        let [key] = input.shortcuts.as_slice() else {
            return;
        };
        if !input.preedit.is_empty() || !self.editing_field().is_some_and(|field| field.focused()) {
            return;
        }
        let insert = *key == Shortcut::new(Key::Insert).shift();
        let native = native_paste(*key);
        let regular = insert || Some(*key) == Binding::Paste.key(ui);
        let plain = Some(*key) == Binding::PastePlain.key(ui);
        if !regular && !plain {
            return;
        }
        if plain && native {
            return;
        }
        let selection = self.selection();
        let target = selection.start.min(selection.end)..selection.start.max(selection.end);
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let clipboard = (!native && input.text.is_empty())
            .then(|| ui.clipboard_text())
            .flatten();
        let raw = clipboard.as_deref().unwrap_or(&input.text);
        let markdown = regular
            .then(|| Markdown::read(raw))
            .flatten()
            .and_then(|md| md.at(source, reader, &target));
        let Some(text) = markdown
            .as_deref()
            .or_else(|| (!native && !raw.is_empty()).then_some(raw))
        else {
            if regular
                && raw.is_empty()
                && let Some(request) = screenshot(ui, reader, &target)
            {
                ui.clear_focus();
                self.perform(ui, source, request);
            }
            return;
        };
        let text = text.to_owned();
        ui.clear_focus();
        self.replace_clipboard(ui, source, target, &text);
    }

    pub(super) fn replace_clipboard(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        target: Range<usize>,
        text: &str,
    ) {
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let block = &reader.blocks[reader.block_at(target.start)];
        let edit = if self.view == View::Live
            && !target.is_empty()
            && !block.inline.is_empty()
            && target.end <= block.range.end
        {
            Projection::new(source, block.range.clone(), Some(block), target.clone())
                .splice(target, text)
        } else {
            splice(target, text)
        };
        let edit = if self.view == View::Live {
            cell_edit(source, reader, edit)
        } else {
            edit
        };
        self.perform(ui, source, Request::Replace(edit));
    }
}
