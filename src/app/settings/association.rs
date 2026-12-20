use cpui::Ui;
use fenlune::Edition;
use fenlune::integration::{Association, Status};

use crate::style::popup;

use super::{Panel, Target, divider, group, heading};

pub(super) const PROMPT: &str = "markdown-association";

fn read(edition: Edition) -> Result<Status, String> {
    Association::current(edition)?
        .status()
        .map_err(|err| err.to_string())
}

fn refresh_icons(edition: Edition) -> Result<(), String> {
    Association::current(edition)?
        .refresh_icons()
        .map_err(|err| err.to_string())
}

fn change(edition: Edition, expected: &Status) -> Result<(), String> {
    let app = Association::current(edition)?;
    if app.status().map_err(|err| err.to_string())? != *expected {
        return Err("打开方式已变化，请核对后重试。".into());
    }
    match expected {
        Status::Registered => app.unregister(),
        _ => app.register(),
    }
    .map_err(|err| err.to_string())
}

fn description(edition: Edition, state: &Result<Status, String>) -> (String, &'static str) {
    let subject = match edition {
        Edition::Installed => " Markdown 的右键菜单和打开方式",
        Edition::Portable => " .md 文件的打开方式",
    };
    match state {
        Ok(Status::Available) => (format!("将 Fenlune 加入{subject}。"), "登记打开方式…"),
        Ok(Status::Registered) => (format!("Fenlune 已加入{subject}。"), "取消登记…"),
        Ok(Status::Other(_)) => (
            "已登记其他位置的 Fenlune，可改用当前程序。".into(),
            "重新登记…",
        ),
        Ok(Status::Incomplete) => ("部分登记信息缺失，可重新登记。".into(), "修复登记…"),
        Err(err) => (format!("无法核对打开方式。{err}"), "重试"),
    }
}

impl Panel {
    pub(super) fn association_row(&mut self, ui: &mut Ui<'_>, edition: Option<Edition>) {
        heading(ui, "打开方式");
        let title = "Markdown 文件关联";
        let Some(edition) = edition else {
            group(ui, |ui| {
                self.setting(
                    ui,
                    Target::Association,
                    title,
                    "请先修复本机数据目录并重启。",
                    |_| {},
                );
            });
            return;
        };
        let state = self.association.get_or_insert_with(|| read(edition));
        let (hint, action) = description(edition, state);
        let registered = matches!(state, Ok(Status::Registered));
        let mut clicked = false;
        let mut refresh = false;
        group(ui, |ui| {
            self.default_row(ui, edition);
            divider(ui);
            self.setting(ui, Target::Association, title, &hint, |ui| {
                ui.row().items_center().gap(8).children(|ui| {
                    if registered {
                        refresh = ui.button("刷新图标").outline().clicked();
                    }
                    clicked = ui.button(action).outline().clicked();
                });
            });
        });
        if refresh {
            match refresh_icons(edition) {
                Ok(()) => {
                    ui.toast("已通知 Windows 刷新文档图标");
                }
                Err(err) => {
                    self.association = None;
                    ui.toast("无法刷新文档图标").description(err).warning();
                    ui.request_repaint();
                }
            }
        }
        if clicked {
            if self.association.as_ref().is_some_and(Result::is_err) {
                self.association = None;
                ui.request_repaint();
            } else {
                ui.open_dialog(PROMPT);
            }
        }
    }

    pub(super) fn association_prompt(&mut self, ui: &mut Ui<'_>, edition: Edition) {
        if !ui.is_dialog_open(PROMPT) {
            return;
        }
        let Some(Ok(state)) = &self.association else {
            ui.close_dialog(PROMPT);
            return;
        };
        let scope = match edition {
            Edition::Installed => " .md、.markdown、.mdown 的右键菜单和打开方式",
            Edition::Portable => " .md 的打开方式",
        };
        let (title, message, confirm) = match state {
            Status::Registered => (
                "取消 Markdown 文件关联？",
                format!("将 Fenlune 从{scope}中移除。不会删除文稿或更改其他程序的登记。"),
                "确认取消登记",
            ),
            Status::Other(old) => (
                "改用当前程序打开 Markdown？",
                format!(
                    "将 Fenlune 的打开方式改为当前程序。原位置为 {}。不会移动文稿或设置。",
                    old.display()
                ),
                "重新登记",
            ),
            _ => (
                "登记 Markdown 打开方式？",
                format!("将 Fenlune 添加到{scope}。默认应用由你在 Windows 中选择。"),
                "确认登记",
            ),
        };
        let height = (ui.window_size().1 - 184.).clamp(60., 280.);
        let decision = popup::dialog(ui, PROMPT, title)
            .children(|ui| {
                ui.scroll().w_fill().max_h(height).children(|ui| {
                    ui.text(&message);
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(false);
                    }
                    ui.button(confirm).primary().clicked().then_some(true)
                })
            })
            .flatten();
        if let Some(accepted) = decision {
            ui.close_dialog(PROMPT);
            if accepted {
                if let Err(err) = change(edition, state) {
                    ui.toast("文件关联未更改").description(err).warning();
                }
                self.association = None;
                self.default_app.refresh(ui);
                ui.request_repaint();
            }
        }
    }
}
