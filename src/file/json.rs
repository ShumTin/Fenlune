use std::fs;
use std::io::{self, Read};
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{FileError, Snapshot, resolve, write};

const LIMIT: u64 = 32 * 1024 * 1024;

pub(crate) fn invalid(reason: impl Into<String>) -> FileError {
    io::Error::new(io::ErrorKind::InvalidData, reason.into()).into()
}

fn snapshot(path: &Path) -> Result<Option<Snapshot>, FileError> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(invalid("本机记录不是普通文件或已超出大小限制。"));
    }
    let target = fs::canonicalize(path)?;
    let mut bytes = Vec::new();
    fs::File::open(&target)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid("本机记录已超出大小限制。"));
    }
    Ok(Some(Snapshot::from_bytes(target, bytes)))
}

pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<(T, Snapshot)>, FileError> {
    let Some(disk) = snapshot(path)? else {
        return Ok(None);
    };
    let raw = disk.bytes();
    let bytes = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let data = serde_json::from_slice(bytes).map_err(|err| {
        invalid(format!(
            "JSON 格式无效，第 {} 行第 {} 列。",
            err.line(),
            err.column()
        ))
    })?;
    Ok(Some((data, disk)))
}

pub(crate) fn save(
    path: &Path,
    data: &impl Serialize,
    original: Option<&Snapshot>,
) -> Result<(), FileError> {
    let mut text = serde_json::to_string_pretty(data)
        .map_err(|_| invalid("无法将本机记录写成 UTF-8 JSON。"))?;
    text.push('\n');
    if text.len() as u64 > LIMIT {
        return Err(invalid("本机记录已超出大小限制。"));
    }
    // 沿用文稿保存的临时文件、原子替换和外部修改检查。首次写入不覆盖已有文件。
    write(resolve(path)?, text.into(), original)?;
    Ok(())
}
