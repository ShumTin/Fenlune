use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use cpui::Ui;

use crate::file;

use super::{Entry, EntryKind, FileGroups, Sidebar};

#[cfg(test)]
mod tests;

const MAX_BYTES: u64 = 4 * 1024 * 1024;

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
    Deferred(PathBuf, Option<Duration>),
    Queued,
    Reading {
        results: Receiver<Loaded>,
        changed: BTreeSet<PathBuf>,
    },
}

#[derive(Default)]
pub(super) struct FolderSession {
    file: Option<PathBuf>,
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
        let Some(path) = &self.file else {
            return Ok(());
        };
        let mut text = String::new();
        if !groups.folders_open {
            text.push_str("group=closed\n");
        }
        for root in &self.roots {
            let Some(name) = stored_path(&root.path) else {
                continue;
            };
            text.push_str("root=");
            text.push_str(name);
            text.push('\n');
            for path in &root.expanded {
                let Ok(relative) = path.strip_prefix(&root.path) else {
                    continue;
                };
                let Some(relative) = stored_path(relative) else {
                    continue;
                };
                text.push_str("open=");
                text.push_str(if relative.is_empty() { "." } else { relative });
                text.push('\n');
            }
        }
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::from(io::ErrorKind::InvalidData).into());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        file::store(path, text.as_bytes())?;
        Ok(())
    }
}

fn stored_path(path: &Path) -> Option<&str> {
    path.to_str().filter(|s| !s.contains(['\r', '\n', '\0']))
}

impl Sidebar {
    pub fn restore_folders(&mut self, file: PathBuf) {
        self.session.restore = Restore::Deferred(file, None);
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
        let Restore::Deferred(_, first) = &mut self.session.restore else {
            return;
        };
        // 同一帧可能多次布局。首帧只安排下一次绘制，连配置文件也不读取。
        let now = ui.elapsed();
        if *first.get_or_insert(now) == now {
            ui.request_repaint_after(Duration::from_millis(16));
            return;
        }
        self.load_folder_state();
    }

    pub(super) fn load_folder_state(&mut self) {
        let Restore::Deferred(path, _) = &self.session.restore else {
            return;
        };
        let path = path.clone();
        self.session.restore = Restore::Idle;
        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.session.file = Some(path);
                return;
            }
            Err(_) => {
                self.session.unavailable = Some(path);
                return;
            }
        };
        let mut text = String::new();
        if file.take(MAX_BYTES + 1).read_to_string(&mut text).is_err()
            || text.len() as u64 > MAX_BYTES
        {
            self.session.unavailable = Some(path);
            return;
        }
        self.session.file = Some(path);
        let known = self.session.roots.len();
        let mut seen: BTreeSet<_> = self
            .session
            .roots
            .iter()
            .map(|root| root.path.clone())
            .collect();
        let mut current = None;
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some(name) = line.strip_prefix("root=") {
                current = None;
                let path = PathBuf::from(name);
                if !file::local_path(&path) || name.contains('\0') || !seen.insert(path.clone()) {
                    continue;
                }
                self.session.roots.push(Folder {
                    path,
                    expanded: BTreeSet::new(),
                });
                current = self.session.roots.last_mut();
            } else if line == "group=closed" {
                self.groups.folders_open = false;
            } else if let Some(relative) = line.strip_prefix("open=")
                && let Some(root) = current.as_deref_mut()
            {
                // 仅使用本根目录下的相对路径。读目录时还会逐层核对磁盘中实际存在的子项。
                if relative == "." {
                    root.expanded.insert(root.path.clone());
                } else if !relative.is_empty()
                    && !relative.contains('\0')
                    && Path::new(relative)
                        .components()
                        .all(|c| matches!(c, Component::Normal(_)))
                {
                    root.expanded.insert(root.path.join(relative));
                }
            }
        }
        self.entries
            .extend(self.session.roots[known..].iter().map(Folder::entry));
        self.session.restore = Restore::Queued;
    }

    pub(super) fn save_folder_state(&mut self) {
        if self.session.save(&self.groups).is_err() {
            self.session.unavailable = self.session.file.clone();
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
