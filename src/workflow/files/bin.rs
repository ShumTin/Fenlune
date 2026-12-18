use std::path::{Path, PathBuf};
use std::sync::Arc;

use cpui::{FileDialog, Ui, accesskit::Role};

use crate::app::Fenlune;
use crate::file::{
    self,
    trash::{DeleteMethod, SelectedFile, TrashItem, TrashSettings},
};
use crate::style::{Palette, tooltip};
use crate::workflow::{Flow, Picker};

use super::{FileResult, ReturnTo, close_button};

const TRASH: &str = "fenlune-trash";

pub(crate) struct TrashDialog {
    directory: PathBuf,
    items: Vec<TrashItem>,
}

enum Action {
    Restore(usize),
    Delete(usize),
    Close,
}

pub(crate) struct Restore {
    file: SelectedFile,
    original: Option<PathBuf>,
    settings: TrashSettings,
}

impl Fenlune {
    pub(crate) fn open_trash(&mut self, ui: &mut Ui<'_>) {
        let settings = self.tabs.trash.clone();
        self.run_file_task(ui, ReturnTo::Editor, move || {
            let items = settings.list()?;
            let directory = settings.directory.ok_or("回收站目录不可用。")?;
            Ok(FileResult::Listed(TrashDialog { directory, items }))
        });
    }

    pub(super) fn trash_prompt(&mut self, ui: &mut Ui<'_>) {
        let Flow::Trash(dialog) = &self.flow else {
            return;
        };
        let choice = dialog.show(ui);
        let changed = self.tabs.trash.directory.as_ref() != Some(&dialog.directory);
        if ui.dialog_dismissed(TRASH) || matches!(choice, Some(Action::Close)) {
            ui.close_dialog(TRASH);
            self.finish_file_task(ui, ReturnTo::Editor);
            return;
        }
        if changed {
            ui.close_dialog(TRASH);
            self.open_trash(ui);
            return;
        }
        let index = match choice {
            Some(Action::Restore(i) | Action::Delete(i)) => i,
            _ => return,
        };
        ui.close_dialog(TRASH);
        ui.request_repaint();
        let item = &dialog.items[index];
        let Ok(file) = item.select() else {
            self.flow = Flow::Notice("回收站中的文件已更改或无法读取，请重新打开回收站。".into());
            return;
        };
        let mut settings = self.tabs.trash.clone();
        if matches!(choice, Some(Action::Delete(_))) {
            settings.method = DeleteMethod::Permanent;
            self.request_deletion(ui, file, settings, ReturnTo::Trash);
        } else {
            let request = Arc::new(Restore {
                file,
                original: item.original.clone(),
                settings,
            });
            self.begin_restore(ui, request);
        }
    }

    fn begin_restore(&mut self, ui: &mut Ui<'_>, request: Arc<Restore>) {
        if self.tabs.owner(&request.file.path).is_some() {
            self.flow = Flow::Notice("请先关闭正在编辑的回收站文稿，再恢复文件。".into());
            return;
        }
        if let Some(to) = request.original.clone()
            && file::local_path(&to)
            && to.parent().is_some_and(Path::is_dir)
            && matches!(to.try_exists(), Ok(false))
            && self.tabs.owner(&to).is_none()
        {
            self.restore_to(ui, request, to);
        } else {
            self.pick(ui, Picker::Restore(request));
        }
    }

    pub(crate) fn restore_to(&mut self, ui: &mut Ui<'_>, request: Arc<Restore>, to: PathBuf) {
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
            Ok(FileResult::Restored { from, to, warning })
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

impl TrashDialog {
    fn show(&self, ui: &mut Ui<'_>) -> Option<Action> {
        if !ui.is_dialog_open(TRASH) {
            ui.open_dialog(TRASH);
        }
        let scale = ui.theme().text_scale;
        let height = (ui.window_size().1 - 148. - (scale - 1.).max(0.) * 52.).clamp(78., 440.);
        ui.dialog(TRASH)
            .title("Fenlune 回收站")
            .children(|ui| {
                if close_button(ui, "关闭回收站") {
                    return Some(Action::Close);
                }
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    let path = ui
                        .text(self.directory.display())
                        .w_fill()
                        .text_size(12)
                        .muted()
                        .truncate()
                        .response();
                    tooltip(ui, &path, self.directory.display());
                    ui.text(format!("{} 篇文稿", self.items.len()))
                        .text_size(12)
                        .muted();
                });
                if self.items.is_empty() {
                    ui.column()
                        .w_fill()
                        .h(height.min(116.))
                        .center()
                        .children(|ui| {
                            ui.text("回收站为空").muted();
                        });
                    return None;
                }
                let extra = (scale - 1.).max(0.);
                let row = 60. + 30. * extra;
                let mut action = None;
                ui.list(self.items.len())
                    .h(height.min(self.items.len() as f32 * (row + 14. * extra)))
                    .row_height(row)
                    .show(|ui, i| {
                        let item = &self.items[i];
                        ui.key(&item.path, |ui| {
                            if let Some(choice) = item_row(ui, item, i) {
                                action = Some(choice);
                            }
                        });
                    });
                action
            })
            .flatten()
    }
}

fn item_row(ui: &mut Ui<'_>, item: &TrashItem, index: usize) -> Option<Action> {
    let name = item.path.file_name().unwrap_or_default().to_string_lossy();
    let original = item.original.as_ref().map_or_else(
        || "原位置未知，恢复时选择位置".into(),
        |path| path.display().to_string(),
    );
    let colors = Palette::get(ui);
    ui.column().fill().children(|ui| {
        ui.row().w_fill().h(1).bg(colors.line);
        ui.row()
            .w_fill()
            .h_fill()
            .pr(8)
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.column().w_fill().gap(3).children(|ui| {
                    let label = ui
                        .text(&name)
                        .aria_role(Role::Label)
                        .aria_label(&name)
                        .w_fill()
                        .font_medium()
                        .truncate()
                        .response();
                    tooltip(ui, &label, item.path.display());
                    let path = ui
                        .text(&original)
                        .w_fill()
                        .text_size(12)
                        .text_color(colors.muted)
                        .truncate()
                        .response();
                    tooltip(ui, &path, &original);
                });
                if ui
                    .button("恢复")
                    .aria_label(format!("恢复 {name}"))
                    .small()
                    .outline()
                    .clicked()
                {
                    return Some(Action::Restore(index));
                }
                let mut theme = ui.theme();
                theme.foreground = if theme.is_dark() {
                    theme.danger_hover
                } else {
                    theme.danger
                };
                ui.with_theme(theme, |ui| {
                    ui.button("永久删除")
                        .aria_label(format!("永久删除 {name}"))
                        .small()
                        .ghost()
                        .clicked()
                        .then_some(Action::Delete(index))
                })
            })
    })
}
