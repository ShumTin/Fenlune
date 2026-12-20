use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use cpui::Ui;
use fenlune::Edition;
use fenlune::integration::Association;

use crate::app::Fenlune;
use crate::style::{Icon, Palette};
use crate::workflow::Reveal;

use super::{Panel, Preferences, Target, config, write_warning};

#[cfg(test)]
mod tests;

const WAIT: Duration = Duration::from_millis(350);
const DISPLAY: Duration = Duration::from_secs(10);
const MESSAGE: &str = "Fenlune 还不是 .md 文件的默认应用";

#[derive(Default)]
pub(super) struct DefaultApp {
    pub(super) muted: bool,
    check: Check,
    prompt: Prompt,
    pub(super) visiting: bool,
}

#[derive(Default)]
enum Check {
    #[default]
    Idle,
    Reading(Receiver<io::Result<bool>>),
    Current,
    Other,
    Failed,
}

#[derive(Default)]
enum Prompt {
    #[default]
    Off,
    Start,
    Delay(Duration),
    Waiting,
    Showing(Duration),
}

enum Choice {
    Set,
    Mute,
}

impl DefaultApp {
    pub(super) fn refresh(&mut self, ui: &Ui<'_>) {
        let (sender, receiver) = mpsc::channel();
        let waker = ui.waker();
        self.check = match thread::Builder::new()
            .name("fenlune-default".into())
            .spawn(move || {
                if sender.send(Association::is_markdown_default()).is_ok() {
                    waker.wake();
                }
            }) {
            Ok(_) => Check::Reading(receiver),
            Err(_) => Check::Failed,
        };
    }

    fn poll(&mut self) {
        if let Check::Reading(receiver) = &self.check {
            self.check = match receiver.try_recv() {
                Ok(Ok(true)) => Check::Current,
                Ok(Ok(false)) => Check::Other,
                Err(TryRecvError::Empty) => return,
                _ => Check::Failed,
            };
        }
    }

    fn reminder(&mut self, ui: &mut Ui<'_>) -> Option<Choice> {
        if self.muted {
            self.prompt = Prompt::Off;
        }
        let now = ui.elapsed();
        match self.prompt {
            Prompt::Off => return None,
            Prompt::Start => {
                // 首帧只安排一次唤醒，不在启动路径访问系统文件关联。
                self.prompt = Prompt::Delay(now + WAIT);
                ui.request_repaint_after(WAIT);
                return None;
            }
            Prompt::Delay(until) if now < until => {
                ui.request_repaint_after(until - now);
                return None;
            }
            Prompt::Delay(_) => {
                self.refresh(ui);
                self.prompt = Prompt::Waiting;
            }
            _ => {}
        }
        self.poll();
        match self.check {
            Check::Reading(_) => return None,
            Check::Other => {}
            _ => {
                self.prompt = Prompt::Off;
                return None;
            }
        }
        if matches!(self.prompt, Prompt::Waiting) {
            self.prompt = Prompt::Showing(now + DISPLAY);
        }
        let Prompt::Showing(until) = &mut self.prompt else {
            return None;
        };
        // 切换焦点时保留按钮，避免窗口激活过程中丢失点击或辅助功能请求。
        let (choice, active) = toast(ui);
        if active && ui.window_focused() {
            *until = now + DISPLAY;
        }
        if choice.is_some() || now >= *until {
            self.prompt = Prompt::Off;
            ui.request_repaint();
        } else {
            ui.request_repaint_after(*until - now);
        }
        choice
    }
}

impl Fenlune {
    pub(crate) fn enable_default_prompt(mut self) -> Self {
        if self.preferences.root.is_some() && self.config_warning.is_none() {
            self.preferences.panel.default_app.prompt = Prompt::Start;
        }
        self
    }

    pub(in super::super) fn default_reminder(&mut self, ui: &mut Ui<'_>) {
        if self.blocked() || self.floating || self.reveal.is_some() {
            return;
        }
        match self.preferences.panel.default_app.reminder(ui) {
            Some(Choice::Mute) => self.preferences.save_default_reminder(ui, true),
            Some(Choice::Set) => match Reveal::defaults(ui.waker(), self.edition) {
                Ok(task) => self.reveal = Some(task),
                Err(message) => {
                    ui.toast(message).warning();
                }
            },
            None => {}
        }
    }
}

impl Preferences {
    pub(super) fn save_default_reminder(&mut self, ui: &mut Ui<'_>, muted: bool) {
        if muted == self.panel.default_app.muted {
            return;
        }
        if let Some(root) = self.root.as_deref()
            && let Err(error) = config::update(root, |data| data.hide_default_prompt = muted)
        {
            write_warning(ui, "启动提醒设置未保存", &root.join(config::NAME), error);
            return;
        }
        self.panel.default_app.muted = muted;
        ui.request_repaint();
    }
}

impl Panel {
    pub(super) fn default_row(&mut self, ui: &mut Ui<'_>, edition: Edition) {
        let state = &mut self.default_app;
        // 窗口从 Windows 设置重新获得焦点时再查询一次，不定时轮询。
        if ui.window_focused() && !state.visiting {
            state.refresh(ui);
        }
        state.visiting = ui.window_focused();
        state.poll();
        let (status, action) = match state.check {
            Check::Current => ("已设为默认", None),
            Check::Other => ("未设为默认", Some("设为默认")),
            Check::Failed => ("无法读取", Some("重新检查")),
            _ => ("正在检查…", None),
        };
        let mut clicked = false;
        let opening = self.opening.is_some();
        self.setting(
            ui,
            Target::DefaultApp,
            "默认应用",
            "双击 .md 文件时使用 Fenlune。",
            |ui| {
                // 结果返回时只更新控件内容，避免换行把下方正在点击的选项移走。
                let height = ui.theme().control_height;
                ui.row().h(height).items_center().gap(10).children(|ui| {
                    ui.text(status).muted();
                    if let Some(label) = action {
                        clicked = ui.button(label).outline().disabled(opening).clicked();
                    }
                });
            },
        );
        if clicked {
            if matches!(self.default_app.check, Check::Failed) {
                self.default_app.refresh(ui);
            } else {
                self.default_app.prompt = Prompt::Off;
                match Reveal::defaults(ui.waker(), edition) {
                    Ok(task) => self.opening = Some(task),
                    Err(message) => {
                        ui.toast(message).warning();
                    }
                }
            }
        }
    }
}

// CPUI 的内置提示只支持一个操作。此处保留两个独立按钮，不抢占输入焦点。
fn toast(ui: &mut Ui<'_>) -> (Option<Choice>, bool) {
    let theme = ui.theme();
    let colors = Palette::get(ui);
    let width = (334. * theme.text_scale.max(1.)).min(ui.window_size().0 - 32.);
    let mut choice = None;
    let (focused, card) = ui
        .column()
        .absolute()
        .right(16)
        .bottom(38)
        .w(width)
        .p(15)
        .gap(13)
        .rounded(10)
        .bg(theme.surface)
        .bordered()
        .shadow_lg()
        .children_with_response(|ui| {
            ui.row().w_fill().items_center().gap(9).children(|ui| {
                Icon::INFO.show(ui, colors.muted);
                ui.text(MESSAGE).font_medium().w_fill();
            });
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.spacer();
                let mute = ui.button("不再询问").ghost().response();
                let set = ui.button("设为默认").primary().response();
                if mute.clicked() {
                    choice = Some(Choice::Mute);
                } else if set.clicked() {
                    choice = Some(Choice::Set);
                }
                mute.focused() || set.focused()
            })
        });
    let hover = ui
        .pointer()
        .is_some_and(|(x, y)| card.rect().contains(x, y));
    (choice, focused || hover)
}
