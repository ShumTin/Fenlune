use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use cpui::{FileDialog, Ui};

use crate::app::Fenlune;
use crate::file::{
    self,
    trash::{DeleteMethod, SelectedFile, TrashItem, TrashSettings},
};
use crate::workflow::{Flow, Picker, Reveal};

use self::batch::Batch;
pub(super) use self::batch::Completed;
use super::{FileResult, ReturnTo};

mod batch;
mod view;

const TRASH: &str = "fenlune-trash";
const CLEAR: &str = "fenlune-trash-clear";

pub(crate) struct TrashDialog {
    directory: PathBuf,
    items: Vec<TrashItem>,
    confirming: bool,
}

enum Action {
    Restore(usize),
    Delete(usize),
    OpenFolder,
    RestoreAll,
    DeleteAll,
    Confirm,
    Back,
    Close,
}

pub(crate) struct Restore {
    file: SelectedFile,
    original: Option<PathBuf>,
    settings: TrashSettings,
    pending: VecDeque<TrashItem>,
}

impl Fenlune {
    pub(crate) fn open_trash(&mut self, ui: &mut Ui<'_>) {
        let settings = self.tabs.trash.clone();
        self.run_file_task(ui, ReturnTo::Editor, move || {
            let items = settings.list()?;
            let directory = settings.directory.ok_or("回收站目录不可用。")?;
            Ok(FileResult::Listed(TrashDialog {
                directory,
                items,
                confirming: false,
            }))
        });
    }

    pub(super) fn trash_prompt(&mut self, ui: &mut Ui<'_>) {
        let Flow::Trash(dialog) = &mut self.flow else {
            return;
        };
        let key = if dialog.confirming { CLEAR } else { TRASH };
        let choice = dialog.show(ui);
        if self.tabs.trash.directory.as_ref() != Some(&dialog.directory) {
            ui.close_dialog(key);
            self.open_trash(ui);
            return;
        }
        let action = if ui.dialog_dismissed(key) {
            if dialog.confirming {
                Action::Back
            } else {
                Action::Close
            }
        } else if let Some(choice) = choice {
            choice
        } else {
            return;
        };
        if matches!(action, Action::OpenFolder) {
            if self.reveal.is_none() {
                match Reveal::folder(ui.waker(), dialog.directory.clone()) {
                    Ok(task) => self.reveal = Some(task),
                    Err(message) => {
                        ui.toast(message).warning();
                    }
                }
            }
            return;
        }
        ui.close_dialog(key);
        ui.request_repaint();
        let index = match action {
            Action::Restore(index) | Action::Delete(index) => index,
            Action::Close => return self.finish_file_task(ui, ReturnTo::Editor),
            Action::DeleteAll | Action::Back => {
                dialog.confirming = matches!(action, Action::DeleteAll);
                return;
            }
            Action::Confirm => {
                let batch = Batch::new(dialog, &self.tabs);
                return self.run_file_task(ui, ReturnTo::Trash, move || Ok(batch.clear()));
            }
            Action::RestoreAll => {
                let batch = Batch::new(dialog, &self.tabs);
                return self.run_file_task(ui, ReturnTo::Trash, move || Ok(batch.restore()));
            }
            Action::OpenFolder => unreachable!(),
        };
        let item = &dialog.items[index];
        let Ok(file) = item.select() else {
            self.flow = Flow::Notice("回收站中的文件已更改或无法读取，请重新打开回收站。".into());
            return;
        };
        let mut settings = self.tabs.trash.clone();
        if matches!(action, Action::Delete(_)) {
            settings.method = DeleteMethod::Permanent;
            self.request_deletion(ui, file, settings, ReturnTo::Trash);
        } else {
            let request = Restore {
                file,
                original: item.original.clone(),
                settings,
                pending: VecDeque::new(),
            };
            self.begin_restore(ui, request);
        }
    }

    fn begin_restore(&mut self, ui: &mut Ui<'_>, request: Restore) {
        if self.tabs.owner(&request.file.path).is_some() {
            self.flow = Flow::Notice("请先关闭正在编辑的回收站文稿，再恢复文件。".into());
            return;
        }
        if let Some(to) = available_original(&request.original)
            && self.tabs.owner(to).is_none()
        {
            let to = to.to_owned();
            self.restore_to(ui, request, to);
        } else {
            self.pick(ui, Picker::Restore(Box::new(request)));
        }
    }

    pub(crate) fn restore_to(&mut self, ui: &mut Ui<'_>, request: Restore, to: PathBuf) {
        if self.tabs.trash.directory != request.settings.directory {
            self.flow = Flow::Notice("回收站目录已更改，已停止恢复。".into());
            return;
        }
        if self.tabs.owner(&to).is_some() || self.tabs.owner(&request.file.path).is_some() {
            self.flow = Flow::Notice("文件正在编辑，请先关闭文稿或选择其他恢复位置。".into());
            return;
        }
        // 即使系统另存为对话框允许覆盖，实际移动也始终要求目标不存在。
        self.run_file_task(ui, ReturnTo::Trash, move || {
            request.file.restore(&to)?;
            let from = request.file.path.clone();
            let warning = request.settings.forget(&from).err().map(|_| {
                request
                    .settings
                    .index_warning("已恢复文件，未能清除原位置记录。")
            });
            Ok(FileResult::Restored {
                from,
                to,
                warning,
                pending: request.pending,
            })
        });
    }
}

impl Restore {
    pub(crate) fn picker(&self) -> FileDialog {
        let suggested = self.original.as_deref().unwrap_or(&self.file.path);
        let name = suggested.file_name().unwrap_or_default().to_string_lossy();
        let picker = FileDialog::save_file()
            .title("选择恢复位置")
            .file_name(name);
        if let Some(dir) = self.original.as_deref().and_then(Path::parent)
            && file::check_directory(dir).is_ok()
        {
            return picker.directory(dir);
        }
        picker
    }
}

fn available_original(original: &Option<PathBuf>) -> Option<&Path> {
    original.as_deref().filter(|path| {
        file::local_path(path)
            && path.parent().is_some_and(Path::is_dir)
            && matches!(path.try_exists(), Ok(false))
    })
}
