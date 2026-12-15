use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[derive(Debug)]
pub(crate) enum FileError {
    InvalidUtf8,
    AlreadyOpen,
    Conflict,
    Io(io::Error),
}

impl FileError {
    pub fn is_conflict(&self) -> bool {
        matches!(self, Self::Conflict)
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
            Self::Conflict => {
                f.write_str("原文件已被其他程序修改、移动或删除。为避免覆盖，请另存为其他文件。")
            }
            Self::Io(error) => write!(f, "文件操作失败。{error}"),
        }
    }
}

#[derive(Default, PartialEq)]
pub(crate) enum Ending {
    #[default]
    Lf,
    Crlf,
    Mixed,
}

#[derive(Default)]
pub(crate) struct Format {
    pub bom: bool,
    pub ending: Ending,
}

impl Format {
    pub fn encode(&self, source: &str) -> Vec<u8> {
        let mut text = String::with_capacity(source.len());
        if self.bom {
            text.push('\u{feff}');
        }
        if self.ending == Ending::Crlf {
            text.push_str(&source.replace('\n', "\r\n"));
        } else {
            text.push_str(source);
        }
        text.into_bytes()
    }
}

// 磁盘基线保留原始字节，能发现仅有 BOM 或换行方式不同的外部改动。
pub(crate) struct Snapshot {
    pub target: PathBuf,
    bytes: Vec<u8>,
}

impl Snapshot {
    pub fn read(path: &Path) -> io::Result<Self> {
        let target = fs::canonicalize(path)?;
        let bytes = fs::read(&target)?;
        Ok(Self { target, bytes })
    }

    pub fn decode(&self) -> Result<(String, Format), FileError> {
        let text = str::from_utf8(&self.bytes).map_err(|_| FileError::InvalidUtf8)?;
        let body = text.strip_prefix('\u{feff}');
        let bom = body.is_some();
        let text = body.unwrap_or(text);
        let ending = if !text.contains('\r') {
            Ending::Lf
        } else if text.split("\r\n").all(|line| !line.contains(['\n', '\r'])) {
            Ending::Crlf
        } else {
            Ending::Mixed
        };
        let source = match ending {
            Ending::Lf => text.to_owned(),
            Ending::Crlf => text.replace("\r\n", "\n"),
            Ending::Mixed => text.replace("\r\n", "\n").replace('\r', "\n"),
        };
        Ok((source, Format { bom, ending }))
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
        Ok(bytes) if bytes == original.bytes => Ok(()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Err(FileError::Conflict),
    }
}

pub(crate) fn write(
    target: PathBuf,
    bytes: Vec<u8>,
    original: Option<&Snapshot>,
) -> Result<Snapshot, FileError> {
    let dir = target
        .parent()
        .ok_or(io::Error::from(io::ErrorKind::InvalidInput))?;
    let exists = original.is_some() || target.try_exists()?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(&bytes)?;
    temp.as_file().sync_all()?;

    // 在替换前最后一次比对，另存为全新文件时也不能覆盖并发创建的文件。
    if let Some(original) = original {
        verify(&target, original)?;
    }
    if exists {
        temp.persist(&target).map_err(|error| error.error)?;
    } else {
        temp.persist_noclobber(&target)
            .map_err(|error| error.error)?;
    }
    Ok(Snapshot { target, bytes })
}

#[cfg(test)]
mod tests;
