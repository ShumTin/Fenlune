use std::fs::{self, File};
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use flate2::{Compression, GzBuilder, read::GzDecoder};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

use crate::file::{self, FileError, json};

use super::policy::{Entry, Settings};

const MARKER: &str = "document.json";
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    path: PathBuf,
}

// 路径散列只用于定位目录，操作前还要核对原路径，碰撞时不合并两篇文稿。
fn key(path: &Path) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn ordinary(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    !meta.is_symlink()
}

fn directory(path: &Path) -> Result<bool, FileError> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() && ordinary(&meta) => Ok(true),
        Ok(_) => Err(json::invalid("历史目录不能是文件、链接或重解析点。")),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err.into()),
    }
}

fn ensure_directory(path: &Path) -> Result<(), FileError> {
    if !directory(path)? {
        fs::create_dir(path)?;
    }
    Ok(())
}

fn owner(dir: &Path) -> Result<Document, FileError> {
    let marker = dir.join(MARKER);
    if ordinary(&marker.symlink_metadata()?)
        && let Some((document, _)) = json::read::<Document>(&marker)?
        && document.version == FORMAT
        && dir.ends_with(key(&document.path))
    {
        return Ok(document);
    }
    Err(json::invalid("无法确认历史版本所属的文稿。"))
}

pub(super) struct Archive {
    dir: PathBuf,
}

impl Archive {
    pub fn open(root: &Path, path: &Path) -> Result<Option<Self>, FileError> {
        let dir = root.join(key(path));
        if !directory(root)? || !directory(&dir)? {
            return Ok(None);
        }
        // 首次创建标记前若写入中断，可以在确定为空的目录内重试。
        if !dir.join(MARKER).try_exists()? && fs::read_dir(&dir)?.next().is_none() {
            return Ok(None);
        }
        if owner(&dir)?.path != path {
            return Err(json::invalid("历史目录已被其他文稿占用。"));
        }
        Ok(Some(Self { dir }))
    }

    fn create(root: &Path, path: &Path) -> Result<Self, FileError> {
        if let Some(archive) = Self::open(root, path)? {
            return Ok(archive);
        }
        ensure_directory(root)?;
        let dir = root.join(key(path));
        ensure_directory(&dir)?;
        let document = Document {
            version: FORMAT,
            path: path.to_owned(),
        };
        json::save(&dir.join(MARKER), &document, None)?;
        Ok(Self { dir })
    }

    fn lock(&self) -> Result<File, FileError> {
        let file = File::open(self.dir.join(MARKER))?;
        file.try_lock().map_err(io::Error::from)?;
        Ok(file)
    }

    pub fn list(&self) -> Result<Vec<Entry>, FileError> {
        let mut entries = Vec::new();
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            if let Some(entry) = item.file_name().to_str().and_then(Entry::parse) {
                let meta = item.metadata()?;
                if meta.is_file() && ordinary(&meta) {
                    entries.push(entry);
                }
            }
        }
        entries.sort_unstable_by_key(|e| std::cmp::Reverse(e.saved));
        Ok(entries)
    }

    fn decoder(&self, entry: Entry) -> Result<GzDecoder<File>, FileError> {
        let name = entry.name();
        let path = self.dir.join(&name);
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || !ordinary(&meta) {
            return Err(json::invalid("快照不是普通文件。"));
        }
        let decoder = GzDecoder::new(File::open(path)?);
        if let Some(header) = decoder.header()
            && header.comment() == Some(b"Fenlune history v1")
            && header.filename() == Some(name.as_bytes())
        {
            return Ok(decoder);
        }
        Err(json::invalid("快照已损坏或格式不受支持。"))
    }

    pub fn read(&self, entry: Entry) -> Result<String, FileError> {
        let mut source = String::new();
        self.decoder(entry)?.read_to_string(&mut source)?;
        Ok(source)
    }

    // 按块核对最近一份快照，保存长文时不用再为旧稿分配整篇正文的空间。
    fn matches(&self, entry: Entry, source: &str) -> Result<bool, FileError> {
        let mut zip = self.decoder(entry)?;
        let mut remaining = source.as_bytes();
        let mut buffer = [0; 16 * 1024];
        loop {
            let read = zip.read(&mut buffer)?;
            if read == 0 {
                return Ok(remaining.is_empty());
            }
            let Some(rest) = remaining.strip_prefix(&buffer[..read]) else {
                return Ok(false);
            };
            remaining = rest;
        }
    }

    fn write(&self, entry: Entry, source: &str) -> Result<(), FileError> {
        let name = entry.name();
        let path = self.dir.join(&name);
        let staged = file::stage(&path, |file| {
            let mut zip = GzBuilder::new()
                .filename(name)
                .comment("Fenlune history v1")
                .write(file, Compression::fast());
            zip.write_all(source.as_bytes())?;
            zip.finish()?;
            Ok(())
        })?;
        staged.persist_noclobber(path).map_err(|err| err.error)?;
        Ok(())
    }

    fn prune(&self, entries: &[Entry], settings: Settings, now: i64) -> Result<(), FileError> {
        let keep = settings.keep(entries, now);
        for &entry in entries {
            // 目录归属、文件名和压缩头都吻合，才允许清理这一个文件。
            if !keep.contains(&entry) && self.decoder(entry).is_ok() {
                fs::remove_file(self.dir.join(entry.name()))?;
            }
        }
        Ok(())
    }
}

impl Entry {
    fn name(self) -> String {
        format!("snapshot-{}-{}.md.gz", self.start, self.saved)
    }

    fn parse(name: &str) -> Option<Self> {
        let stem = name.strip_prefix("snapshot-")?.strip_suffix(".md.gz")?;
        let (start, saved) = stem.split_once('-')?;
        let entry = Self {
            start: start.parse().ok()?,
            saved: saved.parse().ok()?,
        };
        (entry.start >= 0 && entry.saved >= entry.start && name == entry.name()).then_some(entry)
    }
}

pub(super) fn save(
    root: &Path,
    path: &Path,
    source: &str,
    settings: Settings,
    time: i64,
) -> Result<(), FileError> {
    if !settings.enabled {
        return Ok(());
    }
    let archive = Archive::create(root, path)?;
    let _lock = archive.lock()?;
    let mut entries = archive.list()?;
    let latest = entries.first().copied();
    if let Some(entry) = latest
        && archive.matches(entry, source).unwrap_or(false)
    {
        return Ok(());
    }
    let next = settings.next(time, latest);
    // 新文件写完并落盘后才清理同一段的上一份，异常退出时下次清理也能收敛。
    archive.write(next, source)?;
    entries.insert(0, next);
    archive.prune(&entries, settings, time)
}

pub(super) fn clean(root: &Path, settings: Settings, now: i64) -> Result<(), FileError> {
    if !directory(root)? {
        return Ok(());
    }
    let mut result = Ok(());
    for item in fs::read_dir(root)? {
        let dir = item?.path();
        if !dir
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            || !directory(&dir).unwrap_or(false)
            || owner(&dir).is_err()
        {
            continue;
        }
        let archive = Archive { dir };
        let Ok(_lock) = archive.lock() else { continue };
        if let Err(err) = archive
            .list()
            .and_then(|entries| archive.prune(&entries, settings, now))
        {
            result = Err(err);
        }
    }
    result
}

#[test]
fn the_201st_saved_version_prunes_only_this_documents_oldest_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("history");
    let path = dir.path().join("卷一.md");
    let other = dir.path().join("卷二.md");
    let settings = Settings::default();
    let interval = 5 * 60_000;
    save(&root, &other, "另一篇", settings, 0).unwrap();

    // 直接写入真实的压缩快照，避免准备数据时反复扫描并清理同一目录。
    let archive = Archive::create(&root, &path).unwrap();
    for number in 1..=200 {
        let saved = number * interval;
        archive
            .write(
                Entry {
                    start: saved,
                    saved,
                },
                &format!("第 {number} 份"),
            )
            .unwrap();
    }
    save(&root, &path, "第 201 份", settings, 201 * interval).unwrap();

    let kept = archive.list().unwrap();
    assert_eq!(kept.len(), 200);
    for (entry, number) in kept.into_iter().zip((2..=201).rev()) {
        assert_eq!(entry.saved, number * interval);
        assert_eq!(archive.read(entry).unwrap(), format!("第 {number} 份"));
    }
    let other = Archive::open(&root, &other).unwrap().unwrap();
    let entries = other.list().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].saved, 0);
    assert_eq!(other.read(entries[0]).unwrap(), "另一篇");
}
