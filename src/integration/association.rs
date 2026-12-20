use std::env;
use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use windows_core::HRESULT;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND,
};
use windows_sys::Win32::UI::Shell::{
    ASSOCF_INIT_IGNOREUNKNOWN, ASSOCF_NOFIXUPS, ASSOCF_NOTRUNCATE, ASSOCSTR_EXECUTABLE,
    AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
};
use windows_sys::core::w;

use crate::Edition;

use super::registry::{Changes, Entry, Registry};
use super::{executable, registered_exe, same_path};

const EXECUTABLE_CLASS: &str = r"Software\Classes\Applications\Fenlune.exe";
const LEGACY_NAME: &str = "Fenlune 安装版";
const EXTENSIONS: [&str; 3] = [".md", ".markdown", ".mdown"];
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
            Self::Installed => "Fenlune",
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
    // 询问系统双击 .md 时实际启动的程序。候选登记、程序名和版本标识都不能代替完整路径。
    pub fn is_markdown_default() -> io::Result<bool> {
        let current = env::current_exe()?;
        let mut buffer = vec![0u16; 32_768];
        let mut len = buffer.len() as u32;
        // 两个输入均为常量或空指针，缓冲区容量按 UTF-16 码元计，禁止截断结果。
        let result = unsafe {
            AssocQueryStringW(
                ASSOCF_NOTRUNCATE | ASSOCF_NOFIXUPS | ASSOCF_INIT_IGNOREUNKNOWN,
                ASSOCSTR_EXECUTABLE,
                w!(".md"),
                null(),
                buffer.as_mut_ptr(),
                &mut len,
            )
        };
        if result != 0 {
            if [
                ERROR_NO_ASSOCIATION,
                ERROR_FILE_NOT_FOUND,
                ERROR_PATH_NOT_FOUND,
            ]
            .into_iter()
            .any(|code| HRESULT::from_win32(code).0 == result)
            {
                return Ok(false);
            }
            return Err(io::Error::other(format!(
                "无法读取 .md 默认应用（{result:#x}）。"
            )));
        }
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .filter(|end| *end != 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "默认应用路径无效。"))?;
        let handler = PathBuf::from(OsString::from_wide(&buffer[..end]));
        Self::matches_handler(&current, &handler)
    }

    pub(super) fn matches_handler(current: &Path, handler: &Path) -> io::Result<bool> {
        let current = executable(current).map_err(io::Error::other)?;
        let Ok(handler) = executable(handler) else {
            return Ok(false);
        };
        same_path(&current, &handler)
    }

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

    pub fn refresh_icons(&self) -> io::Result<()> {
        self.refresh_registered_icons(Registry::current(), notify_shell)
    }

    pub(super) fn refresh_registered_icons(
        &self,
        user: Registry,
        notify: impl FnOnce(),
    ) -> io::Result<()> {
        // 首次用「打开方式」打开文稿后，资源管理器可能仍显示旧图标。只通知外壳，不重写登记。
        if self.inspect(user)? != Status::Registered {
            return Err(io::Error::other("打开方式已变化，请核对后重试。"));
        }
        notify();
        Ok(())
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
        let mut entries = vec![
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
            Entry::new(APPLICATIONS, name, caps),
        ];
        let extensions: &[&str] = match self.edition {
            Edition::Installed => &EXTENSIONS,
            Edition::Portable => &[".md"],
        };
        for extension in extensions {
            entries.push(Entry::new(
                &format!(r"{caps}\FileAssociations"),
                extension,
                program,
            ));
            entries.push(Entry::new(
                &format!(r"Software\Classes\{extension}\OpenWithProgids"),
                program,
                "",
            ));
        }
        entries
    }

    // 独立于默认 ProgID 的资源管理器命令只归安装目录所有，便携副本不占用同名应用键。
    fn shell_entries(&self, path: &Path) -> Vec<Entry> {
        if self.edition != Edition::Installed {
            return Vec::new();
        }
        let exe = path.display();
        let icon = format!(r#""{exe}",0"#);
        let command = format!(r#""{exe}" "%1""#);
        let mut entries = vec![
            Entry::new(EXECUTABLE_CLASS, OWNER, exe.to_string()),
            Entry::new(EXECUTABLE_CLASS, "FriendlyAppName", "Fenlune"),
            Entry::new(&format!(r"{EXECUTABLE_CLASS}\DefaultIcon"), "", &icon),
            Entry::new(
                &format!(r"{EXECUTABLE_CLASS}\shell\open\command"),
                "",
                &command,
            ),
        ];
        for extension in EXTENSIONS {
            let verb = shell_verb(extension);
            entries.extend([
                Entry::new(
                    &format!(r"{EXECUTABLE_CLASS}\SupportedTypes"),
                    extension,
                    "",
                ),
                Entry::new(&verb, "", "通过Fenlune打开"),
                Entry::new(&verb, "Icon", &icon),
                Entry::new(&verb, "MultiSelectModel", "Single"),
                Entry::new(&format!(r"{verb}\command"), "", &command),
            ]);
        }
        entries
    }

    fn retire_legacy_name(&self, changes: &mut Changes) -> io::Result<()> {
        let caps = self.edition.capabilities();
        changes.remove_matching(Entry::new(APPLICATIONS, LEGACY_NAME, caps))?;
        changes.remove_matching(Entry::new(caps, "ApplicationName", LEGACY_NAME))?;
        changes.remove_matching(Entry::new(
            &format!(r"{}\Application", self.class()),
            "ApplicationName",
            LEGACY_NAME,
        ))
    }

    fn owner(&self, user: Registry) -> io::Result<Option<PathBuf>> {
        user.read(&self.class(), OWNER)?
            .map(|path| executable(Path::new(&path)).map_err(io::Error::other))
            .transpose()
    }

    pub(super) fn inspect(&self, user: Registry) -> io::Result<Status> {
        let owner = self.owner(user)?;
        let mut complete = true;
        let path = owner.as_deref().unwrap_or(&self.exe);
        for entry in self
            .entries(path)
            .into_iter()
            .chain(self.shell_entries(path))
        {
            match user.read(&entry.key, &entry.name)? {
                Some(value) if owner.is_some() && value == entry.value => {}
                Some(value)
                    if owner.is_some()
                        && self.edition == Edition::Installed
                        && entry.name == "ApplicationName"
                        && value == LEGACY_NAME =>
                {
                    complete = false
                }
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
        let status = self.inspect(user)?;
        if self.edition == Edition::Installed {
            match status {
                Status::Other(_) => {
                    return Err(io::Error::other("已有其他安装位置，请先检查安装记录。"));
                }
                Status::Registered | Status::Incomplete => self.retire_legacy_name(changes)?,
                Status::Available => {}
            }
        }
        for entry in self
            .entries(&self.exe)
            .into_iter()
            .chain(self.shell_entries(&self.exe))
        {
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
        if self.edition == Edition::Installed {
            self.retire_legacy_name(changes)?;
            if user.read(EXECUTABLE_CLASS, OWNER)?.as_deref() == path.to_str() {
                for entry in self.shell_entries(&path).into_iter().rev() {
                    changes.remove_matching(entry)?;
                }
            }
        }
        for entry in self.entries(&path).into_iter().rev() {
            changes.remove_matching(entry)?;
        }
        Ok(true)
    }

    pub(super) fn prune(&self, user: Registry) {
        if self.edition == Edition::Installed {
            for extension in EXTENSIONS {
                let verb = shell_verb(extension);
                user.prune(&format!(r"{verb}\command"));
                user.prune(&verb);
            }
            for suffix in [
                r"\shell\open\command",
                r"\shell\open",
                r"\shell",
                r"\DefaultIcon",
                r"\SupportedTypes",
                "",
            ] {
                user.prune(&format!("{EXECUTABLE_CLASS}{suffix}"));
            }
        }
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

fn shell_verb(extension: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\{extension}\shell\Fenlune.Open")
}

pub(super) fn notify_shell() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}
