use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use cpui::Ui;

use crate::app::Fenlune;
use crate::file::trash::{DeleteMethod, SelectedFile, TrashSettings};
use crate::sidebar::FileAction;
use crate::style::Palette;
use crate::tabs::Tabs;

use super::{Choice, Flow};

const RENAME: &str = "rename-file";
const DELETE: &str = "delete-file";
const PENDING: &str = "deleting-file";

pub(crate) struct Rename {
    file: SelectedFile,
    name: String,
    error: Option<String>,
}

pub(crate) struct Deletion {
    pub(super) file: SelectedFile,
    settings: TrashSettings,
}

pub(crate) struct Pending {
    path: PathBuf,
    tab: Option<u64>,
    result: Receiver<Result<Option<PathBuf>, String>>,
}

impl Fenlune {
    pub(crate) fn file_action(&mut self, ui: &mut Ui<'_>, path: PathBuf, command: FileAction) {
        match command {
            FileAction::CopyPath => ui.copy_text(path.to_string_lossy()),
            FileAction::Reveal => self.show_in_explorer(ui, path),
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
                            file,
                            name,
                            error: None,
                        })
                    }
                    Err(err) => Flow::Notice(format!("无法重命名文件。\n{err}")),
                };
            }
            FileAction::Delete => {
                self.flow = match SelectedFile::read(path) {
                    Ok(file) => match delete_target(&self.tabs, &file) {
                        Ok(_) => Flow::Delete(Deletion {
                            file,
                            settings: self.tabs.trash.clone(),
                        }),
                        Err(message) => Flow::Notice(message),
                    },
                    Err(err) => Flow::Notice(format!("无法删除文件。\n{err}")),
                };
            }
        }
    }

    pub(super) fn file_prompt(&mut self, ui: &mut Ui<'_>) -> bool {
        let (key, choice) = match &mut self.flow {
            Flow::Rename(rename) => (RENAME, rename.prompt(ui)),
            Flow::Delete(deletion) => (DELETE, deletion.prompt(ui)),
            Flow::Deleting(_) => {
                self.poll_deletion(ui);
                return true;
            }
            _ => return false,
        };
        if ui.dialog_dismissed(key) || matches!(choice, Some(Choice::Cancel)) {
            ui.close_dialog(key);
            self.flow = Flow::Idle;
            self.tabs.current_mut().editor.activate();
            ui.request_repaint();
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
                    if deletion.settings.method == DeleteMethod::Permanent {
                        self.flow = Flow::Permanent(deletion);
                    } else {
                        self.start_deletion(ui, deletion);
                    }
                }
                _ => unreachable!(),
            }
            ui.request_repaint();
        }
        true
    }

    pub(super) fn start_deletion(&mut self, ui: &mut Ui<'_>, deletion: Deletion) {
        let tab = match delete_target(&self.tabs, &deletion.file) {
            Ok(tab) => tab,
            Err(message) => {
                self.flow = Flow::Notice(message);
                return;
            }
        };
        let path = deletion.file.path.clone();
        let (send, result) = mpsc::channel();
        let waker = ui.waker();
        // 系统外壳和跨盘移动可能较慢。等待实际结果期间保留原标签，禁止再次发起操作。
        self.flow = match thread::Builder::new()
            .name("fenlune-trash".into())
            .spawn(move || {
                let outcome = deletion.file.delete(&deletion.settings);
                if send.send(outcome).is_ok() {
                    waker.wake();
                }
            }) {
            Ok(_) => Flow::Deleting(Pending { path, tab, result }),
            Err(err) => Flow::Notice(format!("无法开始删除。\n{err}")),
        };
    }

    fn poll_deletion(&mut self, ui: &mut Ui<'_>) {
        let Flow::Deleting(task) = &self.flow else {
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
        self.flow = match outcome {
            Ok(moved) => {
                self.sidebar.deleted(&task.path, moved.as_deref());
                if let Some(id) = task.tab {
                    self.tabs.remove(id);
                }
                if let Some(path) = moved {
                    ui.toast("已移至 Fenlune 回收站")
                        .description(path.display());
                }
                Flow::Idle
            }
            Err(message) => Flow::Notice(message),
        };
        self.tabs.current_mut().editor.activate();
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
    fn prompt(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        if !ui.is_dialog_open(DELETE) {
            ui.open_dialog(DELETE);
        }
        // 大字模式下标题和操作行也会增高，只有中间的路径与选项可滚动。
        let extra = (ui.theme().text_scale - 1.).max(0.);
        let height = (ui.window_size().1 - 152. - 52. * extra).clamp(86., 320.);
        ui.dialog(DELETE)
            .title("删除文件")
            .children(|ui| {
                let muted = Palette::get(ui).muted;
                ui.scroll().w_fill().max_h(height).children(|ui| {
                    ui.column().w_fill().gap(5).children(|ui| {
                        ui.text(self.file.path.display()).text_size(13).w_fill();
                        for (method, label) in DeleteMethod::OPTIONS {
                            ui.radio(&mut self.settings.method, method, label);
                        }
                        let hint = match self.settings.method {
                            DeleteMethod::System => "可以从系统回收站还原。".to_owned(),
                            DeleteMethod::Fenlune => self.settings.directory.as_ref().map_or_else(
                                || "请先在设置中选择回收站目录。".into(),
                                |dir| format!("移入 {}", dir.display()),
                            ),
                            DeleteMethod::Permanent => {
                                "此操作无法撤销，下一步需再次确认。".to_owned()
                            }
                        };
                        ui.text(hint).text_size(13).text_color(muted).w_fill();
                    });
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Choice::Cancel);
                    }
                    let confirm = match self.settings.method {
                        DeleteMethod::Permanent => ui.button("永久删除…").danger(),
                        DeleteMethod::System => ui.button("移至系统回收站").primary(),
                        DeleteMethod::Fenlune => ui
                            .button("移至 Fenlune 回收站")
                            .primary()
                            .disabled(self.settings.directory.is_none()),
                    };
                    confirm.clicked().then_some(Choice::Accept)
                })
            })
            .flatten()
    }
}
