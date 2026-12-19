use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::Duration;

use cpui::{Font, Theme, Ui};

use crate::app::Fenlune;
use crate::file::FileError;
use crate::style::{Icon, Palette, tooltip};
use crate::workflow::Flow;

use super::compare::{Comparison, Report, Request};
use super::policy::Entry;
use super::worker::Job;
use super::{Settings, Versions, preview};

const SHEET: &str = "document-history";

pub(crate) struct Browser {
    path: PathBuf,
    target: PathBuf,
    current: Option<Arc<str>>,
    pending: Option<Receiver<Result<Report, FileError>>>,
    dates: Vec<(Entry, String)>,
    selected: Option<Entry>,
    preview: Option<Comparison>,
    error: Option<String>,
    copied_until: Option<Duration>,
}

enum Action {
    Close,
    Select(Entry),
    Restore,
}

struct Sheet {
    visible: bool,
    action: Option<Action>,
}

impl Fenlune {
    pub(crate) fn show_current_history(&mut self, ui: &mut Ui<'_>) {
        if let Some(path) = self.tabs.current().document.path.clone() {
            self.show_history(ui, path);
        } else {
            self.flow = Flow::Notice("首次保存后才能记录历史版本".into());
        }
    }

    pub(crate) fn show_history(&mut self, ui: &mut Ui<'_>, path: PathBuf) {
        let tab = self.tabs.owner(&path).and_then(|id| self.tabs.get(id));
        let target = tab
            .and_then(|t| t.document.target())
            .unwrap_or(&path)
            .to_owned();
        let current = tab.map(|t| Arc::from(t.document.source.as_str()));
        let mut browser = Browser {
            path,
            target,
            current,
            pending: None,
            dates: Vec::new(),
            selected: None,
            preview: None,
            error: None,
            copied_until: None,
        };
        browser.load(ui, &mut self.versions);
        self.flow = Flow::History(Box::new(browser));
        ui.open_dialog(SHEET);
        ui.request_repaint();
    }

    pub(crate) fn history_prompt(&mut self, ui: &mut Ui<'_>) -> bool {
        let settings = self.versions.settings;
        let Flow::History(browser) = &mut self.flow else {
            // CPUI 会让已关闭的侧窗失去交互。只保留滑出所需的内容，不再读取快照或处理操作。
            if let Some(mut closing) = self.versions.closing.take()
                && matches!(self.flow, Flow::Idle)
                && closing.show(ui, settings).visible
            {
                self.versions.closing = Some(closing);
            }
            return false;
        };
        self.versions.closing = None;
        browser.poll();
        let action = browser.show(ui, settings).action;
        if !ui.dialog_dismissed(SHEET) {
            match action {
                None => return true,
                Some(Action::Select(entry)) => {
                    browser.selected = Some(entry);
                    browser.load(ui, &mut self.versions);
                    return true;
                }
                _ => {}
            }
        }
        ui.close_dialog(SHEET);
        let Flow::History(browser) = std::mem::take(&mut self.flow) else {
            return false;
        };
        if matches!(action, Some(Action::Restore))
            && let Some(comparison) = &browser.preview
            && let Err(reason) = self.restore_snapshot(&browser.path, comparison)
        {
            self.flow = Flow::Notice(reason);
        } else if ui.theme().motion > 0. {
            self.versions.closing = Some(browser);
        }
        self.tabs.current_mut().editor.activate();
        ui.request_repaint();
        true
    }

    fn restore_snapshot(&mut self, path: &Path, comparison: &Comparison) -> Result<(), String> {
        let opened = self
            .tabs
            .open(path, self.tabs.editing.default_view)
            .map_err(|err| format!("无法打开文稿，未恢复历史版本。\n{err}"))?
            .is_some();
        if opened {
            self.sidebar.opened(path);
        }
        let tab = self.tabs.current_mut();
        if tab.document.source != *comparison.current {
            return Err("预览后文稿内容已变化，请重新查看历史版本。".into());
        }
        if tab.document.source == comparison.old {
            return Ok(());
        }
        // 只修改内存中的正文，保留文件格式和磁盘基线，下一次主动保存仍会核对外部修改。
        tab.editor
            .restore_version(&mut tab.document.source, &comparison.old);
        tab.document.mark_restored();
        tab.edited();
        Ok(())
    }
}

impl Browser {
    fn load(&mut self, ui: &mut Ui<'_>, versions: &mut Versions) {
        let (reply, pending) = mpsc::channel();
        let job = Job::Compare(Request {
            path: self.target.clone(),
            current: self.current.clone(),
            selection: self.selected,
            reply,
        });
        self.preview = None;
        self.copied_until = None;
        self.error = None;
        match versions.worker(ui).and_then(|worker| worker.send(job)) {
            Ok(()) => self.pending = Some(pending),
            Err(err) => self.error = Some(err),
        }
        ui.request_repaint();
    }

    fn poll(&mut self) {
        let Some(receiver) = &self.pending else {
            return;
        };
        match receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.error = Some("历史版本读取中断。".into()),
            Ok(Err(err)) => self.error = Some(format!("无法读取历史版本。\n{err}")),
            Ok(Ok(report)) => {
                self.dates = report.entries.into_iter().map(|e| (e, e.label())).collect();
                if self.selected.is_none() {
                    self.selected = self.dates.first().map(|d| d.0);
                }
                match report.preview {
                    Some(Ok(diff)) => self.preview = Some(diff),
                    Some(Err(err)) => self.error = Some(format!("无法预览这份快照。\n{err}")),
                    None => {}
                }
            }
        }
        self.pending = None;
    }

    fn show(&mut self, ui: &mut Ui<'_>, settings: Option<Settings>) -> Sheet {
        let theme = ui.theme();
        let small = ui.window_size().1 < 380. * theme.text_scale;
        let spacing = if small { 3. } else { 6. };
        let empty = match settings {
            None => "暂无历史版本。本机配置不可用，已暂停记录和清理。",
            Some(s) if s.enabled => "暂无历史版本。有更改并成功保存后，会在本机记录快照。",
            Some(_) => "暂无历史版本。当前选择了「不保留」，保存时不会新增快照。",
        };
        ui.with_theme(Theme { spacing, ..theme }, |ui| self.sheet(ui, empty))
    }

    fn sheet(&mut self, ui: &mut Ui<'_>, empty: &str) -> Sheet {
        let scale = ui.theme().text_scale;
        let size = (ui.window_size().0 * 0.92).clamp(680., 1440. * scale);
        let mut visible = false;
        let action = ui
            .sheet(SHEET)
            .size(size)
            .title("历史版本")
            .children(|ui| {
                visible = true;
                if Icon::X
                    .small_button(ui, "关闭历史版本")
                    .absolute()
                    .right(10)
                    .top(10)
                    .clicked()
                {
                    return Some(Action::Close);
                }
                let filename = self.path.file_name().unwrap_or_default().to_string_lossy();
                if ui.window_size().1 < 320. * scale {
                    let name = ui
                        .text(&filename)
                        .absolute()
                        .left(82. * scale)
                        .right(48. * scale)
                        .top(10)
                        .muted()
                        .truncate()
                        .response();
                    tooltip(ui, &name, self.path.display());
                } else {
                    ui.row().w_fill().items_center().gap(10).children(|ui| {
                        let name = ui
                            .text(&filename)
                            .font_medium()
                            .w_fill()
                            .truncate()
                            .response();
                        tooltip(ui, &name, self.path.display());
                        if !self.dates.is_empty() {
                            ui.text(format!("{} 份快照", self.dates.len()))
                                .muted()
                                .text_size(12);
                        }
                    });
                }
                if self.dates.is_empty() {
                    return self.content(ui, empty);
                }
                let font = Font::ui(ui.theme().font_size);
                let dates_width = self
                    .dates
                    .iter()
                    .map(|(_, label)| ui.font_system().measure(font, label))
                    .fold(0., f32::max)
                    .ceil()
                    + 24.;
                if ui.available_width() < dates_width + 600. * scale {
                    if let Some(mut entry) = self.selected
                        && ui
                            .select(&mut entry, &self.dates)
                            .w_fill()
                            .aria_label("选择历史版本")
                            .disabled(self.pending.is_some())
                            .changed()
                    {
                        return Some(Action::Select(entry));
                    }
                    return self.content(ui, empty);
                }
                ui.row().fill().gap(10).children(|ui| {
                    let mut selected = None;
                    let height = ui.theme().control_height + 5.;
                    ui.column().w(dates_width).h_fill().gap(6).children(|ui| {
                        ui.text("保存时间").muted().text_size(12);
                        ui.list(self.dates.len())
                            .h_fill()
                            .row_height(height)
                            .show(|ui, i| {
                                let (entry, label) = &self.dates[i];
                                let active = Some(*entry) == self.selected;
                                if ui
                                    .button(label)
                                    .w_fill()
                                    .when(!active, |b| b.ghost())
                                    .disabled(self.pending.is_some())
                                    .clicked()
                                    && !active
                                {
                                    selected = Some(Action::Select(*entry));
                                }
                            });
                    });
                    let line = Palette::get(ui).line;
                    ui.column().w(1).h_fill().bg(line);
                    let action = ui
                        .column()
                        .fill()
                        .gap(6)
                        .children(|ui| self.content(ui, empty));
                    selected.or(action)
                })
            })
            .flatten();
        Sheet { visible, action }
    }

    fn content(&mut self, ui: &mut Ui<'_>, empty: &str) -> Option<Action> {
        if let Some(diff) = &self.preview {
            return ui
                .key(self.selected, |ui| {
                    preview::show(ui, diff, &mut self.copied_until)
                })
                .then_some(Action::Restore);
        }
        let text = if let Some(reason) = &self.error {
            reason
        } else if self.pending.is_some() {
            "正在读取历史版本…"
        } else {
            empty
        };
        ui.column().fill().center().children(|ui| {
            ui.text(text).muted().w_fill();
        });
        None
    }
}
