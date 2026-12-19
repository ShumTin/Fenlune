use std::ops::Range;
use std::path::Path;

use cpui::{Font, Response, Ui};

use crate::document::Document;
pub(super) use crate::document::images::address;
use crate::reader::{InlineStyle, Reader, hit};

use super::Editor;
use super::format::Edit;
use super::live::line_metrics;
use super::menu::splice;
use super::source_bounds;
use super::table::cell_edit;

const DIALOG: &str = "insert-link";

pub(crate) struct Link {
    range: Range<usize>,
    label: String,
    address: String,
    title: String,
}

pub(crate) enum Decision {
    Cancel,
    Insert,
}

impl Link {
    pub(super) fn new(source: &str, selection: Range<usize>, reader: &Reader) -> Self {
        let range = selection.start.min(selection.end)..selection.start.max(selection.end);
        let block = &reader.blocks[reader.block_at(range.start)];
        // 在已有链接内打开时直接编辑原链接，避免嵌套一层方括号。
        if let Some(link) = block.inline.iter().find(|link| {
            link.style == InlineStyle::Link
                && source[link.outer.clone()].starts_with('[')
                && link.outer.start <= range.start
                && range.end <= link.outer.end
        }) {
            let target = source[link.inner.end + 2..link.outer.end - 1].trim();
            // 尖括号中的地址可以含空格。可选标题留在原位，不并入可编辑的地址。
            let end = if target.starts_with('<') {
                target.find('>').map(|i| i + 1)
            } else {
                target.find(char::is_whitespace)
            };
            let (address, title) = target.split_at(end.unwrap_or(target.len()));
            return Self {
                range: link.outer.clone(),
                label: source[link.inner.clone()]
                    .replace("\\[", "[")
                    .replace("\\]", "]"),
                address: address
                    .strip_prefix('<')
                    .and_then(|s| s.strip_suffix('>'))
                    .unwrap_or(address)
                    .to_owned(),
                title: title.to_owned(),
            };
        }
        Self {
            label: source[range.clone()].replace('\n', " "),
            range,
            address: String::new(),
            title: String::new(),
        }
    }

    pub(crate) fn prompt(&mut self, ui: &mut Ui<'_>) -> Option<Decision> {
        let opening = !ui.is_dialog_open(DIALOG);
        if opening {
            ui.open_dialog(DIALOG);
        }
        let choice = ui
            .dialog(DIALOG)
            .title("插入链接")
            .children(|ui| {
                let empty = self.label.is_empty();
                let name = ui
                    .text_input(&mut self.label)
                    .aria_label("链接文字")
                    .placeholder("链接文字（留空使用地址）")
                    .w_fill()
                    .response();
                let url = ui
                    .text_input(&mut self.address)
                    .aria_label("链接地址")
                    .placeholder("链接地址")
                    .w_fill()
                    .response();
                if opening {
                    ui.focus(if empty { &name } else { &url });
                }
                let valid = !self.address.trim().is_empty();
                if name.submitted() && !valid {
                    ui.focus(&url);
                }
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Decision::Cancel);
                    }
                    let submit = ui.button("插入").primary().disabled(!valid).clicked();
                    (valid
                        && ui.input().preedit.is_empty()
                        && (submit || url.submitted() || name.submitted()))
                    .then_some(Decision::Insert)
                })
            })
            .flatten();
        if ui.dialog_dismissed(DIALOG) {
            return Some(Decision::Cancel);
        }
        if choice.is_some() {
            ui.close_dialog(DIALOG);
        }
        choice
    }

    fn edit(&self) -> Edit {
        let target = self.address.trim();
        let label = if self.label.trim().is_empty() {
            target
        } else {
            &self.label
        };
        let label = escape_label(label);
        let address = address(target);
        let text = format!("[{label}]({address}{})", self.title);
        let caret = self.range.start + text.len();
        Edit {
            target: self.range.clone(),
            text,
            selection: caret..caret,
        }
    }
}

fn escape_label(label: &str) -> String {
    label.replace('[', "\\[").replace(']', "\\]")
}

pub(crate) fn image_reference(label: &str, address: &str) -> String {
    let alt = escape_label(&label.replace('\\', "\\\\")).replace('|', "\\|");
    format!("![{alt}]({address})")
}

impl Editor {
    pub(super) fn source_link(&mut self, ui: &Ui<'_>, source: &str, input: &Response) {
        if !ui.input().command || !input.clicked() || !ui.input().preedit.is_empty() {
            return;
        }
        let Some(point) = ui.pointer() else { return };
        let Some(hit) = hit::character_at(
            ui,
            source,
            0..source.len(),
            hit::Content::Raw(Font::mono(ui.theme().font_size)),
            source_bounds(ui, input),
            point,
            line_metrics(ui).1,
        ) else {
            return;
        };
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        self.open_link = reader.blocks[reader.block_at(hit.offset)]
            .link_at(hit.offset)
            .map(|link| link.address.to_owned());
    }

    pub(crate) fn insert_image(
        &mut self,
        ui: &mut Ui<'_>,
        document: &Document,
        selection: Range<usize>,
        image: &Path,
        target: &str,
    ) {
        let range = selection.start.min(selection.end)..selection.start.max(selection.end);
        let selected = document.source[range.clone()].replace('\n', " ");
        let label = if selected.trim().is_empty() {
            image
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("图片")
        } else {
            &selected
        };
        self.apply_edit(ui, splice(range, &image_reference(label, target)));
        self.activate();
    }

    pub(crate) fn insert_link(&mut self, ui: &mut Ui<'_>, source: &str, link: &Link) {
        let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
        let edit = cell_edit(source, reader, link.edit());
        self.apply_edit(ui, edit);
        self.activate();
    }
}
