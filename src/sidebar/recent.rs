use std::path::{Path, PathBuf};

use crate::app::config::{self, RECENT_LIMIT};
use crate::file;

#[derive(Default)]
pub(super) struct Recent {
    pub(super) paths: Vec<PathBuf>,
    pub(super) labels: Vec<String>,
    root: Option<PathBuf>,
    pub(super) not_saved: Option<PathBuf>,
}

impl Recent {
    pub fn restore(&mut self, root: Option<&Path>, paths: Vec<PathBuf>) {
        // 双击启动的文稿始终排在保存的历史之前。
        let opened = !self.paths.is_empty();
        for path in paths {
            if self.paths.len() == RECENT_LIMIT {
                break;
            }
            if path.is_absolute() && config::valid_path(&path) && !self.paths.contains(&path) {
                self.paths.push(path);
            }
        }
        self.root = root.map(Path::to_owned);
        if opened {
            self.persist();
        } else {
            self.refresh_labels();
        }
    }

    pub fn opened(&mut self, path: &Path) {
        if self.paths.first().is_some_and(|first| first == path) {
            return;
        }
        self.paths.retain(|item| item != path);
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(RECENT_LIMIT);
        self.persist();
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        if self.paths.iter().any(|item| item == from) {
            self.paths.retain(|item| item != to);
            if let Some(path) = self.paths.iter_mut().find(|item| *item == from) {
                *path = to.to_owned();
            }
            self.persist();
        }
    }

    pub fn forget(&mut self, path: &Path) {
        if let Some(index) = self.paths.iter().position(|item| item == path) {
            self.paths.remove(index);
            self.persist();
        }
    }

    // 只在列表变化时生成显示名，避免每帧重复比较路径。
    fn refresh_labels(&mut self) {
        let paths = self.paths.iter().map(PathBuf::as_path);
        self.labels = paths
            .clone()
            .map(|path| {
                file::list_path(path, paths.clone())
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
    }

    fn persist(&mut self) {
        self.refresh_labels();
        let Some(root) = &self.root else { return };
        // 记录不可写时仍可正常打开、保存文稿，本次运行继续使用内存列表。
        if config::update(root, |data| data.recent.clone_from(&self.paths)).is_err() {
            self.not_saved = Some(root.join(config::NAME));
        }
    }
}
