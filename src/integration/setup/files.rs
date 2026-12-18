use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr::null;

use tempfile::{NamedTempFile, TempDir, tempdir_in};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALGORITHM, CryptHashCertificate2};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

use crate::integration::rename_file;

pub(super) fn writable(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("请选择普通本机文件夹。"));
    }
    let mut probe = NamedTempFile::new_in(path)?;
    probe.write_all(b"Fenlune")?;
    probe.close()
}

fn digest(bytes: &[u8]) -> io::Result<String> {
    let mut hash = [0u8; 32];
    let mut size = hash.len() as u32;
    let ok = unsafe {
        CryptHashCertificate2(
            BCRYPT_SHA256_ALGORITHM,
            0,
            null(),
            bytes.as_ptr(),
            bytes.len() as u32,
            hash.as_mut_ptr(),
            &mut size,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut hex = String::with_capacity(64);
    for byte in hash {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    Ok(hex)
}

fn matches(path: &Path, expected: &str) -> io::Result<bool> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.len() > 32 * 1024 * 1024
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return Ok(false);
    }
    Ok(digest(&fs::read(path)?)? == expected)
}

struct Replaced {
    target: PathBuf,
    backup: Option<TempDir>,
    written: Option<String>,
}

#[derive(Default)]
pub(super) struct Files(Vec<Replaced>);

impl Files {
    fn reserve(&mut self, path: &Path, owner: Option<&str>) -> io::Result<()> {
        let mut backup = None;
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("目标路径无效。"))?;
        if path.try_exists()? {
            let conflict = || io::Error::other("同名文件不属于本次安装，已保留原文件。");
            let expected = owner.ok_or_else(conflict)?;
            if !matches(path, expected)? {
                return Err(conflict());
            }
            // 已运行的程序和其他进程占用的目标都必须先释放。
            fs::File::options()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(path)?;
            let dir = tempdir_in(parent)?;
            rename_file(path, &dir.path().join("original"))?;
            backup = Some(dir);
        }
        self.0.push(Replaced {
            target: path.to_owned(),
            backup,
            written: None,
        });
        Ok(())
    }

    pub fn replace(
        &mut self,
        path: &Path,
        source: &Path,
        owner: Option<&str>,
    ) -> io::Result<String> {
        let bytes = fs::read(source)?;
        if bytes.is_empty() || bytes.len() > 32 * 1024 * 1024 {
            return Err(io::Error::other("安装文件大小异常。"));
        }
        let hash = digest(&bytes)?;
        self.reserve(path, owner)?;
        let mut temp = NamedTempFile::new_in(path.parent().unwrap())?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(path).map_err(|err| err.error)?;
        self.0.last_mut().unwrap().written = Some(hash.clone());
        Ok(hash)
    }

    pub fn retire(&mut self, path: &Path, hash: &str) -> io::Result<()> {
        // 用户替换过的文件已经不归安装程序所有。
        if path.try_exists()? && matches(path, hash)? {
            self.reserve(path, Some(hash))?;
        }
        Ok(())
    }

    pub fn commit(mut self) {
        self.0.clear();
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for entry in self.0.drain(..).rev() {
            if let Some(hash) = &entry.written
                && matches(&entry.target, hash).unwrap_or(false)
            {
                let _ = fs::remove_file(&entry.target);
            }
            if let Some(backup) = entry.backup
                && rename_file(&backup.path().join("original"), &entry.target).is_err()
            {
                // 并发写入占用原位置时仍保留旧文件，不能清理掉唯一副本。
                let _ = backup.keep();
            }
        }
    }
}
