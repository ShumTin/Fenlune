use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use cpui::Ui;

use crate::app::config::{self, Folders, Root};
use crate::file;

use super::{Entry, EntryKind, FileGroups, Sidebar};

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub(super) struct Folder {
    pub path: PathBuf,
    pub expanded: BTreeSet<PathBuf>,
}

impl Folder {
    fn entry(&self) -> Entry {
        let kind = if self.expanded.contains(&self.path) {
            EntryKind::Loading
        } else {
            EntryKind::Collapsed
        };
        Entry {
            path: self.path.clone(),
            depth: 0,
            kind,
        }
    }
}

struct Loaded {
    path: PathBuf,
    entries: io::Result<Vec<Entry>>,
}

#[derive(Default)]
enum Restore {
    #[default]
    Idle,
    Deferred {
        root: Option<PathBuf>,
        folders: Folders,
        first: Option<Duration>,
    },
    Queued,
    Reading {
        results: Receiver<Loaded>,
        changed: BTreeSet<PathBuf>,
    },
}

#[derive(Default)]
pub(super) struct FolderSession {
    root: Option<PathBuf>,
    pub roots: Vec<Folder>,
    restore: Restore,
    unavailable: Option<PathBuf>,
}

impl FolderSession {
    pub fn add(&mut self, path: &Path) {
        self.roots.push(Folder {
            path: path.to_owned(),
            expanded: BTreeSet::from([path.to_owned()]),
        });
    }

    pub fn invalidate(&mut self, path: &Path) {
        // 恢复期间若有文件操作，丢弃可能含旧名称的结果，只重读尚在等待的目录。
        if let Restore::Reading { changed, .. } = &mut self.restore {
            for root in &self.roots {
                if path.starts_with(&root.path) {
                    changed.insert(root.path.clone());
                }
            }
        }
    }

    fn save(&self, groups: &FileGroups) -> Result<(), file::FileError> {
        let Some(dir) = &self.root else {
            return Ok(());
        };
        let roots = self
            .roots
            .iter()
            .map(|folder| {
                let expanded = folder
                    .expanded
                    .iter()
                    .filter_map(|path| {
                        let relative = path.strip_prefix(&folder.path).ok()?;
                        Some(if relative.as_os_str().is_empty() {
                            PathBuf::from(".")
                        } else {
                            relative.to_owned()
                        })
                    })
                    .collect();
                Root {
                    path: folder.path.clone(),
                    expanded,
                }
            })
            .collect();
        config::update(dir, |data| {
            data.folders.collapsed = !groups.folders_open;
            data.folders.roots = roots;
        })
    }
}

impl Sidebar {
    pub fn restore_folders(&mut self, root: Option<&Path>, folders: Folders) {
        // 分组开关已在配置中，首帧就用最终高度。目录内容仍按需延后读取。
        self.groups.folders_open = !folders.collapsed;
        self.session.restore = Restore::Deferred {
            root: root.map(Path::to_owned),
            folders,
            first: None,
        };
    }

    pub fn report_storage_errors(&mut self, ui: &mut Ui<'_>) {
        if let Some(path) = self.recent.not_saved.take() {
            ui.toast("最近打开记录未保存，本次仍可使用")
                .description(path.display())
                .warning();
        }
        if let Some(path) = self.session.unavailable.take() {
            ui.toast("无法读写文件夹状态，本次仍可使用")
                .description(path.display())
                .warning();
        }
    }

    pub(super) fn prepare_folder_state(&mut self, ui: &mut Ui<'_>) {
        let Restore::Deferred { first, .. } = &mut self.session.restore else {
            return;
        };
        // 同一帧可能多次布局。首帧只安排下一次绘制，不扫描磁盘目录。
        let now = ui.elapsed();
        if *first.get_or_insert(now) == now {
            ui.request_repaint_after(Duration::from_millis(16));
            return;
        }
        self.load_folder_state();
    }

    pub(super) fn load_folder_state(&mut self) {
        let Restore::Deferred { root, folders, .. } = &mut self.session.restore else {
            return;
        };
        self.session.root = root.take();
        let folders = std::mem::take(folders);
        self.session.restore = Restore::Idle;
        let known = self.session.roots.len();
        let mut seen: BTreeSet<_> = self
            .session
            .roots
            .iter()
            .map(|root| root.path.clone())
            .collect();
        for folder in folders.roots {
            if !seen.insert(folder.path.clone()) {
                continue;
            }
            let expanded = folder
                .expanded
                .iter()
                .map(|relative| {
                    if relative == Path::new(".") {
                        folder.path.clone()
                    } else {
                        folder.path.join(relative)
                    }
                })
                .collect();
            self.session.roots.push(Folder {
                path: folder.path,
                expanded,
            });
        }
        if self.session.roots.len() > known {
            self.entries
                .extend(self.session.roots[known..].iter().map(Folder::entry));
            self.session.restore = Restore::Queued;
        }
    }

    pub(super) fn save_folder_state(&mut self) {
        if self.session.save(&self.groups).is_err() {
            self.session.unavailable = self.session.root.as_ref().map(|dir| dir.join(config::NAME));
        }
    }

    pub(super) fn restore_visible_folders(&mut self, ui: &mut Ui<'_>) {
        if matches!(self.session.restore, Restore::Queued) {
            self.start_restore(ui);
        }
        while let Restore::Reading { results, changed } = &self.session.restore {
            match results.try_recv() {
                Ok(loaded) if changed.contains(&loaded.path) => continue,
                Ok(loaded) => self.apply_folder(loaded),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    if changed.is_empty() {
                        self.finish_restore();
                    } else {
                        self.start_restore(ui);
                    }
                    return;
                }
            }
        }
    }

    fn start_restore(&mut self, ui: &Ui<'_>) {
        self.session.restore = Restore::Idle;
        let roots: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.depth == 0)
            .zip(&self.session.roots)
            .filter(|(entry, _)| entry.kind == EntryKind::Loading)
            .map(|(_, root)| root.clone())
            .collect();
        if roots.is_empty() {
            return;
        }
        let (sender, result) = mpsc::channel();
        let waker = ui.waker();
        // 一次恢复最多一个临时线程。各根目录独立交付，读取完成后线程退出。
        let task = thread::Builder::new()
            .name("fenlune-folders".into())
            .spawn(move || {
                for root in roots {
                    let entries = root.entry().branch(&root.expanded);
                    if sender
                        .send(Loaded {
                            path: root.path,
                            entries,
                        })
                        .is_err()
                    {
                        return;
                    }
                    waker.wake();
                }
                drop(sender);
                waker.wake();
            });
        if task.is_ok() {
            self.session.restore = Restore::Reading {
                results: result,
                changed: BTreeSet::new(),
            };
        } else {
            self.finish_restore();
        }
    }

    fn apply_folder(&mut self, loaded: Loaded) {
        // 用户可能已经收起、关闭或重新打开该目录，迟到的结果不能把它再次展开。
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.kind == EntryKind::Loading && entry.path == loaded.path)
        else {
            return;
        };
        match loaded.entries {
            Ok(entries) => {
                self.entries[index].kind = EntryKind::Expanded;
                self.entries.splice(index + 1..index + 1, entries);
            }
            Err(_) => self.entries[index].kind = EntryKind::Collapsed,
        }
    }

    fn finish_restore(&mut self) {
        self.session.restore = Restore::Idle;
        for entry in &mut self.entries {
            if entry.kind == EntryKind::Loading {
                entry.kind = EntryKind::Collapsed;
            }
        }
    }
}
