use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use self::files::Files;
pub(super) use self::files::writable;
use super::association::{Association, notify_shell};
use super::registry::{Changes, Entry, Registry};
use super::{INSTALL, executable, read_record, same_path};

mod files;
#[cfg(test)]
mod tests;

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Fenlune";
const APP: &str = "Fenlune.exe";
const REMOVER: &str = "Uninstall Fenlune.exe";

pub struct Locations {
    pub folder: PathBuf,
    pub programs: PathBuf,
    pub desktop: PathBuf,
}

pub enum Markdown {
    Register,
    Omit,
}

struct Item {
    target: PathBuf,
    source: &'static str,
    receipt: &'static str,
}

impl Locations {
    fn items(&self) -> [Item; 6] {
        let installed = |source, receipt| Item {
            target: self.folder.join(source),
            source,
            receipt,
        };
        [
            installed(APP, "ProgramHash"),
            installed(REMOVER, "UninstallerHash"),
            installed("LICENSE", "LicenseHash"),
            installed("NOTICE", "NoticeHash"),
            Item {
                target: self.programs.join("Fenlune.lnk"),
                source: "start.lnk",
                receipt: "StartHash",
            },
            Item {
                target: self.desktop.join("Fenlune.lnk"),
                source: "desktop.lnk",
                receipt: "DesktopHash",
            },
        ]
    }

    fn records(&self, version: &str, exe: &Path) -> Vec<Entry> {
        let uninstall = self.folder.join(REMOVER);
        vec![
            Entry::new(INSTALL, "Executable", exe.display().to_string()),
            Entry::new(INSTALL, "Version", version),
            Entry::new(UNINSTALL, "DisplayName", "Fenlune"),
            Entry::new(UNINSTALL, "DisplayVersion", version),
            Entry::new(
                UNINSTALL,
                "DisplayIcon",
                format!(r#""{}",0"#, exe.display()),
            ),
            Entry::new(
                UNINSTALL,
                "InstallLocation",
                self.folder.display().to_string(),
            ),
            Entry::new(
                UNINSTALL,
                "UninstallString",
                format!(r#""{}""#, uninstall.display()),
            ),
        ]
    }

    fn previous_records(&self, user: Registry) -> io::Result<Option<Vec<Entry>>> {
        if !self.programs.is_absolute() || !self.desktop.is_absolute() {
            return Err(io::Error::other("无法确定当前用户的快捷方式目录。"));
        }
        let path = self.folder.join(APP);
        let actual = executable(&path).map_err(io::Error::other)?;
        if self.folder.parent().is_none() || !same_path(&path, &actual)? {
            return Err(io::Error::other("请选择本机磁盘中的独立安装文件夹。"));
        }
        let Some(registered) = read_record(&user)? else {
            return Ok(None);
        };
        if !same_path(&actual, &registered)? {
            return Err(io::Error::other(format!(
                "已登记其他安装位置，请先检查 {}。",
                registered.display()
            )));
        }
        let version = user
            .read(INSTALL, "Version")?
            .ok_or_else(|| io::Error::other("安装记录不完整。"))?;
        // 旧版登记的是小写文件名，先按原始路径精确核对所有权，升级成功后再写入新名称。
        Ok(Some(self.records(&version, &registered)))
    }

    fn check_records(&self, user: Registry, previous: Option<Vec<Entry>>) -> io::Result<()> {
        let fresh = previous.is_none();
        for entry in previous.unwrap_or_else(|| self.records("", &self.folder.join(APP))) {
            if let Some(value) = user.read(&entry.key, &entry.name)?
                && (fresh || value != entry.value)
            {
                return Err(io::Error::other("已有其他安装或卸载记录，已保留原值。"));
            }
        }
        Ok(())
    }

    pub fn install(&self, media: &Path, markdown: Markdown) -> io::Result<()> {
        self.deploy(
            Registry::current(),
            media,
            markdown,
            env!("CARGO_PKG_VERSION"),
        )?;
        notify_shell();
        Ok(())
    }

    fn deploy(
        &self,
        user: Registry,
        media: &Path,
        markdown: Markdown,
        version: &str,
    ) -> io::Result<()> {
        let previous = self.previous_records(user)?;
        let fresh = previous.is_none();
        self.check_records(user, previous)?;
        let data = self.folder.join("data");
        for path in [&self.folder, &data] {
            writable(path).map_err(|err| {
                io::Error::other(format!(
                    "无法写入 {}，请改选可写的安装位置。{err}",
                    path.display()
                ))
            })?;
        }
        fs::create_dir_all(&self.programs)
            .map_err(|err| io::Error::other(format!("无法创建开始菜单目录。{err}")))?;
        let association = Association::installed(self.folder.join(APP));
        let mut files = Files::default();
        let mut changes = Changes::new(user);
        let receipt = |key: &str| {
            let hash = user.read(INSTALL, key)?;
            if fresh && hash.is_some() {
                return Err(io::Error::other("发现未完成的安装记录，已停止写入。"));
            }
            Ok(hash)
        };
        // 升级时只回收旧安装器登记且未经修改的说明，失败时随其余文件一起回滚。
        if let Some(hash) = receipt("GuideHash")? {
            files.retire(&self.folder.join("使用说明.md"), &hash)?;
            changes.remove_matching(Entry::new(INSTALL, "GuideHash", hash))?;
        }
        for item in self.items() {
            let source = media.join(item.source);
            let owner = receipt(item.receipt)?;
            if item.source == "desktop.lnk" && !source.try_exists()? {
                if let Some(hash) = owner {
                    files.retire(&item.target, &hash)?;
                    changes.remove_matching(Entry::new(INSTALL, item.receipt, hash))?;
                }
                continue;
            }
            let hash = files
                .replace(&item.target, &source, owner.as_deref())
                .map_err(|err| {
                    io::Error::other(format!("无法安装 {}。{err}", item.target.display()))
                })?;
            changes.put(Entry::new(INSTALL, item.receipt, hash))?;
        }
        let removed = match markdown {
            Markdown::Register => {
                association.add(user, &mut changes)?;
                false
            }
            Markdown::Omit => association.remove(user, &mut changes)?,
        };
        for entry in self.records(version, &self.folder.join(APP)) {
            changes.put(entry)?;
        }
        changes.commit();
        files.commit();
        if removed {
            association.prune(user);
        }
        Ok(())
    }

    pub fn uninstall(&self) -> io::Result<()> {
        self.remove(Registry::current())?;
        notify_shell();
        Ok(())
    }

    fn remove(&self, user: Registry) -> io::Result<()> {
        let records = self
            .previous_records(user)?
            .ok_or_else(|| io::Error::other("此位置没有安装记录。"))?;
        let mut files = Files::default();
        let mut changes = Changes::new(user);
        for item in self.items() {
            if let Some(hash) = user.read(INSTALL, item.receipt)? {
                files.retire(&item.target, &hash).map_err(|err| {
                    io::Error::other(format!("无法卸载 {}。{err}", item.target.display()))
                })?;
                changes.remove_matching(Entry::new(INSTALL, item.receipt, hash))?;
            }
        }
        let association = Association::installed(self.folder.join(APP));
        let removed = association.remove(user, &mut changes)?;
        for entry in records {
            changes.remove_matching(entry)?;
        }
        changes.commit();
        files.commit();
        if removed {
            association.prune(user);
        }
        user.prune(INSTALL);
        user.prune(UNINSTALL);
        user.prune(r"Software\Fenlune");
        Ok(())
    }
}
