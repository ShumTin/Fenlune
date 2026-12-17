use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use tempfile::Builder;

use crate::file::{self, Ending, Format};

const PREFIX: &str = "draft-";
const RANDOM: usize = 16;
const HEADER: &str = "Fenlune 1";

pub(super) struct Draft {
    pub label: String,
    pub source: String,
    pub caret: usize,
    pub format: Format,
}

impl Draft {
    // 前六行是固定版本的元数据，之后是完整 UTF-8 正文，保留空行与末尾换行。
    fn encode(self) -> Vec<u8> {
        let ending = match self.format.ending {
            Ending::Lf => "LF",
            Ending::Crlf => "CRLF",
            Ending::Mixed => "mixed",
        };
        let mut data = format!(
            "{HEADER}\n{}\n{}\n{}\n{ending}\n{}\n",
            self.label,
            self.caret,
            self.format.bom,
            self.source.len()
        )
        .into_bytes();
        data.extend_from_slice(self.source.as_bytes());
        data
    }

    fn decode(data: &str) -> Option<Self> {
        let mut fields = data.splitn(7, '\n');
        if fields.next()? != HEADER {
            return None;
        }
        let label = fields.next()?;
        let caret = fields.next()?.parse().ok()?;
        let bom = fields.next()?.parse().ok()?;
        let ending = match fields.next()? {
            "LF" => Ending::Lf,
            "CRLF" => Ending::Crlf,
            "mixed" => Ending::Mixed,
            _ => return None,
        };
        let bytes = fields.next()?.parse::<usize>().ok()?;
        let source = fields.next()?;
        if label.is_empty()
            || label.chars().any(char::is_control)
            || source.len() != bytes
            || !source.is_char_boundary(caret)
        {
            return None;
        }
        Some(Self {
            label: label.to_owned(),
            source: source.to_owned(),
            caret,
            format: Format { bom, ending },
        })
    }
}

// 正文会被原子替换，独立的锁文件始终不换。进程终止后由系统释放锁。
pub(super) struct Slot {
    path: PathBuf,
    _lock: File,
}

impl Slot {
    pub fn create(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let lock = Builder::new()
            .prefix(PREFIX)
            .rand_bytes(RANDOM)
            .suffix(".lock")
            .tempfile_in(dir)?;
        lock.as_file().try_lock()?;
        let path = lock.path().with_extension("draft");
        if path.try_exists()? {
            return Err(ErrorKind::AlreadyExists.into());
        }
        let (file, _) = lock.keep()?;
        Ok(Self { path, _lock: file })
    }

    pub fn write(&self, draft: Draft) -> bool {
        file::write(self.path.clone(), draft.encode(), None).is_ok()
    }

    pub fn clear(&self) -> io::Result<()> {
        if let Err(err) = fs::remove_file(&self.path)
            && err.kind() != ErrorKind::NotFound
        {
            return Err(err);
        }
        fs::remove_file(self.path.with_extension("lock"))
    }

    fn claim(path: PathBuf) -> io::Result<Option<Self>> {
        let guard = path.with_extension("lock");
        if !guard.symlink_metadata()?.is_file() {
            return Ok(None);
        }
        let file = File::options().read(true).write(true).open(guard)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { path, _lock: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(err)) => Err(err),
        }
    }
}

pub(super) struct Pending {
    pub slot: Slot,
    pub draft: Draft,
    pub modified: SystemTime,
}

fn read(entry: fs::DirEntry) -> io::Result<Option<Pending>> {
    let name = entry.file_name();
    let Some(id) = name
        .to_str()
        .and_then(|s| s.strip_prefix(PREFIX))
        .and_then(|s| s.strip_suffix(".draft"))
    else {
        return Ok(None);
    };
    if id.len() != RANDOM
        || !id.bytes().all(|b| b.is_ascii_alphanumeric())
        || !entry.file_type()?.is_file()
    {
        return Ok(None);
    }
    let Some(slot) = Slot::claim(entry.path())? else {
        return Ok(None);
    };
    let data = fs::read_to_string(&slot.path)?;
    let draft = Draft::decode(&data).ok_or(ErrorKind::InvalidData)?;
    let modified = slot.path.metadata()?.modified()?;
    Ok(Some(Pending {
        slot,
        draft,
        modified,
    }))
}

pub(super) fn scan(dir: &Path) -> Vec<Pending> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    // 每份副本独立读取，损坏或暂时不可读的文件留在原处。
    let mut drafts: Vec<_> = entries
        .filter_map(|e| e.and_then(read).ok().flatten())
        .collect();
    drafts.sort_by_key(|d| d.modified);
    drafts
}
