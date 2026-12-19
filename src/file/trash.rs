use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{FileError, Snapshot, check_directory, rename_file, verify};

pub(crate) use self::catalog::TrashItem;

mod catalog;
#[cfg(windows)]
mod recycle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DeleteMethod {
    #[default]
    System,
    Fenlune,
    Permanent,
}

impl DeleteMethod {
    pub const OPTIONS: [(Self, &'static str); 3] = [
        (Self::System, "移至系统回收站"),
        (Self::Fenlune, "移至 Fenlune 回收站"),
        (Self::Permanent, "永久删除"),
    ];
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct TrashSettings {
    pub method: DeleteMethod,
    pub confirm: bool,
    pub directory: Option<PathBuf>,
    index: Option<PathBuf>,
}

impl Default for TrashSettings {
    fn default() -> Self {
        Self {
            method: DeleteMethod::System,
            confirm: true,
            directory: None,
            index: None,
        }
    }
}

impl TrashSettings {
    pub fn defaults(root: &Path) -> Self {
        Self {
            directory: Some(root.join("trash")),
            index: Some(root.join(catalog::NAME)),
            ..Self::default()
        }
    }

    pub fn for_root(root: &Path) -> Self {
        let mut settings = Self::defaults(root);
        // 创建失败时仍能启动，设置中可改选可用的本机目录。
        if settings.reset_directory(root).is_err() {
            settings.directory = None;
        }
        settings
    }

    pub fn requires_confirmation(&self) -> bool {
        self.method == DeleteMethod::Permanent || self.confirm
    }

    pub fn reset_directory(&mut self, root: &Path) -> io::Result<()> {
        let dir = root.join("trash");
        fs::create_dir_all(&dir)?;
        self.directory = Some(dir);
        Ok(())
    }

    pub fn choose_directory(&mut self, dir: PathBuf) -> Result<(), &'static str> {
        check_directory(&dir)?;
        self.directory = Some(dir);
        Ok(())
    }
}

// 从右击到确认始终绑定同一个文件，不再根据当前标签或列表位置查找。
pub(crate) struct SelectedFile {
    pub path: PathBuf,
    pub snapshot: Snapshot,
}

impl SelectedFile {
    pub fn read(path: PathBuf) -> Result<Self, FileError> {
        check_file(&path)?;
        let snapshot = Snapshot::read(&path)?;
        Ok(Self { path, snapshot })
    }

    pub fn verify(&self) -> Result<(), FileError> {
        check_file(&self.path)?;
        verify(&fs::canonicalize(&self.path)?, &self.snapshot)
    }

    pub fn delete(&self, settings: &TrashSettings) -> Result<Option<PathBuf>, String> {
        self.verify()
            .map_err(|_| "原文件已更改、移动或无法读取，已停止删除。")?;
        match settings.method {
            DeleteMethod::System => {
                #[cfg(windows)]
                {
                    recycle::move_to_bin(&self.path)
                        .map_err(|err| format!("无法移至系统回收站，操作已停止。\n{err}"))?;
                    Ok(None)
                }
                #[cfg(not(windows))]
                Err("此平台不支持系统回收站。".into())
            }
            DeleteMethod::Fenlune => {
                let dir = settings
                    .directory
                    .as_deref()
                    .ok_or("请先在设置中选择可用的 Fenlune 回收站目录。")?;
                check_directory(dir).map_err(|_| {
                    format!(
                        "Fenlune 回收站目录不可用，请在设置中更改目录。\n{}",
                        dir.display()
                    )
                })?;
                move_to_trash(&self.path, dir)
                    .map(Some)
                    .map_err(|err| format!("无法移至 Fenlune 回收站。\n{}\n{err}", dir.display()))
            }
            DeleteMethod::Permanent => fs::remove_file(&self.path)
                .map(|()| None)
                .map_err(|err| format!("永久删除失败。\n{err}")),
        }
    }
}

fn check_file(path: &Path) -> Result<(), FileError> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(FileError::Conflict);
    }
    Ok(())
}

fn move_to_trash(path: &Path, dir: &Path) -> io::Result<PathBuf> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if fs::canonicalize(parent)? == fs::canonicalize(dir)? {
        return Err(io::Error::other("文件已在 Fenlune 回收站中。"));
    }
    let mut target = dir.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    let mut index = 2;
    // 直接尝试不覆盖的移动，两个同名文件同时移入时也保留各自的内容。
    loop {
        match rename_file(path, &target) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let mut name = OsString::from(path.file_stem().ok_or(io::ErrorKind::InvalidInput)?);
                name.push(format!(" ({index})"));
                if let Some(ext) = path.extension() {
                    name.push(".");
                    name.push(ext);
                }
                target.set_file_name(name);
                index += 1;
            }
            Err(error) => return Err(error),
            Ok(()) if path.try_exists()? => {
                return Err(io::Error::other(format!(
                    "原路径仍有文件，请核对原件与 {}。",
                    target.display()
                )));
            }
            Ok(()) => return Ok(target),
        }
    }
}
