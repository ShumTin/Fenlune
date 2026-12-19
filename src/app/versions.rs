use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use cpui::Ui;

use self::worker::{Job, Worker};
use super::Fenlune;

pub(crate) use self::browser::Browser;
pub(crate) use self::policy::{Policy, SNAPSHOT_LIMIT, Settings};

mod browser;
mod compare;
mod policy;
mod preview;
mod store;
#[cfg(test)]
mod tests;
mod worker;

#[derive(Default)]
pub(super) struct Versions {
    root: Option<PathBuf>,
    settings: Option<Settings>,
    startup_pending: bool,
    worker: Option<Worker>,
    closing: Option<Box<Browser>>,
}

impl Versions {
    pub(super) fn new(dir: &Path, settings: Option<Settings>) -> Self {
        Self {
            root: Some(dir.join("history")),
            settings,
            startup_pending: settings.is_some(),
            worker: None,
            closing: None,
        }
    }

    fn worker(&mut self, ui: &Ui<'_>) -> Result<&Worker, String> {
        if self.worker.is_none() {
            self.startup_pending = false;
            let root = self.root.clone().ok_or("本机数据目录不可用。")?;
            self.worker = Some(
                Worker::start(root, self.settings, ui.waker()).map_err(|err| err.to_string())?,
            );
        }
        Ok(self.worker.as_ref().unwrap())
    }

    pub(super) fn configure(&mut self, ui: &mut Ui<'_>, settings: Settings) {
        self.settings = Some(settings);
        if let Some(worker) = &self.worker
            && let Err(err) = worker.send(Job::Configure(settings))
        {
            ui.toast(err).warning();
        }
    }

    pub(super) fn poll(&mut self, ui: &mut Ui<'_>) {
        // 启动首帧不访问历史目录。即使没有再次打开文稿，后台也会定期检查期限。
        if self.startup_pending {
            let delay = Duration::from_secs(2).saturating_sub(ui.elapsed());
            if !delay.is_zero() {
                ui.request_repaint_after(delay);
            } else if let Err(err) = self.worker(ui) {
                ui.toast("无法启动历史版本服务").description(err).warning();
            }
        }
        if let Some(worker) = &self.worker {
            while let Some(err) = worker.warning() {
                ui.toast("历史版本").description(err).warning();
            }
        }
    }
}

impl Drop for Versions {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.finish();
        }
    }
}

impl Fenlune {
    pub(crate) fn record_version(&mut self, ui: &mut Ui<'_>, id: u64) {
        if !self.versions.settings.is_some_and(|s| s.enabled) {
            return;
        }
        let Some(tab) = self.tabs.get(id) else { return };
        let Some(path) = tab.document.target() else {
            return;
        };
        let job = Job::Save {
            time: Utc::now().timestamp_millis(),
            path: path.to_owned(),
            source: tab.document.source.clone(),
        };
        if let Err(err) = self.versions.worker(ui).and_then(|worker| worker.send(job)) {
            ui.toast("文稿已保存，未能记录历史版本")
                .description(err)
                .warning();
        }
    }

    pub(crate) fn finish_versions(&mut self) -> Option<String> {
        self.versions.worker.take().and_then(Worker::finish)
    }
}
