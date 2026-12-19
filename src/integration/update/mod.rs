use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use tempfile::{Builder, TempDir};
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_READ};

use crate::Edition;

use super::crypto::digest;
use super::setup::writable;
use super::{executable, registered_exe, same_path};

pub use self::download::check;
use self::release::{PACKAGE_LIMIT, Package};
pub use self::release::{Release, project_page, releases_page};
pub use self::restart::{apply, take_result};

mod download;
mod release;
mod restart;
#[cfg(test)]
mod tests;

const HELPER: &str = "apply.exe";
const PAYLOAD: &str = "package.exe";
const PREFIX: &str = "fenlune-";
const RANDOM: usize = 16;

pub struct Ready {
    pub version: String,
    package: Package,
    folder: TempDir,
    target: PathBuf,
    original: String,
}

fn edition_of(path: &Path) -> io::Result<Edition> {
    if let Some(installed) = registered_exe()? {
        let installed = executable(&installed).map_err(io::Error::other)?;
        if same_path(path, &installed)? {
            return Ok(Edition::Installed);
        }
    }
    Ok(Edition::Portable)
}

fn ordinary(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other("更新位置包含链接，请手动更新。"));
    }
    Ok(())
}

fn locked(path: &Path, limit: usize) -> io::Result<(File, Vec<u8>)> {
    ordinary(path)?;
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::Error::other("更新文件大小异常。"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.read_to_end(&mut bytes)?;
    Ok((file, bytes))
}

fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

impl Release {
    pub fn stage(
        self,
        root: &Path,
        edition: Edition,
        cancel: &AtomicBool,
        progress: impl Fn(usize, usize),
    ) -> io::Result<Ready> {
        if !cfg!(target_arch = "x86_64") {
            return Err(io::Error::other("此构建不适用 Windows x64 更新包。"));
        }
        let target = executable(&env::current_exe()?).map_err(io::Error::other)?;
        if edition_of(&target)? != edition {
            return Err(io::Error::other("安装记录已改变，请重启后重新检查。"));
        }
        let (url, package) = self.package(edition)?;
        let location = target
            .parent()
            .ok_or_else(|| io::Error::other("程序路径无效。"))?;
        writable(location).map_err(|_| io::Error::other("程序目录不可写，请改用手动更新。"))?;
        let updates = root.join("updates");
        writable(&updates)?;
        let bytes = download::download(url, &package, cancel, progress)?;
        if cancel.load(Ordering::Acquire) {
            return Err(io::Error::other("已取消更新。"));
        }
        let folder = Builder::new()
            .prefix(PREFIX)
            .rand_bytes(RANDOM)
            .tempdir_in(&updates)?;
        let (_, program) = locked(&target, PACKAGE_LIMIT)?;
        let original = digest(&program)?;
        save(&folder.path().join(PAYLOAD), &bytes)?;
        save(&folder.path().join(HELPER), &program)?;
        Ok(Ready {
            version: self.version,
            package,
            folder,
            target,
            original,
        })
    }
}

impl Ready {
    pub fn install_on_exit(self) -> io::Result<()> {
        let helper = self.folder.path().join(HELPER);
        // 从校验直到启动始终持有禁止改写和删除的句柄。
        let (_guard, bytes) = locked(&helper, PACKAGE_LIMIT)?;
        if digest(&bytes)? != self.original {
            return Err(io::Error::other("临时更新程序已改变，请重新检查更新。"));
        }
        Command::new(&helper)
            .arg("--fenlune-apply")
            .arg(&self.target)
            .arg(&self.version)
            .arg(&self.package.name)
            .arg(self.package.size.to_string())
            .arg(&self.package.sha256)
            .current_dir(self.folder.path())
            .spawn()?;
        // 从此刻开始，临时目录的清理由下次启动的应用接手。
        let _ = self.folder.keep();
        Ok(())
    }
}
