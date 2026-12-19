use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use cpui::Ui;
use fenlune::Edition;
use fenlune::integration::update::{self, Ready};

use super::{Panel, Preferences, Target, divider, group, store, write_warning};

#[derive(Default)]
pub(super) struct Updates {
    pub(super) automatic: bool,
    start_at: Option<Duration>,
    state: State,
    first_frame: bool,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Running(Task),
    Current,
    Failed(String),
    Available(String),
    Staged(Ready),
}

enum Checked {
    Current,
    Available(String),
    Downloaded(Ready),
}

struct Task {
    receiver: Receiver<io::Result<Checked>>,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Task {
    fn start(
        ui: &Ui<'_>,
        work: impl FnOnce(&AtomicBool, &AtomicUsize) -> io::Result<Checked> + Send + 'static,
    ) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicUsize::new(0));
        let task = Self {
            receiver,
            cancel: cancel.clone(),
            progress: progress.clone(),
        };
        let waker = ui.waker();
        thread::Builder::new()
            .name("fenlune-update".into())
            .spawn(move || {
                let _ = sender.send(work(&cancel, &progress));
                waker.wake();
            })?;
        Ok(task)
    }
}

impl Updates {
    fn start(&mut self, ui: &mut Ui<'_>, root: &Path, edition: Edition) {
        self.start_at = None;
        let root = root.to_owned();
        let automatic = self.automatic;
        self.state = match Task::start(ui, move |cancel, progress| {
            let Some(release) = update::check(cancel)? else {
                return Ok(Checked::Current);
            };
            if !automatic {
                return Ok(Checked::Available(release.version));
            }
            let ready = release.stage(&root, edition, cancel, |done, total| {
                // 零表示正在查询，下载百分比从一开始编码。
                progress.store(1 + done * 100 / total, Ordering::Relaxed);
            })?;
            Ok(Checked::Downloaded(ready))
        }) {
            Ok(task) => State::Running(task),
            Err(err) => State::Failed(format!("无法启动更新检查。{err}")),
        };
        ui.request_repaint();
    }

    fn poll(&mut self, ui: &mut Ui<'_>) {
        let State::Running(task) = &self.state else {
            return;
        };
        self.state = match task.receiver.try_recv() {
            Ok(Ok(Checked::Downloaded(ready))) => {
                ui.toast(format!("已下载并校验 {}", ready.version))
                    .description("关闭此版本的所有窗口后自动安装，下次启动生效。");
                State::Staged(ready)
            }
            Ok(Ok(Checked::Current)) => State::Current,
            Ok(Ok(Checked::Available(version))) => State::Available(version),
            Ok(Err(error)) => State::Failed(error.to_string()),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => State::Failed("更新检查意外中止。".into()),
        };
        ui.request_repaint();
    }

    fn description(&self) -> (String, &'static str) {
        match &self.state {
            State::Idle => ("仅检查 GitHub 上的稳定版。".into(), "检查更新"),
            State::Running(task) => {
                let progress = task.progress.load(Ordering::Relaxed);
                if progress == 0 {
                    ("正在检查更新…".into(), "取消检查")
                } else {
                    (
                        format!("正在下载并校验更新 · {}%", progress - 1),
                        "取消下载",
                    )
                }
            }
            State::Current => ("暂无可用的稳定版更新。".into(), "检查更新"),
            State::Failed(reason) => (reason.clone(), "重试"),
            State::Available(version) => (
                format!("发现稳定版 {version}，可在 GitHub 下载。"),
                "查看发布页",
            ),
            State::Staged(ready) => (
                format!("{} 已就绪，关闭此版本的所有窗口后安装。", ready.version),
                "取消本次更新",
            ),
        }
    }
}

impl Preferences {
    pub(in super::super) fn enable_updates(&mut self) {
        self.panel.updates.first_frame = self.root.is_some();
    }

    pub(in super::super) fn poll_update(&mut self, ui: &mut Ui<'_>, edition: Edition) {
        let updates = &mut self.panel.updates;
        if std::mem::take(&mut updates.first_frame) {
            ui.request_repaint_after(Duration::from_millis(200));
            updates.start_at = Some(ui.elapsed() + Duration::from_millis(200));
            return;
        }
        if let Some(due) = updates.start_at
            && let Some(dir) = self.root.as_deref()
        {
            if ui.elapsed() < due {
                ui.request_repaint_after(due - ui.elapsed());
            } else {
                updates.start_at = None;
                if let Some(message) = update::take_result(dir) {
                    ui.toast(message);
                }
                if updates.automatic {
                    updates.start(ui, dir, edition);
                }
            }
        }
        updates.poll(ui);
    }

    pub(in super::super) fn install_on_exit(&mut self) -> Result<(), String> {
        let updates = &mut self.panel.updates;
        let State::Staged(ready) = std::mem::take(&mut updates.state) else {
            return Ok(());
        };
        ready.install_on_exit().map_err(|err| {
            let message = format!("请重新检查更新。{err}");
            updates.state = State::Failed(message.clone());
            message
        })
    }
}

impl Panel {
    pub(super) fn update_rows(&mut self, ui: &mut Ui<'_>, data: Option<(&Path, Edition)>) {
        let title = "自动更新";
        let Some((root, edition)) = data else {
            group(ui, |ui| {
                self.setting(
                    ui,
                    Target::CheckUpdate,
                    "版本更新",
                    "请先修复本机数据目录并重启。",
                    |_| {},
                );
                divider(ui);
                self.setting(
                    ui,
                    Target::Update,
                    title,
                    "数据目录不可用，已暂停自动更新。",
                    |_| {},
                );
            });
            return;
        };
        self.updates.poll(ui);
        if matches!(self.updates.state, State::Running(_)) {
            ui.request_repaint_after(Duration::from_millis(180));
        }
        let mut enabled = self.updates.automatic;
        let (detail, action) = self.updates.description();
        let hint = if enabled {
            "后台下载稳定版，退出后安装，下次启动生效。"
        } else {
            "仅在手动检查时连接 GitHub，不自动下载。"
        };
        let busy = matches!(self.updates.state, State::Available(_)) && self.opening.is_some();
        let mut clicked = false;
        group(ui, |ui| {
            self.setting(ui, Target::CheckUpdate, "版本更新", &detail, |ui| {
                clicked = ui.button(action).primary().disabled(busy).clicked();
            });
            divider(ui);
            self.setting(ui, Target::Update, title, hint, |ui| {
                ui.switch(&mut enabled, "").aria_label(title);
            });
        });
        if enabled != self.updates.automatic {
            if let Err(err) = store::save_update(root, enabled) {
                write_warning(
                    ui,
                    "自动更新设置未保存，已保留原值",
                    &root.join(super::config::NAME),
                    err,
                );
                return;
            }
            self.updates.automatic = enabled;
            if !enabled {
                self.updates.state = State::Idle;
                self.updates.start_at = None;
            } else {
                self.updates.start(ui, root, edition);
            }
            ui.request_repaint();
        } else if clicked {
            match self.updates.state {
                State::Staged(_) | State::Running(_) => self.updates.state = State::Idle,
                State::Available(_) => self.open_link(ui, update::releases_page()),
                _ => self.updates.start(ui, root, edition),
            }
            ui.request_repaint();
        }
    }
}
