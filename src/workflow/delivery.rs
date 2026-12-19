use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use cpui::Ui;

use crate::app::Fenlune;
use crate::app::shortcuts::Binding;
use crate::file::{Control, Export, FileError, StagedExport};
use crate::reader::html::Html;
use crate::reader::pdf;
use crate::style::tooltip;
use crate::tabs::Tab;

pub(crate) use self::inspection::Report;
use self::inspection::{Choice, DIALOG};
use super::{Flow, Picker};

mod inspection;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Pdf,
    Html(Html),
}

impl Format {
    pub(crate) const COMMANDS: [(Self, Binding); 3] = [
        (Self::Pdf, Binding::ExportPdf),
        (Self::Html(Html::Standard), Binding::ExportHtml),
        (Self::Html(Html::Offline), Binding::ExportOffline),
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Pdf => "导出为 PDF",
            Self::Html(Html::Standard) => "导出为 HTML",
            Self::Html(Html::Offline) => "导出为离线 HTML",
        }
    }

    pub(super) fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Html(_) => "html",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Html(Html::Standard) => "HTML",
            Self::Html(Html::Offline) => "离线 HTML",
        }
    }
}

struct Origin {
    id: u64,
    revision: u64,
    note: Option<PathBuf>,
}

impl Origin {
    fn new(tab: &Tab) -> Self {
        Self {
            id: tab.id,
            revision: tab.revision,
            note: tab.document.image_base().map(PathBuf::from),
        }
    }

    fn matches(&self, tab: &Tab) -> bool {
        self.id == tab.id
            && self.revision == tab.revision
            && self.note.as_deref() == tab.document.image_base()
    }
}

enum Operation {
    Check(Origin),
    Publish(Format),
}

enum Output {
    Checked(Report),
    Ready(StagedExport, Option<usize>),
}

struct Job {
    operation: Operation,
    control: Control,
    result: Receiver<Result<Output, String>>,
}

impl Job {
    fn start(
        ui: &Ui<'_>,
        operation: Operation,
        work: impl FnOnce(&Control) -> Result<Output, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (send, result) = mpsc::channel();
        let control = Control::default();
        let signal = control.clone();
        let waker = ui.waker();
        thread::Builder::new()
            .name("fenlune-delivery".into())
            .spawn(move || {
                let _ = send.send(work(&signal));
                waker.wake();
            })
            .map_err(|err| format!("无法启动后台任务。\n{err}"))?;
        Ok(Self {
            operation,
            control,
            result,
        })
    }

    fn check(ui: &Ui<'_>, tab: &Tab) -> Result<Self, String> {
        let origin = Origin::new(tab);
        let text = tab.document.source.clone();
        let note = origin.note.clone();
        Self::start(ui, Operation::Check(origin), move |signal| {
            Report::scan(&text, note.as_deref(), signal).map(Output::Checked)
        })
    }

    fn export(ui: &Ui<'_>, tab: &Tab, format: Format, file: Export) -> Result<Self, String> {
        let source = tab.document.source.clone();
        let title = tab.title().to_owned();
        let note = tab.document.image_base().map(PathBuf::from);
        Self::start(ui, Operation::Publish(format), move |control| {
            let rendered = match format {
                Format::Html(kind) => kind.generate(&source, &title, note.as_deref(), control)?,
                Format::Pdf => pdf::generate(&source, note.as_deref(), control)?,
            };
            control.check()?;
            let missing = rendered
                .missing_image
                .map(|at| source[..at].bytes().filter(|&b| b == b'\n').count() + 1);
            let staged = file.stage(&rendered.bytes)?;
            Ok(Output::Ready(staged, missing))
        })
    }

    fn stale(&self, tab: &Tab) -> bool {
        matches!(&self.operation, Operation::Check(origin) if !origin.matches(tab))
    }

    fn show(&self, ui: &mut Ui<'_>) -> bool {
        let (text, cancel) = match self.operation {
            Operation::Check(_) => ("正在检查文稿".to_owned(), "取消检查"),
            Operation::Publish(format) => (format!("正在导出 {}", format.name()), "取消导出"),
        };
        if self.control.cancelled() {
            ui.text("正在取消…").w_fill().truncate().muted();
            return false;
        }
        ui.text(text).w_fill().truncate().muted();
        if ui.button(cancel).small().outline().clicked() {
            self.control.cancel();
            return true;
        }
        false
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

#[derive(Default)]
pub(crate) struct Delivery {
    job: Option<Job>,
    message: Option<(Instant, String)>,
}

impl Delivery {
    pub(crate) fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn visible(&self) -> bool {
        self.busy() || self.message.is_some()
    }

    fn begin(&mut self, job: Job) {
        self.message = None;
        self.job = Some(job);
    }

    fn inform(&mut self, message: String) {
        self.message = Some((Instant::now() + Duration::from_secs(4), message));
    }

    pub(crate) fn status(&mut self, ui: &mut Ui<'_>) -> bool {
        if let Some(job) = &self.job {
            return job.show(ui);
        } else if let Some((until, text)) = &self.message {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.message = None;
                ui.request_repaint();
            } else {
                let label = ui.text(text).w_fill().truncate().muted().response();
                tooltip(ui, &label, text);
                ui.request_repaint_after(remaining);
            }
        }
        false
    }
}

impl Fenlune {
    pub(super) fn check_document(&mut self, ui: &mut Ui<'_>) {
        if self.delivery.busy() {
            self.delivery_busy();
            return;
        }
        match Job::check(ui, self.tabs.current()) {
            Ok(job) => self.delivery.begin(job),
            Err(message) => self.flow = Flow::Notice(message),
        }
        self.tabs.current_mut().editor.activate();
        ui.request_repaint();
    }

    pub(super) fn delivery_busy(&mut self) {
        self.flow = Flow::Notice("已有检查或导出正在进行。请等待完成，或在窗口底部取消。".into());
    }

    pub(super) fn choose_export(&mut self, ui: &mut Ui<'_>, format: Format) {
        if self.delivery.busy() {
            self.delivery_busy();
        } else {
            self.pick(ui, Picker::Export(self.tabs.current().id, format));
        }
    }

    pub(super) fn start_export(&mut self, ui: &mut Ui<'_>, id: u64, format: Format, path: PathBuf) {
        let result = self.export_path(path, format.extension()).and_then(|path| {
            let tab = self.tabs.get(id).ok_or("原文稿已关闭。")?;
            let target = Export::prepare(&path, format.extension())?;
            Job::export(ui, tab, format, target)
        });
        match result {
            Ok(job) => self.delivery.begin(job),
            Err(message) => {
                self.flow = Flow::Notice(format!("导出 {} 失败。\n{message}", format.name()))
            }
        }
        self.tabs.current_mut().editor.activate();
        ui.request_repaint();
    }

    pub(crate) fn poll_delivery(&mut self, ui: &mut Ui<'_>) {
        let Some(job) = &self.delivery.job else {
            return;
        };
        let stale = job.stale(self.tabs.current());
        if stale {
            job.control.cancel();
        }
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ui.request_repaint_after(Duration::from_millis(250));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("后台任务意外中断，目标文件未被替换。".into()),
        };
        let cancelled = job.control.cancelled();
        let operation = match &job.operation {
            Operation::Check(_) => "检查文稿".to_owned(),
            Operation::Publish(format) => format!("导出 {}", format.name()),
        };
        self.delivery.job = None;
        if stale {
            self.delivery
                .inform("文稿已切换或修改，请重新检查。".into());
        } else if cancelled {
            self.delivery.inform(format!("已取消{operation}"));
        } else {
            match result {
                Ok(Output::Checked(report)) => self.flow = Flow::Checked(report),
                Ok(Output::Ready(staged, missing)) => {
                    self.finish_export(staged, missing, &operation)
                }
                Err(err) => self.flow = Flow::Notice(format!("{operation}失败。\n{err}")),
            }
        }
        ui.request_repaint();
    }

    fn finish_export(&mut self, staged: StagedExport, missing: Option<usize>, operation: &str) {
        if self.tabs.owner(staged.path()).is_some() {
            self.flow = Flow::Notice(FileError::AlreadyOpen.to_string());
            return;
        }
        let path = staged.path().to_path_buf();
        match staged.commit() {
            Ok(()) => {
                self.delivery
                    .inform(format!("已{operation} · {}", path.display()));
                if let Some(line) = missing {
                    self.flow = Flow::Notice(format!(
                        "已{operation}。第 {line} 行起有图片未能嵌入，已用文字和地址代替。可从「更多操作」检查当前文稿。"
                    ));
                }
            }
            Err(message) => self.flow = Flow::Notice(format!("{operation}失败。\n{message}")),
        }
    }

    pub(super) fn inspection_prompt(&mut self, ui: &mut Ui<'_>) {
        let Flow::Checked(report) = &self.flow else {
            return;
        };
        let choice = report.show(ui);
        if choice.is_none() && !ui.dialog_dismissed(DIALOG) {
            return;
        }
        ui.close_dialog(DIALOG);
        self.flow = Flow::Idle;
        if let Some(Choice::Go(span)) = choice {
            self.follow(self.location(), Some(span.start));
            self.tabs.current_mut().editor.reveal(span);
        } else {
            self.tabs.current_mut().editor.activate();
        }
        ui.request_repaint();
    }
}
