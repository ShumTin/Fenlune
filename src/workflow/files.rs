use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use cpui::Ui;

use crate::app::Fenlune;
use crate::file::trash::{DeleteMethod, SelectedFile, TrashSettings};
use crate::sidebar::{FILE_MENU, FileAction, SideAction};
use crate::style::{Icon, Palette, tooltip};
use crate::tabs::Tabs;

use super::{Choice, Flow};

pub(crate) use self::bin::{Restore, TrashDialog};

pub(crate) use self::conflict::Conflict;

mod bin;
mod conflict;

const RENAME: &str = "rename-file";
const DELETE: &str = "delete-file";
const PENDING: &str = "file-task";

pub(crate) struct Rename {
    after: ReturnTo,
    file: SelectedFile,
    name: String,
    error: Option<String>,
}

struct DeletionResult {
    path: PathBuf,
    tab: Option<u64>,
    moved: Option<PathBuf>,
    skip: Option<TrashSettings>,
    warning: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ReturnTo {
    Editor,
    Sidebar,
    Trash,
}

pub(crate) struct Deletion {
    file: SelectedFile,
    settings: TrashSettings,
    skip_confirmation: bool,
    after: ReturnTo,
}

enum FileResult {
    Inspected(Conflict),
    Listed(TrashDialog),
    Deleted(DeletionResult),
    Restored {
        from: PathBuf,
        to: PathBuf,
        warning: Option<String>,
    },
}

pub(crate) struct Pending {
    after: ReturnTo,
    result: Receiver<Result<FileResult, String>>,
}

impl Fenlune {
    pub(crate) fn file_action(
        &mut self,
        ui: &mut Ui<'_>,
        path: PathBuf,
        command: FileAction,
        after: ReturnTo,
    ) {
        match command {
            FileAction::CopyPath => ui.copy_text(path.to_string_lossy()),
            FileAction::Reveal => self.show_in_explorer(ui, path),
            FileAction::History => self.show_history(ui, path),
            FileAction::Forget => self.sidebar.forget(&path),
            FileAction::Rename => {
                self.flow = match SelectedFile::read(path) {
                    Ok(file) => {
                        let name = file
                            .path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        Flow::Rename(Rename {
                            after,
                            file,
                            name,
                            error: None,
                        })
                    }
                    Err(err) => Flow::Notice(format!("无法重命名文件。\n{err}")),
                };
            }
            FileAction::Delete => match SelectedFile::read(path) {
                Ok(file) => self.request_deletion(ui, file, self.tabs.trash.clone(), after),
                Err(err) => self.flow = Flow::Notice(format!("无法删除文件。\n{err}")),
            },
        }
    }

    fn request_deletion(
        &mut self,
        ui: &mut Ui<'_>,
        file: SelectedFile,
        settings: TrashSettings,
        after: ReturnTo,
    ) {
        if let Err(message) = delete_target(&self.tabs, &file) {
            self.flow = Flow::Notice(message);
            return;
        }
        let deletion = Deletion {
            file,
            settings,
            skip_confirmation: false,
            after,
        };
        if deletion.settings.requires_confirmation() {
            self.flow = Flow::Delete(deletion);
        } else {
            self.start_deletion(ui, deletion);
        }
    }

    fn sidebar_menu(&mut self, ui: &mut Ui<'_>) {
        let Flow::SidebarMenu(entry) = &self.flow else {
            return;
        };
        let choice = self.sidebar.menu_prompt(ui, entry);
        if ui.is_dialog_open(FILE_MENU) {
            return;
        }
        self.flow = Flow::Idle;
        match choice {
            Some(SideAction::File(path, command)) => {
                self.file_action(ui, path, command, ReturnTo::Sidebar)
            }
            Some(action) => self.sidebar_action(ui, action),
            None => {}
        }
        ui.request_repaint();
    }

    pub(super) fn file_prompt(&mut self, ui: &mut Ui<'_>) -> bool {
        let (key, choice, after) = match &mut self.flow {
            Flow::SidebarMenu(_) => {
                self.sidebar_menu(ui);
                return true;
            }
            Flow::Rename(rename) => (RENAME, rename.prompt(ui), rename.after),
            Flow::Delete(deletion) => (DELETE, deletion.prompt(ui), deletion.after),
            Flow::Conflict(_) => {
                self.conflict_prompt(ui);
                return true;
            }
            Flow::Trash(_) => {
                self.trash_prompt(ui);
                return true;
            }
            Flow::FileTask(_) => {
                self.poll_file_task(ui);
                return true;
            }
            _ => return false,
        };
        if ui.dialog_dismissed(key) || matches!(choice, Some(Choice::Cancel)) {
            ui.close_dialog(key);
            self.finish_file_task(ui, after);
        } else if matches!(choice, Some(Choice::Accept)) {
            match std::mem::take(&mut self.flow) {
                Flow::Rename(mut rename) => {
                    match self.tabs.rename_file(&mut rename.file, &rename.name) {
                        Ok(to) => {
                            self.sidebar.renamed(&rename.file.path, &to);
                            self.tabs.current_mut().editor.activate();
                            ui.close_dialog(RENAME);
                        }
                        Err(err) => {
                            rename.error = Some(err.to_string());
                            self.flow = Flow::Rename(rename);
                        }
                    }
                }
                Flow::Delete(deletion) => {
                    ui.close_dialog(DELETE);
                    self.start_deletion(ui, deletion);
                }
                _ => unreachable!(),
            }
            ui.request_repaint();
        }
        true
    }

    fn start_deletion(&mut self, ui: &mut Ui<'_>, deletion: Deletion) {
        if deletion.settings.directory != self.tabs.trash.directory
            && (deletion.after == ReturnTo::Trash
                || deletion.settings.method == DeleteMethod::Fenlune)
        {
            self.flow = Flow::Notice("回收站目录已更改，已停止删除。".into());
            return;
        }
        let tab = match delete_target(&self.tabs, &deletion.file) {
            Ok(tab) => tab,
            Err(message) => {
                self.flow = Flow::Notice(message);
                return;
            }
        };
        self.run_file_task(ui, deletion.after, move || deletion.execute(tab));
    }

    fn run_file_task(
        &mut self,
        ui: &mut Ui<'_>,
        after: ReturnTo,
        work: impl FnOnce() -> Result<FileResult, String> + Send + 'static,
    ) {
        let (send, result) = mpsc::channel();
        let waker = ui.waker();
        // 系统外壳、目录扫描和跨盘移动可能较慢，收到结果后才更新标签和文件列表。
        self.flow = match thread::Builder::new()
            .name("fenlune-file".into())
            .spawn(move || {
                if send.send(work()).is_ok() {
                    waker.wake();
                }
            }) {
            Ok(_) => Flow::FileTask(Pending { after, result }),
            Err(err) => Flow::Notice(format!("无法开始文件操作。\n{err}")),
        };
        ui.request_repaint();
    }

    fn poll_file_task(&mut self, ui: &mut Ui<'_>) {
        let Flow::FileTask(task) = &self.flow else {
            return;
        };
        let outcome = match task.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("操作意外中断，请检查文件位置。".into()),
            Err(TryRecvError::Empty) => {
                if !ui.is_dialog_open(PENDING) {
                    ui.open_dialog(PENDING);
                }
                ui.dialog(PENDING).title("正在处理文件").children(|ui| {
                    ui.text("请稍候…");
                });
                return;
            }
        };
        ui.close_dialog(PENDING);
        ui.request_repaint();
        let after = task.after;
        match outcome {
            Ok(FileResult::Inspected(conflict)) => {
                self.flow = Flow::Conflict(conflict);
                return;
            }
            Ok(FileResult::Listed(dialog)) => {
                self.flow = Flow::Trash(dialog);
                return;
            }
            Ok(FileResult::Deleted(result)) => {
                self.sidebar.deleted(&result.path, result.moved.as_deref());
                if let Some(id) = result.tab {
                    self.tabs.remove(id);
                }
                if result.skip.as_ref() == Some(&self.tabs.trash) {
                    self.skip_trash_confirmation(ui);
                }
                if let Some(warning) = result.warning {
                    ui.toast(warning).warning();
                } else if let Some(path) = result.moved {
                    ui.toast("已移至 Fenlune 回收站")
                        .description(path.display());
                }
            }
            Ok(FileResult::Restored { from, to, warning }) => {
                self.sidebar.renamed(&from, &to);
                self.sidebar.opened(&to);
                if let Some(warning) = warning {
                    ui.toast(warning).description(to.display()).warning();
                } else {
                    ui.toast("已恢复文件").description(to.display());
                }
            }
            Err(message) => {
                self.flow = Flow::Notice(message);
                return;
            }
        }
        self.finish_file_task(ui, after);
    }

    fn finish_file_task(&mut self, ui: &mut Ui<'_>, after: ReturnTo) {
        match after {
            ReturnTo::Editor => {
                self.flow = Flow::Idle;
                self.tabs.current_mut().editor.activate();
            }
            // 键盘菜单沿用弹窗原有的焦点恢复，保留文件行与窄窗浮动侧栏。
            ReturnTo::Sidebar => self.flow = Flow::Idle,
            ReturnTo::Trash => self.open_trash(ui),
        }
        ui.request_repaint();
    }
}

fn delete_target(tabs: &Tabs, file: &SelectedFile) -> Result<Option<u64>, String> {
    let tab = tabs
        .selected_tab(file)
        .map_err(|_| "原文件已更改或正在通过其他路径编辑，已停止删除。")?;
    if let Some(tab) = tab {
        if tab.document.dirty() {
            return Err(format!(
                "《{}》有未保存的更改。请先保存或另存为，再删除文件。",
                tab.name()
            ));
        }
        return Ok(Some(tab.id));
    }
    Ok(None)
}

impl Rename {
    fn prompt(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        let opening = !ui.is_dialog_open(RENAME);
        if opening {
            ui.open_dialog(RENAME);
        }
        let extra = (ui.theme().text_scale - 1.).max(0.);
        let height = (ui.window_size().1 - 208. - 70. * extra).clamp(42., 155.);
        ui.dialog(RENAME)
            .title("重命名文件")
            .children(|ui| {
                let muted = Palette::get(ui).muted;
                ui.scroll().w_fill().max_h(height).children(|ui| {
                    if let Some(error) = &self.error {
                        ui.text(error).text_size(13).w_fill();
                    } else {
                        ui.text(self.file.path.display())
                            .text_size(13)
                            .text_color(muted)
                            .w_fill();
                    }
                });
                let name = ui
                    .text_input(&mut self.name)
                    .aria_label("新文件名")
                    .w_fill()
                    .response();
                if opening {
                    ui.focus(&name);
                    ui.select_text(&name, 0..self.name.len());
                }
                if name.changed() {
                    self.error = None;
                }
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Choice::Cancel);
                    }
                    let valid = !self.name.trim().is_empty() && ui.input().preedit.is_empty();
                    let clicked = ui.button("重命名").primary().disabled(!valid).clicked();
                    (valid && (clicked || name.submitted())).then_some(Choice::Accept)
                })
            })
            .flatten()
    }
}

impl Deletion {
    fn execute(self, tab: Option<u64>) -> Result<FileResult, String> {
        let moved = self.file.delete(&self.settings)?;
        let path = self.file.path;
        let warning = if let Some(stored) = &moved {
            self.settings.remember(stored, &path).err().map(|_| {
                self.settings
                    .index_warning("已移入回收站，原位置记录失败，恢复时请选择位置。")
            })
        } else if self
            .settings
            .directory
            .as_deref()
            .is_some_and(|dir| path.parent() == Some(dir))
        {
            self.settings.forget(&path).err().map(|_| {
                self.settings
                    .index_warning("文件已移出 Fenlune 回收站，未能清除原位置记录。")
            })
        } else {
            None
        };
        Ok(FileResult::Deleted(DeletionResult {
            path,
            tab,
            moved,
            skip: self.skip_confirmation.then_some(self.settings),
            warning,
        }))
    }

    fn prompt(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        if !ui.is_dialog_open(DELETE) {
            ui.open_dialog(DELETE);
        }
        let permanent = self.settings.method == DeleteMethod::Permanent;
        let title = if permanent {
            "永久删除文件"
        } else {
            "删除文件"
        };
        let name = self
            .file
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let extra = (ui.theme().text_scale - 1.).max(0.);
        let height = (ui.window_size().1 - 152. - 52. * extra).clamp(65., 280.);
        ui.dialog(DELETE)
            .title(title)
            .children(|ui| {
                if close_button(ui, "关闭删除确认") {
                    return Some(Choice::Cancel);
                }
                ui.scroll().w_fill().max_h(height).children(|ui| {
                    ui.column().w_fill().gap(10).children(|ui| {
                        let question = ui
                            .text(format!("确定要删除“{name}”吗？"))
                            .w_fill()
                            .response();
                        tooltip(ui, &question, self.file.path.display());
                        match self.settings.method {
                            DeleteMethod::System => {
                                ui.text("文件将移至系统回收站。").w_fill();
                            }
                            DeleteMethod::Fenlune => {
                                let hint =
                                    ui.text("文件将移至 Fenlune 回收站。").w_fill().response();
                                if let Some(dir) = &self.settings.directory {
                                    tooltip(ui, &hint, dir.display());
                                }
                            }
                            DeleteMethod::Permanent => {
                                ui.text("文件将被永久删除，此操作无法撤销。").w_fill();
                                ui.text(self.file.path.display())
                                    .text_size(13)
                                    .muted()
                                    .w_fill();
                            }
                        }
                    });
                });
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    if !permanent {
                        ui.checkbox(&mut self.skip_confirmation, "不再询问");
                    }
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Choice::Cancel);
                    }
                    let label = if permanent {
                        "确认永久删除"
                    } else {
                        "删除"
                    };
                    ui.button(label)
                        .danger()
                        .clicked()
                        .then_some(Choice::Accept)
                })
            })
            .flatten()
    }
}

pub(super) fn close_button(ui: &mut Ui<'_>, label: &'static str) -> bool {
    Icon::X
        .small_button(ui, label)
        .absolute()
        .right(10)
        .top(10)
        .clicked()
}
