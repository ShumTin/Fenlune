use crate::file::{self, FileError, Format, Snapshot};
use std::path::{Path, PathBuf, absolute};

pub(crate) mod images;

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

    // 恢复稿仅用原位置解析相对图片地址，保存仍须选择新文件。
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

    pub fn target(&self) -> Option<&Path> {
        self.disk.as_ref().map(|disk| disk.target.as_path())
    }

    pub(crate) fn matches_disk(&self, snapshot: &Snapshot) -> bool {
        self.disk.as_ref() == Some(snapshot)
    }

    pub fn encoding(&self) -> &'static str {
        if self.format.bom {
            "UTF-8 BOM"
        } else {
            "UTF-8"
        }
    }

    pub fn line_ending(&self) -> &'static str {
        match self.format.ending {
            file::Ending::Lf => "LF",
            file::Ending::Crlf => "CRLF",
            file::Ending::Mixed => "混合",
        }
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

    // 混合换行由界面在调用前确认，成功保存后才更新文档基线。
    pub fn save(&mut self, path: &Path) -> Result<(), FileError> {
        let path = absolute(path)?;
        let same_path = self.path.as_ref() == Some(&path);
        if same_path && !path.try_exists()? {
            return Err(FileError::Conflict);
        }
        let target = file::resolve(&path)?;
        let current = self
            .disk
            .as_ref()
            .filter(|disk| same_path || disk.target == target);
        if current.is_some() && !self.dirty() {
            return Ok(());
        }
        let bytes = self.format.encode(&self.source);
        let disk = file::write(target, bytes, current)?;
        self.disk = Some(disk);
        self.path = Some(path);
        self.origin = None;
        self.saved.get_or_insert_default().clone_from(&self.source);
        if self.mixed() {
            self.format.ending = file::Ending::Lf;
        }
        Ok(())
    }
}
