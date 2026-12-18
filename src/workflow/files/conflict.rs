use std::io;
use std::path::{Path, PathBuf};

use cpui::Ui;

use crate::app::Fenlune;
use crate::file::{Format, Snapshot};
use crate::style::tooltip;
use crate::workflow::{Picker, Save};

use super::{FileResult, Flow, ReturnTo};

const CONFLICT: &str = "save-conflict";

pub(crate) struct Conflict {
    path: PathBuf,
    task: Save,
    disk: Option<Result<(String, Format), String>>,
}

enum Action {
    Inspect,
    Back,
    Cancel,
    SaveAs,
}

impl Conflict {
    pub(crate) fn new(path: PathBuf, task: Save) -> Self {
        Self {
            path,
            task,
            disk: None,
        }
    }

    fn show(&mut self, ui: &mut Ui<'_>) -> Option<Action> {
        if !ui.is_dialog_open(CONFLICT) {
            ui.open_dialog(CONFLICT);
        }
        let title = if self.disk.is_some() {
            "磁盘内容（只读）"
        } else {
            "已停止覆盖"
        };
        let extra = (ui.theme().text_scale - 1.).max(0.);
        let inspect = if ui.window_size().0 < 490. && extra > 0.6 {
            "查看磁盘"
        } else {
            "查看磁盘内容"
        };
        let height = (ui.window_size().1 - 204. - 54. * extra).clamp(48., 440.);
        ui.dialog(CONFLICT)
            .title(title)
            .children(|ui| {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    let name = self.path.file_name().unwrap_or_default().to_string_lossy();
                    let label = ui.text(name).w_fill().truncate().response();
                    tooltip(ui, &label, self.path.display());
                    if let Some(Ok((_, format))) = &self.disk {
                        ui.text(format!("{} · {}", format.encoding(), format.line_ending()))
                            .text_size(12)
                            .muted();
                    }
                });
                match &mut self.disk {
                    Some(Ok((source, _))) => {
                        // 始终按纯文本显示，不解析文稿中的链接或请求图片。
                        ui.textarea(source)
                            .h(height)
                            .placeholder("文件为空")
                            .read_only()
                            .aria_label("磁盘上的文稿");
                    }
                    other => {
                        let message = match other {
                            Some(Err(reason)) => reason.as_str(),
                            _ if height < 72. && extra > 0.5 => "文件有变动，当前稿已保留。",
                            _ => "文件已被修改、移动或删除。取消后可继续编辑当前稿。",
                        };
                        ui.scroll().w_fill().max_h(height).children(|ui| {
                            ui.text(message).w_fill();
                        });
                    }
                }
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    if self.disk.is_some() {
                        if ui.button("返回").outline().clicked() {
                            return Some(Action::Back);
                        }
                    } else if ui
                        .button(inspect)
                        .ghost()
                        .aria_label("查看磁盘内容")
                        .clicked()
                    {
                        return Some(Action::Inspect);
                    }
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Action::Cancel);
                    }
                    ui.button("另存为…")
                        .primary()
                        .clicked()
                        .then_some(Action::SaveAs)
                })
            })
            .flatten()
    }
}

fn read_disk(path: &Path) -> Result<(String, Format), String> {
    let snapshot = Snapshot::read(path).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            "原文件已移动或删除，无法查看。当前稿仍可另存为新文件。".to_owned()
        } else {
            format!("无法读取磁盘文件。\n{err}")
        }
    })?;
    snapshot
        .decode()
        .map_err(|_| "磁盘文件不是有效的 UTF-8 文本，当前稿已保留。".to_owned())
}

impl Fenlune {
    pub(super) fn conflict_prompt(&mut self, ui: &mut Ui<'_>) {
        let Flow::Conflict(conflict) = &mut self.flow else {
            return;
        };
        let action = conflict.show(ui);
        if ui.dialog_dismissed(CONFLICT) || matches!(action, Some(Action::Cancel)) {
            ui.close_dialog(CONFLICT);
            self.finish_file_task(ui, ReturnTo::Editor);
            return;
        }
        match action {
            Some(Action::Inspect) => {
                ui.close_dialog(CONFLICT);
                let mut request = Conflict::new(conflict.path.clone(), conflict.task);
                self.run_file_task(ui, ReturnTo::Editor, move || {
                    // 快照只用于本次查看，不更新编辑器或下一次保存使用的磁盘基线。
                    request.disk = Some(read_disk(&request.path));
                    Ok(FileResult::Inspected(request))
                });
            }
            Some(Action::Back) => {
                conflict.disk = None;
                ui.request_repaint();
            }
            Some(Action::SaveAs) => {
                let task = conflict.task;
                ui.close_dialog(CONFLICT);
                self.flow = Flow::Idle;
                self.pick(ui, Picker::Save(task));
            }
            _ => {}
        }
    }
}
