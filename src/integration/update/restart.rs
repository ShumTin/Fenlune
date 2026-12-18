use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

use crate::Edition;
use crate::integration::crypto::digest;
use crate::integration::{executable, same_path};

use super::release::{PACKAGE_LIMIT, Package, VERSION, newer};
use super::{HELPER, PAYLOAD, PREFIX, RANDOM, edition_of, locked, ordinary, save};

const RESULT: &str = "result.json";

#[derive(Deserialize, Serialize)]
struct Receipt {
    target: PathBuf,
    version: String,
    outcome: Outcome,
}

#[derive(Deserialize, Serialize)]
enum Outcome {
    Applied,
    Skipped,
    Failed(String),
}

fn job(root: &Path, name: &str) -> io::Result<PathBuf> {
    if !name
        .strip_prefix(PREFIX)
        .is_some_and(|s| s.len() == RANDOM && s.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(io::Error::other("更新任务名称无效。"));
    }
    let updates = root.join("updates");
    let path = updates.join(name);
    ordinary(&updates)?;
    ordinary(&path)?;
    Ok(path)
}

fn wait_until_unused(target: &Path, deadline: Instant) -> io::Result<()> {
    loop {
        // 只等当前路径的程序释放文件，不按同名进程关窗，也不影响另一份便携版。
        match File::options()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(target)
        {
            Ok(_) => return Ok(()),
            Err(err)
                if matches!(err.raw_os_error(), Some(32 | 33)) && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(250));
            }
            Err(err) => {
                return Err(io::Error::other(format!(
                    "请关闭此版本的所有窗口，确认目录可写后重试。{err}"
                )));
            }
        }
    }
}

fn replace_portable(target: &Path, bytes: &[u8]) -> io::Result<()> {
    // 在程序所在的卷上完整写入后一次替换，始终保留用户指定的文件名。
    let mut temp = NamedTempFile::new_in(target.parent().unwrap())?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(target).map_err(|e| e.error)?;
    Ok(())
}

fn install(package: &Path, version: &str) -> io::Result<()> {
    let status = Command::new(package)
        .arg("/S")
        .arg(format!("/FENLUNEUPDATE={version}"))
        .current_dir(package.parent().unwrap())
        .status()?;
    if !status.success() {
        return Err(io::Error::other(
            "安装程序未完成。请检查可用空间、目录权限和文件占用。",
        ));
    }
    Ok(())
}

fn deploy(
    target: &Path,
    folder: &Path,
    version: &str,
    package: &Package,
    edition: Edition,
) -> io::Result<Outcome> {
    if !newer(VERSION, version) {
        return Err(io::Error::other("更新版本无效。"));
    }
    package.validate(version, edition)?;
    let updates = folder.parent().unwrap();
    let id = digest(target.to_string_lossy().to_lowercase().as_bytes())?;
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(updates.join(format!("{id}.lock")))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(Outcome::Skipped),
        Err(fs::TryLockError::Error(error)) => return Err(error),
    }
    wait_until_unused(target, Instant::now() + Duration::from_secs(300))?;
    let original = digest(&locked(&folder.join(HELPER), PACKAGE_LIMIT)?.1)?;
    if edition_of(target)? != edition || digest(&locked(target, PACKAGE_LIMIT)?.1)? != original {
        return Err(io::Error::other("原程序或安装记录已改变，请重新检查更新。"));
    }
    let path = folder.join(PAYLOAD);
    // 沿用下载时从 GitHub 读取的摘要，直到安装结束一直禁止改写或删除更新包。
    let (_guard, bytes) = locked(&path, PACKAGE_LIMIT)?;
    package.check(&bytes)?;
    match edition {
        Edition::Portable => replace_portable(target, &bytes)?,
        Edition::Installed => install(&path, version)?,
    }
    Ok(Outcome::Applied)
}

pub fn apply(args: &[OsString]) -> io::Result<()> {
    let invalid = || io::Error::other("更新参数无效。");
    let [path, version, name, size, hash] = args else {
        return Err(invalid());
    };
    let version = version.to_str().ok_or_else(invalid)?;
    let package = Package {
        name: name.to_str().ok_or_else(invalid)?.into(),
        size: size
            .to_str()
            .and_then(|s| s.parse().ok())
            .ok_or_else(invalid)?,
        sha256: hash.to_str().ok_or_else(invalid)?.into(),
    };
    let helper = executable(&env::current_exe()?).map_err(io::Error::other)?;
    let target = executable(Path::new(path)).map_err(io::Error::other)?;
    let folder = helper.parent().ok_or_else(invalid)?;
    let id = folder
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    let edition = edition_of(&target)?;
    let root = match edition {
        Edition::Installed => target.parent().unwrap().join("data"),
        Edition::Portable => {
            PathBuf::from(env::var_os("LOCALAPPDATA").ok_or_else(invalid)?).join("Fenlune")
        }
    };
    if helper.file_name().unwrap() != HELPER
        || target.starts_with(folder)
        || !same_path(&job(&root, id)?, folder)?
    {
        return Err(io::Error::other("更新任务与程序的数据目录不符。"));
    }
    let outcome = deploy(&target, folder, version, &package, edition)
        .unwrap_or_else(|e| Outcome::Failed(e.to_string()));
    let receipt = Receipt {
        target,
        version: version.into(),
        outcome,
    };
    save(&folder.join(RESULT), &serde_json::to_vec(&receipt)?)?;
    Ok(())
}

fn collect(folder: &Path, target: &Path, current: &str) -> Option<String> {
    let (_, result) = locked(&folder.join(RESULT), 16 * 1024).ok()?;
    let receipt: Receipt = serde_json::from_slice(&result).ok()?;
    if !same_path(target, &receipt.target).ok()? {
        return None;
    }
    // 仅清理已结束且属于本程序的任务文件，不递归删除目录里的未知内容。
    for name in [PAYLOAD, HELPER] {
        if let Err(error) = fs::remove_file(folder.join(name))
            && error.kind() != io::ErrorKind::NotFound
        {
            return None;
        }
    }
    fs::remove_file(folder.join(RESULT)).ok()?;
    let _ = fs::remove_dir(folder);
    match receipt.outcome {
        Outcome::Applied if current == receipt.version => Some(format!("已更新至 {current}。")),
        Outcome::Applied => Some(format!(
            "未能确认更新版本，当前为 {current}。请重新检查更新。"
        )),
        Outcome::Failed(message) => Some(format!("更新未完成。{message}")),
        Outcome::Skipped => None,
    }
}

pub fn take_result(root: &Path) -> Option<String> {
    let target = executable(&env::current_exe().ok()?).ok()?;
    let entries = fs::read_dir(root.join("updates")).ok()?;
    let mut message = None;
    for entry in entries.flatten() {
        if let Some(id) = entry.file_name().to_str()
            && let Ok(folder) = job(root, id)
            && let Some(result) = collect(&folder, &target, VERSION)
        {
            message = Some(result);
        }
    }
    message
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs::{self, File};
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Instant;

    use tempfile::tempdir;

    use super::{
        HELPER, Outcome, PAYLOAD, RESULT, Receipt, apply, collect, job, replace_portable,
        wait_until_unused,
    };

    #[test]
    fn refuse_foreign_locations_and_malformed_arguments() {
        let root = tempdir().unwrap();
        for bad in [
            "..",
            "fenlune-0123/56789AbcdEf",
            "fenlune-0123456789AbcdEf/..",
            "other",
        ] {
            assert!(job(root.path(), bad).is_err());
        }
        assert!(apply(&[]).is_err());
        assert!(apply(&[OsString::from("app.exe")]).is_err());
    }

    #[test]
    fn an_in_use_executable_is_never_truncated_or_removed() {
        let root = tempdir().unwrap();
        let target = root.path().join("用户重命名的 程序.exe");
        fs::write(&target, b"original").unwrap();
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        assert!(wait_until_unused(&target, Instant::now()).is_err());
        assert!(replace_portable(&target, b"updated").is_err());
        drop(lock);
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        replace_portable(&target, b"updated").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"updated");
    }

    #[test]
    fn acknowledge_only_the_matching_program_and_version_once() {
        let root = tempdir().unwrap();
        let folder = root.path().join("updates/fenlune-0123456789AbcdEf");
        let target = root.path().join("app.exe");
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(
            job(root.path(), "fenlune-0123456789AbcdEf").unwrap(),
            folder
        );
        for name in [HELPER, PAYLOAD, "用户文稿.md"] {
            fs::write(folder.join(name), b"data").unwrap();
        }
        let receipt = Receipt {
            target: target.clone(),
            version: "1.0.0".into(),
            outcome: Outcome::Applied,
        };
        let result = folder.join(RESULT);
        let bytes = serde_json::to_vec(&receipt).unwrap();
        fs::write(&result, &bytes).unwrap();
        assert!(collect(&folder, &root.path().join("other.exe"), "1.0.0").is_none());
        assert!(folder.join(PAYLOAD).exists());
        assert!(
            collect(&folder, &target, "0.9.0")
                .unwrap()
                .contains("未能确认")
        );
        assert!(!folder.join(HELPER).exists() && !folder.join(PAYLOAD).exists());
        assert_eq!(fs::read(folder.join("用户文稿.md")).unwrap(), b"data");
        fs::write(&result, bytes).unwrap();
        assert!(
            collect(&folder, &target, "1.0.0")
                .unwrap()
                .contains("已更新")
        );
        assert!(collect(&folder, &target, "1.0.0").is_none());
    }
}
