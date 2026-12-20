use crate::file::{self, FileError, Format, Snapshot};
use std::path::{Path, PathBuf, absolute};

pub(crate) mod images;

pub(crate) struct SavePath {
    pub path: PathBuf,
    destination: Option<file::Destination>,
}

impl SavePath {
    pub(crate) fn overwrite(path: PathBuf, disk: Snapshot) -> Self {
        Self {
            path,
            destination: Some(file::Destination::existing(disk)),
        }
    }
}

pub(crate) struct Document {
    pub source: String,
    pub path: Option<PathBuf>,
    origin: Option<PathBuf>,
    saved: Option<String>,
    format: Format,
    disk: Option<Snapshot>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            source: String::new(),
            path: None,
            origin: None,
            saved: Some(String::new()),
            format: Format::default(),
            disk: None,
        }
    }
}

impl Document {
    pub fn open(path: &Path) -> Result<Self, FileError> {
        let path = absolute(path)?;
        let disk = Snapshot::read(&path)?;
        let (source, format) = disk.decode()?;
        Ok(Self {
            saved: Some(source.clone()),
            source,
            path: Some(path),
            origin: None,
            format,
            disk: Some(disk),
        })
    }

    // 恢复稿没有可覆盖的磁盘基线。即便正文被清空，也要等用户保存或明确放弃。
    pub fn recovered(source: String, format: Format, origin: Option<PathBuf>) -> Self {
        Self {
            source,
            path: None,
            origin,
            saved: None,
            format,
            disk: None,
        }
    }

    // 原位置只能用于定位资源和建议另存位置，不能作为可直接覆盖的目标。
    pub(crate) fn recovery_origin(&self) -> Option<&Path> {
        self.origin.as_deref()
    }

    pub(crate) fn image_base(&self) -> Option<&Path> {
        self.path.as_deref().or(self.origin.as_deref())
    }

    pub(crate) fn editor_parts(&mut self) -> (&mut String, Option<&Path>) {
        (
            &mut self.source,
            self.path.as_deref().or(self.origin.as_deref()),
        )
    }

    pub fn format(&self) -> Format {
        self.format
    }

    pub fn dirty(&self) -> bool {
        self.saved.as_ref() != Some(&self.source)
    }

    pub fn mark_restored(&mut self) {
        // 用已保存的版本覆盖未保存修改时也需要用户确认，磁盘基线仍用于外部冲突检查。
        if !self.dirty() {
            self.saved = None;
        }
    }

    pub fn target(&self) -> Option<&Path> {
        self.disk.as_ref().map(|disk| disk.target.as_path())
    }

    pub(crate) fn matches_disk(&self, snapshot: &Snapshot) -> bool {
        self.disk.as_ref() == Some(snapshot)
    }

    pub fn encoding(&self) -> &'static str {
        self.format.encoding()
    }

    pub fn line_ending(&self) -> &'static str {
        self.format.line_ending()
    }

    pub fn mixed(&self) -> bool {
        self.format.ending == file::Ending::Mixed
    }

    pub fn rename(&mut self, path: PathBuf) -> Result<(), FileError> {
        let from = self.path.as_ref().ok_or(FileError::Conflict)?;
        let disk = self.disk.as_mut().ok_or(FileError::Conflict)?;
        disk.rename(from, &path)?;
        self.path = Some(path);
        Ok(())
    }

    pub fn prepare_save(&self, path: &Path) -> Result<SavePath, FileError> {
        let path = absolute(path)?;
        let destination = if self.path.as_ref() == Some(&path) {
            None
        } else {
            let target = file::resolve(&path)?;
            if self.target() == Some(&target) {
                None
            } else {
                Some(file::Destination::capture(target)?)
            }
        };
        Ok(SavePath { path, destination })
    }

    #[cfg(test)]
    pub fn save(&mut self, path: &Path) -> Result<(), FileError> {
        self.save_to(&self.prepare_save(path)?)
    }

    pub fn will_write(&self, save: &SavePath) -> bool {
        save.destination.is_some() || self.dirty()
    }

    // 混合换行由界面在调用前确认，成功保存后才更新文档基线。
    pub fn save_to(&mut self, save: &SavePath) -> Result<(), FileError> {
        let path = &save.path;
        let disk = if let Some(destination) = &save.destination {
            destination.write(path, self.format.encode(&self.source))?
        } else {
            if !path.try_exists()? {
                return Err(FileError::Conflict);
            }
            if !self.will_write(save) {
                return Ok(());
            }
            let current = self.disk.as_ref().ok_or(FileError::Conflict)?;
            file::write(
                file::resolve(path)?,
                self.format.encode(&self.source),
                Some(current),
            )?
        };
        self.disk = Some(disk);
        self.path = Some(path.clone());
        self.origin = None;
        self.saved.get_or_insert_default().clone_from(&self.source);
        if self.mixed() {
            self.format.ending = file::Ending::Lf;
        }
        Ok(())
    }
}
