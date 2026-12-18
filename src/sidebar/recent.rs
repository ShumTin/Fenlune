use std::fs;
use std::path::{Path, PathBuf};

use crate::file;

const LIMIT: usize = 20;

#[derive(Default)]
pub(super) struct Recent {
    pub(super) paths: Vec<PathBuf>,
    file: Option<PathBuf>,
    pub(super) not_saved: Option<PathBuf>,
}

impl Recent {
    pub fn restore(&mut self, file: PathBuf) {
        // 双击文件启动时，命令行打开的文档已经排在最前面。
        let opened = !self.paths.is_empty();
        if let Ok(text) = fs::read_to_string(&file) {
            for line in text.lines() {
                if self.paths.len() == LIMIT {
                    break;
                }
                let path = Path::new(line);
                if path.is_absolute() && !self.paths.iter().any(|item| item == path) {
                    self.paths.push(path.to_owned());
                }
            }
        }
        self.file = Some(file);
        if opened {
            self.persist();
        }
    }

    pub fn opened(&mut self, path: &Path) {
        if self.paths.first().is_some_and(|first| first == path) {
            return;
        }
        self.paths.retain(|item| item != path);
        self.paths.insert(0, path.to_owned());
        self.paths.truncate(LIMIT);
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

    fn persist(&mut self) {
        let Some(file) = &self.file else { return };
        let Some(parent) = file.parent() else { return };
        // 记录不可写时仍可正常打开、保存文稿，本次运行继续使用内存列表。
        let mut text = String::new();
        for path in &self.paths {
            if let Some(name) = path.to_str()
                && !name.contains(['\r', '\n'])
            {
                text.push_str(name);
                text.push('\n');
            }
        }
        if fs::create_dir_all(parent)
            .and_then(|()| file::store(file, text.as_bytes()))
            .is_err()
        {
            self.not_saved = Some(file.clone());
        }
    }
}
