use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::file::{self, FileError, Snapshot, json};

use super::{SelectedFile, TrashSettings};

#[cfg(test)]
mod tests;

pub(super) const NAME: &str = "trash-index.json";
const VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: u128,
    created: Option<u128>,
}

impl Stamp {
    fn read(meta: &Metadata) -> Option<Self> {
        Some(Self {
            len: meta.len(),
            modified: nanos(meta.modified().ok()?)?,
            created: meta.created().ok().and_then(nanos),
        })
    }
}

fn nanos(time: SystemTime) -> Option<u128> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_nanos())
}

#[derive(Serialize, Deserialize)]
struct Record {
    stored_path: PathBuf,
    original_path: PathBuf,
    stored_name: String,
    original_name: String,
    extension: Option<String>,
    size_bytes: u64,
    modified_ns: u128,
    removed_ns: u128,
    created_ns: Option<u128>,
    readonly: bool,
}

impl Record {
    fn read(stored: &Path, original: &Path) -> Result<Self, FileError> {
        let meta = fs::symlink_metadata(stored)?;
        if !meta.is_file() {
            return Err(FileError::Conflict);
        }
        let stamp = Stamp::read(&meta).ok_or(FileError::Conflict)?;
        Ok(Self {
            stored_path: stored.to_owned(),
            original_path: original.to_owned(),
            stored_name: file_name(stored)?.to_owned(),
            original_name: file_name(original)?.to_owned(),
            extension: original
                .extension()
                .and_then(|s| s.to_str())
                .map(str::to_owned),
            size_bytes: stamp.len,
            modified_ns: stamp.modified,
            removed_ns: nanos(SystemTime::now()).ok_or(FileError::Conflict)?,
            created_ns: stamp.created,
            readonly: meta.permissions().readonly(),
        })
    }

    fn matches(&self, stamp: Stamp) -> bool {
        self.size_bytes == stamp.len
            && self.modified_ns == stamp.modified
            && self.created_ns == stamp.created
    }
}

fn file_name(path: &Path) -> Result<&str, FileError> {
    if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(FileError::InvalidName);
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or(FileError::InvalidName)
}

#[derive(Serialize, Deserialize)]
struct Index<T> {
    version: u32,
    entries: Vec<T>,
}

#[derive(Default)]
struct Catalog {
    disk: Option<Snapshot>,
    entries: BTreeMap<PathBuf, Record>,
}

impl Catalog {
    // 原路径只存在本机数据目录中，切换回收站目录不丢弃旧目录的记录。
    fn read(path: &Path) -> Result<Self, FileError> {
        let Some((index, disk)) = json::read::<Index<Record>>(path)? else {
            return Ok(Self::default());
        };
        if index.version != VERSION {
            return Err(json::invalid("此版本不支持当前回收站索引格式。"));
        }
        let mut catalog = Self {
            disk: Some(disk),
            entries: BTreeMap::new(),
        };
        for record in index.entries {
            if file_name(&record.original_path)? != record.original_name
                || file_name(&record.stored_path)? != record.stored_name
            {
                return Err(json::invalid("回收站索引中的路径与文件名不匹配。"));
            }
            catalog.insert(record)?;
        }
        Ok(catalog)
    }

    fn insert(&mut self, record: Record) -> Result<(), FileError> {
        if self
            .entries
            .insert(record.stored_path.clone(), record)
            .is_some()
        {
            return Err(json::invalid("回收站索引中有重复路径。"));
        }
        Ok(())
    }

    fn save(&self, path: &Path) -> Result<(), FileError> {
        let index = Index {
            version: VERSION,
            entries: self.entries.values().collect(),
        };
        json::save(path, &index, self.disk.as_ref())
    }
}

pub(crate) struct TrashItem {
    pub path: PathBuf,
    pub original: Option<PathBuf>,
    directory: Arc<Path>,
    stamp: Option<Stamp>,
    removed: u128,
}

impl TrashItem {
    pub fn select(&self) -> Result<SelectedFile, FileError> {
        let meta = fs::symlink_metadata(&self.path)?;
        if !meta.is_file() || Stamp::read(&meta) != self.stamp {
            return Err(FileError::Conflict);
        }
        let file = SelectedFile::read(self.path.clone())?;
        if file.snapshot.target.parent() != Some(&self.directory) {
            return Err(FileError::Conflict);
        }
        Ok(file)
    }
}

impl TrashSettings {
    pub fn index_warning(&self, message: &str) -> String {
        match &self.index {
            Some(path) => format!("{message}\n{}", path.display()),
            None => format!("{message}\n本机数据目录不可用。"),
        }
    }

    pub fn list(&self) -> Result<Vec<TrashItem>, String> {
        let folder = self
            .directory
            .as_deref()
            .ok_or("回收站目录不可用，请在设置中更改目录。")?;
        file::check_directory(folder).map_err(|_| "回收站目录不可用，请在设置中更改目录。")?;
        let catalog = self
            .index
            .as_deref()
            .and_then(|path| Catalog::read(path).ok());

        // 目录链接改变指向时，单篇、批量和等待另选位置的操作都不能误用新目录。
        let directory: Arc<Path> = fs::canonicalize(folder).map_err(|e| e.to_string())?.into();
        let mut items = Vec::new();
        for entry in fs::read_dir(folder).map_err(|e| format!("无法读取回收站。{e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if self.index.as_ref() == Some(&path) {
                continue;
            }
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if !meta.is_file() {
                continue;
            }
            let stamp = Stamp::read(&meta);
            // 手动移入或已被替换的文稿由用户选择恢复路径。
            let origin = catalog
                .as_ref()
                .and_then(|c| c.entries.get(&path))
                .filter(|entry| stamp.is_some_and(|stamp| entry.matches(stamp)));
            if origin.is_none()
                && !file::is_markdown(&path)
                && !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
            {
                continue;
            }
            items.push(TrashItem {
                path,
                directory: directory.clone(),
                original: origin.map(|entry| entry.original_path.clone()),
                stamp,
                removed: origin.map_or(0, |entry| entry.removed_ns),
            });
        }
        items.sort_by(|a, b| b.removed.cmp(&a.removed).then_with(|| a.path.cmp(&b.path)));
        Ok(items)
    }

    pub fn remember(&self, path: &Path, original: &Path) -> Result<(), FileError> {
        let index = self.index.as_deref().ok_or(FileError::Conflict)?;
        let record = Record::read(path, original)?;
        let mut catalog = Catalog::read(index)?;
        catalog.entries.insert(path.to_owned(), record);
        catalog.save(index)
    }

    pub fn forget(&self, path: &Path) -> Result<(), FileError> {
        self.forget_many([path])
    }

    pub fn forget_many<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a Path>,
    ) -> Result<(), FileError> {
        let Some(index) = self.index.as_deref() else {
            return Ok(());
        };
        let mut catalog = Catalog::read(index)?;
        let before = catalog.entries.len();
        for path in paths {
            // 同一位置可能已重新移入另一篇文稿，保留它的记录。
            if matches!(path.try_exists(), Ok(false)) {
                catalog.entries.remove(path);
            }
        }
        if catalog.entries.len() != before {
            catalog.save(index)?;
        }
        Ok(())
    }
}

impl SelectedFile {
    pub fn restore(&self, to: &Path) -> Result<(), String> {
        let dir = to.parent().ok_or("请选择有效的恢复位置。")?;
        file::check_directory(dir)?;
        let parent = self.path.parent().ok_or("回收站目录不可用。")?;
        let destination = fs::canonicalize(dir).map_err(|e| e.to_string())?;
        let trash = fs::canonicalize(parent).map_err(|e| e.to_string())?;
        if destination == trash {
            return Err("请选择与回收站目录不同的位置。".into());
        }
        self.verify()
            .map_err(|_| "回收站中的文件已改变，请刷新后重试。")?;
        match file::rename_file(&self.path, to) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                Err("已有同名文件，请选择其他名称或位置。".into())
            }
            Err(error) => Err(format!("恢复失败。{error}")),
            Ok(()) if self.path.try_exists().map_err(|err| err.to_string())? => {
                Err("回收站中仍有同名文件，请核对两处内容。".into())
            }
            Ok(()) => Ok(()),
        }
    }
}
