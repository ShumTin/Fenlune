use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::null;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use crate::Edition;

use super::registry::{Changes, Entry, Registry};
use super::{executable, registered_exe, same_path};

const OPEN_WITH: &str = r"Software\Classes\.md\OpenWithProgids";
const APPLICATIONS: &str = r"Software\RegisteredApplications";
const OWNER: &str = "FenluneExecutable";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Available,
    Registered,
    Incomplete,
    Other(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Association {
    pub(super) edition: Edition,
    pub(super) exe: PathBuf,
}

impl Edition {
    pub fn label(self) -> &'static str {
        match self {
            Self::Installed => "Fenlune 安装版",
            Self::Portable => "Fenlune 便携版",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Installed => "Fenlune.Markdown.Installed",
            Self::Portable => "Fenlune.Markdown.Portable",
        }
    }

    fn capabilities(self) -> &'static str {
        match self {
            Self::Installed => r"Software\Fenlune\Installed\Capabilities",
            Self::Portable => r"Software\Fenlune\Portable\Capabilities",
        }
    }

    pub fn defaults_uri(self) -> String {
        let name = utf8_percent_encode(self.label(), NON_ALPHANUMERIC);
        format!("ms-settings:defaultapps?registeredAppUser={name}")
    }
}

impl Association {
    pub fn current(edition: Edition) -> Result<Self, String> {
        let path = env::current_exe().map_err(|err| err.to_string())?;
        let exe = executable(&path)?;
        let record = registered_exe().map_err(|err| err.to_string())?;
        let installed = match record {
            Some(path) => same_path(&executable(&path)?, &exe).map_err(|err| err.to_string())?,
            None => false,
        };
        if (edition == Edition::Installed) != installed {
            return Err("安装记录已改变，请重启后再设置文件关联。".into());
        }
        Ok(Self { edition, exe })
    }

    pub fn status(&self) -> io::Result<Status> {
        self.inspect(Registry::current())
    }

    pub fn register(&self) -> io::Result<()> {
        let user = Registry::current();
        let mut changes = Changes::new(user);
        self.add(user, &mut changes)?;
        changes.commit();
        notify_shell();
        Ok(())
    }

    pub fn unregister(&self) -> io::Result<()> {
        let user = Registry::current();
        let mut changes = Changes::new(user);
        if !self.remove(user, &mut changes)? {
            return Err(io::Error::other("关联已变化，已保留原记录。"));
        }
        changes.commit();
        self.prune(user);
        notify_shell();
        Ok(())
    }

    pub(super) fn installed(exe: PathBuf) -> Self {
        Self {
            edition: Edition::Installed,
            exe,
        }
    }

    fn class(&self) -> String {
        format!(r"Software\Classes\{}", self.edition.id())
    }

    fn entries(&self, path: &Path) -> Vec<Entry> {
        let class = self.class();
        let exe = path.display();
        let program = self.edition.id();
        let name = self.edition.label();
        let caps = self.edition.capabilities();
        let app = format!(r"{class}\Application");
        // 负数按资源编号选取图标。文件关联只登记候选，不写扩展名默认值或 UserChoice。
        vec![
            Entry::new(&class, OWNER, exe.to_string()),
            Entry::new(&class, "", "Markdown 文稿"),
            Entry::new(
                &format!(r"{class}\DefaultIcon"),
                "",
                format!(r#""{exe}",-2"#),
            ),
            Entry::new(
                &format!(r"{class}\shell\open\command"),
                "",
                format!(r#""{exe}" "%1""#),
            ),
            Entry::new(&app, "ApplicationName", name),
            Entry::new(&app, "ApplicationIcon", format!(r#""{exe}",0"#)),
            Entry::new(caps, "ApplicationName", name),
            Entry::new(
                caps,
                "ApplicationDescription",
                "用 Fenlune 编辑与阅读 Markdown 文稿",
            ),
            Entry::new(caps, "ApplicationIcon", format!(r#""{exe}",0"#)),
            Entry::new(&format!(r"{caps}\FileAssociations"), ".md", program),
            Entry::new(OPEN_WITH, program, ""),
            Entry::new(APPLICATIONS, name, caps),
        ]
    }

    fn owner(&self, user: Registry) -> io::Result<Option<PathBuf>> {
        user.read(&self.class(), OWNER)?
            .map(|path| executable(Path::new(&path)).map_err(io::Error::other))
            .transpose()
    }

    pub(super) fn inspect(&self, user: Registry) -> io::Result<Status> {
        let owner = self.owner(user)?;
        let mut complete = true;
        for entry in self.entries(owner.as_deref().unwrap_or(&self.exe)) {
            match user.read(&entry.key, &entry.name)? {
                Some(value) if owner.is_some() && value == entry.value => {}
                Some(_) => {
                    return Err(io::Error::other("同名关联已被其他程序更改，已保留原记录。"));
                }
                None => complete = false,
            }
        }
        let Some(path) = owner else {
            return Ok(Status::Available);
        };
        if !same_path(&path, &self.exe)? {
            return Ok(Status::Other(path));
        }
        Ok(if complete {
            Status::Registered
        } else {
            Status::Incomplete
        })
    }

    pub(super) fn add(&self, user: Registry, changes: &mut Changes) -> io::Result<()> {
        if let Status::Other(_) = self.inspect(user)?
            && self.edition == Edition::Installed
        {
            return Err(io::Error::other("已有其他安装位置，请先检查安装记录。"));
        }
        for entry in self.entries(&self.exe) {
            changes.put(entry)?;
        }
        Ok(())
    }

    pub(super) fn remove(&self, user: Registry, changes: &mut Changes) -> io::Result<bool> {
        let Some(path) = self.owner(user)? else {
            return Ok(false);
        };
        // 旧安装程序仍可卸载自身，但不能撤销已改指其他程序的关联。
        if !same_path(&path, &self.exe)? {
            return Ok(false);
        }
        for entry in self.entries(&path).into_iter().rev() {
            changes.remove_matching(entry)?;
        }
        Ok(true)
    }

    pub(super) fn prune(&self, user: Registry) {
        let class = self.class();
        for suffix in [
            r"\shell\open\command",
            r"\shell\open",
            r"\shell",
            r"\DefaultIcon",
            r"\Application",
            "",
        ] {
            user.prune(&format!("{class}{suffix}"));
        }
        let caps = self.edition.capabilities();
        user.prune(&format!(r"{caps}\FileAssociations"));
        user.prune(caps);
        if let Some((key, _)) = caps.rsplit_once('\\') {
            user.prune(key);
        }
    }
}

pub(super) fn notify_shell() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}
