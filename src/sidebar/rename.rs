use std::path::Path;

use cpui::{Key, Theme, Ui};

use crate::file::FileError;
use crate::file::trash::SelectedFile;
use crate::tabs::Tabs;

use super::{Entry, EntryKind, ITEM_MARGIN, Sidebar};

#[derive(Clone, Copy)]
pub(crate) enum RenameFocus {
    Editor,
    Row,
}

#[derive(PartialEq)]
enum State {
    Start,
    Editing,
    Hidden,
    Submit,
    Cancel,
    Blur,
    Return,
}

pub(super) struct Rename {
    file: SelectedFile,
    kind: EntryKind,
    depth: usize,
    text: String,
    state: State,
    focus: RenameFocus,
}

impl Sidebar {
    pub(crate) fn begin_rename(
        &mut self,
        entry: Entry,
        focus: RenameFocus,
    ) -> Result<(), FileError> {
        let file = SelectedFile::read(entry.path)?;
        let text = file
            .path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.rename = Some(Rename {
            file,
            text,
            kind: entry.kind,
            depth: entry.depth,
            state: State::Start,
            focus,
        });
        Ok(())
    }

    pub(crate) fn prepare_rename(&mut self) -> bool {
        let Some(rename) = &mut self.rename else {
            return false;
        };
        // 目录收起、虚拟列表滚出视口后，不能让另一行接管输入。
        if rename.state == State::Editing {
            rename.state = State::Hidden;
        }
        rename.state != State::Return
    }

    pub(crate) fn finish_rename(&mut self, ui: &mut Ui<'_>, tabs: &mut Tabs) {
        let Some(mut rename) = self.rename.take() else {
            return;
        };
        match rename.state {
            State::Editing => {
                self.rename = Some(rename);
                return;
            }
            State::Start | State::Hidden | State::Return => return,
            State::Submit | State::Blur => match tabs.rename_file(&mut rename.file, &rename.text) {
                Ok(to) => {
                    self.renamed(&rename.file.path, &to);
                    rename.file.path = to;
                }
                Err(error) => {
                    ui.toast("无法重命名文件").description(error).warning();
                    if rename.state == State::Submit {
                        rename.state = State::Start;
                        self.rename = Some(rename);
                        ui.request_repaint();
                        return;
                    }
                }
            },
            State::Cancel => {}
        }
        // 点击其他控件时尊重新的焦点。回车和 Esc 则回到发起改名的位置。
        if rename.state != State::Blur {
            match rename.focus {
                RenameFocus::Editor => tabs.current_mut().editor.activate(),
                RenameFocus::Row => {
                    rename.state = State::Return;
                    self.rename = Some(rename);
                }
            }
        }
        ui.request_repaint();
    }
}

impl Rename {
    pub(super) fn matches(&self, path: &Path, kind: EntryKind, depth: usize) -> bool {
        self.kind == kind && self.depth == depth && self.file.path == path
    }

    pub(super) fn returning(&self) -> bool {
        self.state == State::Return
    }

    pub(super) fn input(&mut self, ui: &mut Ui<'_>, theme: Theme, padding: usize) {
        // 单行输入框按主题里的控件高度布局，保持和原文件行等高，避免末行被列表裁切。
        let theme = Theme {
            control_height: theme.row_height,
            ..theme
        };
        let field = ui
            .row()
            .w_fill()
            .mx(ITEM_MARGIN)
            .my(1)
            .pl(padding)
            .h(theme.row_height)
            .items_center()
            .children(|ui| {
                ui.with_theme(theme, |ui| {
                    ui.text_input(&mut self.text)
                        .aria_label("新文件名")
                        .w_fill()
                        .response()
                })
            });
        let composing = !ui.input().preedit.is_empty();
        self.state = if self.state == State::Start {
            ui.focus(&field);
            ui.select_text(&field, 0..self.text.len());
            State::Editing
        } else if !composing && ui.key_pressed(Key::Escape) {
            ui.take_key(Key::Escape);
            State::Cancel
        } else if !composing && field.submitted() {
            ui.take_key(Key::Enter);
            State::Submit
        } else if field.lost_focus() {
            if composing {
                State::Cancel
            } else {
                State::Blur
            }
        } else {
            State::Editing
        };
    }
}
