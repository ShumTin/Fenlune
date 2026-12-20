use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use cpui::Ui;

use crate::app::Fenlune;
use crate::file::trash::{DeleteMethod, SelectedFile, TrashItem, TrashSettings};
use crate::tabs::Tabs;

use super::{FileResult, Picker, Restore, TrashDialog, available_original};

pub(super) struct Batch {
    settings: TrashSettings,
    items: Vec<TrashItem>,
    open: HashSet<PathBuf>,
}

#[derive(Default)]
pub(in super::super) struct Completed {
    deleted: Vec<PathBuf>,
    restored: Vec<(PathBuf, PathBuf)>,
    pending: VecDeque<TrashItem>,
    skipped: usize,
    warning: Option<String>,
}

impl Batch {
    pub(super) fn new(dialog: &mut TrashDialog, tabs: &Tabs) -> Self {
        // 仅处理弹窗中列出的文稿，不重新枚举目录，也不递归处理附件或子目录。
        let open = tabs
            .pages
            .iter()
            .flat_map(|tab| {
                [tab.document.path.as_deref(), tab.document.target()]
                    .into_iter()
                    .flatten()
                    .map(Path::to_owned)
            })
            .collect();
        Self {
            settings: tabs.trash.clone(),
            items: std::mem::take(&mut dialog.items),
            open,
        }
    }

    fn select(&self, item: &TrashItem) -> Result<SelectedFile, String> {
        let file = item.select().map_err(|_| "文件已更改或无法读取。")?;
        if self.open.contains(&file.path) || self.open.contains(&file.snapshot.target) {
            return Err("文稿正在编辑，请关闭后重试。".into());
        }
        Ok(file)
    }

    pub(super) fn clear(mut self) -> FileResult {
        self.settings.method = DeleteMethod::Permanent;
        let mut done = Completed::default();
        for item in &self.items {
            let result = self
                .select(item)
                .and_then(|file| file.delete(&self.settings));
            match result {
                Ok(_) => done.deleted.push(item.path.clone()),
                Err(error) => done.skip(item, error),
            }
        }
        done.finish(&self.settings)
    }

    pub(super) fn restore(mut self) -> FileResult {
        let mut done = Completed::default();
        // 先一次恢复所有位置明确的文稿，再逐篇为冲突项选择位置。
        for item in std::mem::take(&mut self.items) {
            let file = match self.select(&item) {
                Ok(file) => file,
                Err(error) => {
                    done.skip(&item, error);
                    continue;
                }
            };
            let Some(to) = available_original(&item.original).filter(|to| !self.open.contains(*to))
            else {
                done.pending.push_back(item);
                continue;
            };
            match file.restore(to) {
                Ok(()) => done.restored.push((item.path, to.to_owned())),
                // 目标被抢先占用、目录只读或路径失效时仍能另选位置。
                Err(_) if file.verify().is_ok() => done.pending.push_back(item),
                Err(error) => done.skip(&item, error),
            }
        }
        done.finish(&self.settings)
    }
}

impl Completed {
    fn skip(&mut self, item: &TrashItem, reason: String) {
        self.skipped += 1;
        self.warning.get_or_insert_with(|| {
            let name = item.path.file_name().unwrap_or_default().to_string_lossy();
            format!("{name} · {reason}")
        });
    }

    fn finish(mut self, settings: &TrashSettings) -> FileResult {
        let paths = self
            .deleted
            .iter()
            .chain(self.restored.iter().map(|(from, _)| from));
        if (!self.deleted.is_empty() || !self.restored.is_empty())
            && settings.forget_many(paths.map(PathBuf::as_path)).is_err()
        {
            self.warning = Some(settings.index_warning("未能更新回收站原位置记录。"));
        }
        FileResult::Batch(self)
    }

    pub(in super::super) fn apply(self, app: &mut Fenlune, ui: &mut Ui<'_>) {
        let mut message = if !self.deleted.is_empty() {
            format!("已永久删除 {} 篇文稿", self.deleted.len())
        } else if !self.restored.is_empty() {
            format!("已恢复 {} 篇文稿", self.restored.len())
        } else {
            String::new()
        };
        for path in self.deleted {
            app.sidebar.deleted(&path, None);
        }
        for (from, to) in self.restored {
            app.sidebar.renamed(&from, &to);
        }
        if self.skipped > 0 {
            if !message.is_empty() {
                message.push('，');
            }
            message.push_str(&format!("已跳过 {} 篇", self.skipped));
        }
        if let Some(warning) = self.warning {
            ui.toast(message).description(warning).warning();
        } else if !message.is_empty() {
            ui.toast(message);
        }
        app.choose_restore_locations(ui, self.pending);
    }
}

impl Fenlune {
    pub(in super::super) fn choose_restore_locations(
        &mut self,
        ui: &mut Ui<'_>,
        mut pending: VecDeque<TrashItem>,
    ) {
        while let Some(item) = pending.pop_front() {
            if item.path.parent() != self.tabs.trash.directory.as_deref() {
                ui.toast("回收站目录已更改，已停止恢复。").warning();
                break;
            }
            if let Ok(file) = item.select()
                && self.tabs.owner(&file.path).is_none()
            {
                self.pick(
                    ui,
                    Picker::Restore(Box::new(Restore {
                        file,
                        original: item.original,
                        settings: self.tabs.trash.clone(),
                        pending,
                    })),
                );
                return;
            }
            ui.toast("文稿已变化或正在编辑，已跳过")
                .description(item.path.display())
                .warning();
        }
        self.open_trash(ui);
    }
}
