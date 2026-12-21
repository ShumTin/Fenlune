#[cfg(windows)]
use fenlune::integration::rename_file;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

mod export;
pub(crate) mod json;
mod local;
mod text;
pub(crate) mod trash;

pub(crate) use export::{Control, Export, Rendered, StagedExport};
pub(crate) use fenlune::local_path;
pub(crate) use local::{local_entry, local_reference};
pub(crate) use text::Text;

pub(crate) fn check_directory(dir: &Path) -> Result<(), &'static str> {
    if !local_path(dir) || !dir.is_dir() {
        return Err("请选择本机上可用的文件夹。");
    }
    let Some(text) = dir.to_str() else {
        return Err("文件夹名称无法写入 UTF-8 配置。");
    };
    if text.trim() != text || text.contains(['\r', '\n']) {
        return Err("文件夹路径不能以空白结尾或包含换行符。");
    }
    Ok(())
}

// 同名文稿只补足能区分来源的最短路径，普通文件仍只显示文件名。
pub(crate) fn list_path<'a, 'b>(
    path: &'a Path,
    paths: impl Iterator<Item = &'b Path> + Clone,
) -> &'a Path {
    for prefix in path.ancestors().skip(1) {
        let label = path.strip_prefix(prefix).unwrap_or(path);
        if !paths
            .clone()
            .any(|other| other.ends_with(label) && other != path)
        {
            return label;
        }
    }
    path
}

pub(crate) fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["md", "markdown", "mdown"]
            .iter()
            .any(|suffix| ext.eq_ignore_ascii_case(suffix))
    })
}

#[derive(Debug)]
pub(crate) enum FileError {
    InvalidUtf8,
    AlreadyOpen,
    InvalidName,
    NameTaken,
    Conflict,
    Changed(Snapshot),
    Io(io::Error),
}

impl FileError {
    pub fn is_conflict(&self) -> bool {
        matches!(self, Self::Conflict | Self::Changed(_))
    }
}

impl From<io::Error> for FileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 => f.write_str("无法打开此文件，请先将文件转换为 UTF-8 编码。"),
            Self::AlreadyOpen => f.write_str("目标文件已在另一个标签中打开，请选择其他路径。"),
            Self::InvalidName => f.write_str("请输入有效的文件名，不能包含路径或文件名禁用字符。"),
            Self::NameTaken => f.write_str("该名称已被使用，请换一个名称。"),
            Self::Conflict | Self::Changed(_) => {
                f.write_str("原文件已被其他程序修改、移动或删除。为避免覆盖，请另存为其他文件。")
            }
            Self::Io(error) => write!(f, "文件操作失败。{error}"),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Ending {
    #[default]
    Lf,
    Crlf,
    Mixed,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Format {
    pub bom: bool,
    pub ending: Ending,
}

impl Format {
    pub fn encoding(&self) -> &'static str {
        if self.bom { "UTF-8 BOM" } else { "UTF-8" }
    }

    pub fn line_ending(&self) -> &'static str {
        match self.ending {
            Ending::Lf => "LF",
            Ending::Crlf => "CRLF",
            Ending::Mixed => "混合",
        }
    }

    pub fn encode(&self, source: &Text) -> Text {
        if !self.bom && self.ending != Ending::Crlf {
            return source.clone();
        }
        let extra = if self.ending == Ending::Crlf {
            source.matches('\n').count()
        } else {
            0
        };
        let mut text = String::with_capacity(source.len() + 3 * usize::from(self.bom) + extra);
        if self.bom {
            text.push('\u{feff}');
        }
        if extra > 0 {
            let mut lines = source.split('\n');
            text.push_str(lines.next().unwrap());
            for line in lines {
                text.push_str("\r\n");
                text.push_str(line);
            }
        } else {
            text.push_str(source);
        }
        text.into()
    }
}

// 磁盘基线保留原始字节，能发现仅有 BOM 或换行方式不同的外部改动。
#[derive(Debug, PartialEq)]
pub(crate) struct Snapshot {
    pub target: PathBuf,
    content: Content,
}

#[derive(Debug, PartialEq)]
enum Content {
    Utf8(Text),
    Binary(Vec<u8>),
}

impl Snapshot {
    fn from_bytes(target: PathBuf, bytes: Vec<u8>) -> Self {
        let content = match String::from_utf8(bytes) {
            Ok(text) => Content::Utf8(text.into()),
            Err(err) => Content::Binary(err.into_bytes()),
        };
        Self { target, content }
    }

    fn bytes(&self) -> &[u8] {
        match &self.content {
            Content::Utf8(text) => text.as_bytes(),
            Content::Binary(bytes) => bytes,
        }
    }

    pub fn read(path: &Path) -> io::Result<Self> {
        let target = fs::canonicalize(path)?;
        let bytes = fs::read(&target)?;
        Ok(Self::from_bytes(target, bytes))
    }

    pub fn rename(&mut self, from: &Path, to: &Path) -> Result<(), FileError> {
        let target = resolve(from)?;
        verify(&target, self)?;
        // 打开的是符号链接时只移动链接本身，保存仍需指向原目标。
        let linked = fs::symlink_metadata(from)?.is_symlink();
        let renamed = target.with_file_name(to.file_name().ok_or(FileError::InvalidName)?);
        match rename_file(from, to) {
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                return Err(FileError::NameTaken);
            }
            result => result?,
        }
        if !linked {
            self.target = renamed;
        }
        Ok(())
    }

    pub(crate) fn is_text(&self) -> bool {
        matches!(&self.content, Content::Utf8(text) if !text.as_bytes().contains(&0))
    }

    // 只在判断未保存修改时按打开时的格式比较。外部冲突检查始终核对全部原始字节。
    pub fn matches_text(&self, source: &str, format: Format) -> bool {
        let mut bytes = self.bytes();
        if format.bom {
            let Some(body) = bytes.strip_prefix("\u{feff}".as_bytes()) else {
                return false;
            };
            bytes = body;
        }
        if format.ending == Ending::Lf {
            return bytes == source.as_bytes();
        }
        if format.ending == Ending::Mixed && source.contains('\r') {
            return false;
        }
        // 逐行核对换行符，不再为 CRLF 或混合换行临时编码整篇文稿。
        for part in source.split_inclusive('\n') {
            let Some(line) = part.strip_suffix('\n') else {
                return bytes == part.as_bytes();
            };
            let Some(rest) = bytes.strip_prefix(line.as_bytes()) else {
                return false;
            };
            bytes = match rest {
                [b'\r', b'\n', tail @ ..] => tail,
                [b'\r' | b'\n', tail @ ..] if format.ending == Ending::Mixed => tail,
                _ => return false,
            };
        }
        bytes.is_empty()
    }

    pub fn decode(&self) -> Result<(Text, Format), FileError> {
        let Content::Utf8(raw) = &self.content else {
            return Err(FileError::InvalidUtf8);
        };
        let body = raw.strip_prefix('\u{feff}');
        let bom = body.is_some();
        let text = body.unwrap_or(raw);
        let ending = if !text.contains('\r') {
            Ending::Lf
        } else if text.split("\r\n").all(|line| !line.contains(['\n', '\r'])) {
            Ending::Crlf
        } else {
            Ending::Mixed
        };
        let source = match ending {
            Ending::Lf if !bom => raw.clone(),
            Ending::Lf => text.into(),
            Ending::Crlf => text.replace("\r\n", "\n").into(),
            Ending::Mixed => text.replace("\r\n", "\n").replace('\r', "\n").into(),
        };
        Ok((source, Format { bom, ending }))
    }
}

#[cfg(not(windows))]
fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::symlink_metadata(to) {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        Err(err) => Err(err),
    }
}

// 跟随已有链接，避免用临时文件覆盖链接本身。新文件先解析其父目录。
pub(crate) fn resolve(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
                return Err(error);
            };
            Ok(fs::canonicalize(dir)?.join(name))
        }
        result => result,
    }
}

fn verify(target: &Path, original: &Snapshot) -> Result<(), FileError> {
    if original.target != target {
        return Err(FileError::Conflict);
    }
    match fs::read(target) {
        Ok(bytes) if bytes == original.bytes() => Ok(()),
        // 把冲突时实际读到的版本交给确认框，用户决定后还要逐字节比对。
        Ok(bytes) => Err(FileError::Changed(Snapshot::from_bytes(
            target.to_owned(),
            bytes,
        ))),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Err(FileError::Conflict),
    }
}

#[cfg(test)]
pub(crate) fn export(
    path: &Path,
    extension: &str,
    render: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    Export::prepare(path, extension)?
        .stage(&render()?)?
        .commit()
}

// 保留用户选定目标时的状态，等待确认或渲染期间出现的文件也不能被覆盖。
pub(crate) struct Destination {
    target: PathBuf,
    original: Option<Snapshot>,
}

impl Destination {
    pub(crate) fn existing(snapshot: Snapshot) -> Self {
        Self {
            target: snapshot.target.clone(),
            original: Some(snapshot),
        }
    }

    pub fn capture(target: PathBuf) -> io::Result<Self> {
        let original = match Snapshot::read(&target) {
            Ok(snapshot) => Some(snapshot),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self { target, original })
    }

    pub fn write(&self, path: &Path, text: Text) -> Result<Snapshot, FileError> {
        if resolve(path)? != self.target {
            return Err(FileError::Conflict);
        }
        write(self.target.clone(), text, self.original.as_ref())
    }
}

pub(crate) fn stage(
    target: &Path,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<NamedTempFile> {
    let dir = target
        .parent()
        .ok_or(io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut temp = NamedTempFile::new_in(dir)?;
    fill(temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    Ok(temp)
}

// 窗口、会话及自动恢复数据由程序管理，不在重写前读取整个旧副本。
pub(crate) fn store(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let exists = target.try_exists()?;
    let temp = stage(target, |file| file.write_all(bytes))?;
    if exists {
        temp.persist(target).map_err(|error| error.error)?;
    } else {
        temp.persist_noclobber(target)
            .map_err(|error| error.error)?;
    }
    Ok(())
}

pub(crate) fn write(
    target: PathBuf,
    text: Text,
    original: Option<&Snapshot>,
) -> Result<Snapshot, FileError> {
    let temp = stage(&target, |file| file.write_all(text.as_bytes()))?;
    commit(temp, &target, original)?;
    Ok(Snapshot {
        target,
        content: Content::Utf8(text),
    })
}

fn commit(
    temp: NamedTempFile,
    target: &Path,
    original: Option<&Snapshot>,
) -> Result<(), FileError> {
    if let Some(original) = original {
        verify(target, original)?;
        temp.persist(target).map_err(|error| error.error)?;
    } else if let Err(error) = temp.persist_noclobber(target) {
        if error.error.kind() == io::ErrorKind::AlreadyExists || target.try_exists()? {
            return Err(FileError::Conflict);
        }
        return Err(error.error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
