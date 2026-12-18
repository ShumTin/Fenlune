use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::file::{self, FileError, Snapshot};

use super::{SelectedFile, TrashSettings};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: u128,
}

impl Stamp {
    fn read(meta: &Metadata) -> Option<Self> {
        let modified = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        Some(Self {
            len: meta.len(),
            modified,
        })
    }
}

struct Origin {
    path: PathBuf,
    stamp: Stamp,
    removed: u128,
}

struct Catalog {
    disk: Option<Snapshot>,
    entries: BTreeMap<PathBuf, Origin>,
}

impl Catalog {
    // 原路径只存在本机数据目录中，切换回收站目录不丢弃旧目录的记录。
    fn read(path: &Path) -> Result<Self, FileError> {
        let disk = match Snapshot::read(path) {
            Ok(disk) => disk,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    disk: None,
                    entries: BTreeMap::new(),
                });
            }
            Err(err) => return Err(err.into()),
        };
        let (text, _) = disk.decode()?;
        let mut entries = BTreeMap::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let mut field = || fields.next().ok_or(FileError::Conflict);
            let stored = PathBuf::from(field()?);
            let original = PathBuf::from(field()?);
            let len = field()?.parse().map_err(|_| FileError::Conflict)?;
            let modified = field()?.parse().map_err(|_| FileError::Conflict)?;
            let removed = field()?.parse().map_err(|_| FileError::Conflict)?;
            if fields.next().is_some() || !stored.is_absolute() || !original.is_absolute() {
                return Err(FileError::Conflict);
            }
            entries.insert(
                stored,
                Origin {
                    path: original,
                    stamp: Stamp { len, modified },
                    removed,
                },
            );
        }
        Ok(Self {
            disk: Some(disk),
            entries,
        })
    }

    fn save(&self, path: &Path) -> Result<(), FileError> {
        if self.disk.is_none() && path.try_exists()? {
            return Err(FileError::Conflict);
        }
        let mut text = String::new();
        for (stored, origin) in &self.entries {
            for name in [stored, &origin.path] {
                let value = name.to_str().ok_or(FileError::InvalidUtf8)?;
                if value.contains(['\t', '\r', '\n']) {
                    return Err(FileError::InvalidName);
                }
                text.push_str(value);
                text.push('\t');
            }
            text.push_str(&format!(
                "{}\t{}\t{}\n",
                origin.stamp.len, origin.stamp.modified, origin.removed
            ));
        }
        file::write(file::resolve(path)?, text.into_bytes(), self.disk.as_ref())?;
        Ok(())
    }
}

pub(crate) struct TrashItem {
    pub path: PathBuf,
    pub original: Option<PathBuf>,
    stamp: Option<Stamp>,
    removed: u128,
}

impl TrashItem {
    pub fn select(&self) -> Result<SelectedFile, FileError> {
        let meta = fs::symlink_metadata(&self.path)?;
        if !meta.is_file() || Stamp::read(&meta) != self.stamp {
            return Err(FileError::Conflict);
        }
        SelectedFile::read(self.path.clone())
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
            // 兼容旧版和手动移入的文稿。文件被换过后，已有记录不能再用于自动恢复。
            let origin = catalog
                .as_ref()
                .and_then(|c| c.entries.get(&path))
                .filter(|entry| Some(entry.stamp) == stamp);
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
                original: origin.map(|entry| entry.path.clone()),
                stamp,
                removed: origin.map_or(0, |entry| entry.removed),
            });
        }
        items.sort_by(|a, b| b.removed.cmp(&a.removed).then_with(|| a.path.cmp(&b.path)));
        Ok(items)
    }

    pub fn remember(&self, path: &Path, original: &Path) -> Result<(), FileError> {
        let index = self.index.as_deref().ok_or(FileError::Conflict)?;
        let stamp = Stamp::read(&fs::symlink_metadata(path)?).ok_or(FileError::Conflict)?;
        let mut catalog = Catalog::read(index)?;
        let removed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        catalog.entries.insert(
            path.to_owned(),
            Origin {
                path: original.to_owned(),
                stamp,
                removed,
            },
        );
        catalog.save(index)
    }

    pub fn forget(&self, path: &Path) -> Result<(), FileError> {
        let Some(index) = self.index.as_deref() else {
            return Ok(());
        };
        let mut catalog = Catalog::read(index)?;
        if catalog.entries.remove(path).is_some() {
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
