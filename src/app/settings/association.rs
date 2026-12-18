use cpui::Ui;
use fenlune::Edition;
use fenlune::integration::{Association, Status};

use crate::workflow::Reveal;

use super::{Panel, Target, group};

pub(super) const PROMPT: &str = "markdown-association";

fn read(edition: Edition) -> Result<Status, String> {
    Association::current(edition)?
        .status()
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
    let name = edition.label();
    match state {
        Ok(Status::Available) => (
            format!("将{name}加入 .md 的打开方式。默认应用由你在 Windows 中选择。"),
            "登记打开方式…",
        ),
        Ok(Status::Registered) => (
            format!(
                "{name}已登记。要双击打开 .md 并显示文档图标，请在 Windows 中将它设为默认应用。"
            ),
            "取消登记…",
        ),
        Ok(Status::Other(_)) => (
            format!("{name}登记在其他位置。移动程序后可重新登记。"),
            "重新登记…",
        ),
        Ok(Status::Incomplete) => ("部分登记信息缺失，可重新登记此版本。".into(), "修复登记…"),
        Err(err) => (format!("无法核对 .md 打开方式。{err}"), "重试"),
    }
}

impl Panel {
    pub(super) fn association_row(&mut self, ui: &mut Ui<'_>, edition: Option<Edition>) {
        ui.row().h(18);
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
        let opening = self.opening.is_some();
        let mut defaults = false;
        let mut clicked = false;
        group(ui, |ui| {
            self.setting(ui, Target::Association, title, &hint, |ui| {
                let narrow = ui.available_width() < 205. * ui.theme().text_scale;
                ui.row()
                    .gap(7)
                    .when(narrow, |row| row.flex_col().items_start())
                    .children(|ui| {
                        if registered {
                            defaults = ui.button("默认应用…").outline().disabled(opening).clicked();
                        }
                        clicked = ui.button(action).outline().clicked();
                    });
            });
        });
        if defaults {
            match Reveal::defaults(ui.waker(), edition) {
                Ok(task) => self.opening = Some(task),
                Err(message) => {
                    ui.toast(message).warning();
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
        let name = edition.label();
        let (title, message, confirm) = match state {
            Status::Registered => (
                "取消 Markdown 文件关联？",
                format!(
                    "将{name}从当前用户的 .md 打开方式中移除。不会删除文稿或更改其他程序的登记。"
                ),
                "确认取消登记",
            ),
            Status::Other(old) => (
                "改用当前程序打开 Markdown？",
                format!(
                    "将{name}的打开方式改为当前程序。原位置为 {}。不会移动文稿或设置。",
                    old.display()
                ),
                "重新登记",
            ),
            _ => (
                "登记 Markdown 打开方式？",
                format!(
                    "将{name}添加到当前用户的 .md 打开方式。登记后可在 Windows 中选择默认应用。"
                ),
                "确认登记",
            ),
        };
        let height = (ui.window_size().1 - 184.).clamp(60., 280.);
        let decision = ui
            .dialog(PROMPT)
            .title(title)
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
                ui.request_repaint();
            }
        }
    }
}
