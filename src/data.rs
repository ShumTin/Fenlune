use std::env;
use std::fs;
use std::path::PathBuf;

use crate::app::Edition;
use crate::file::local_path;

#[cfg(all(windows, test))]
mod tests;
#[cfg(windows)]
mod windows;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DataRoot {
    pub edition: Edition,
    pub path: PathBuf,
}

impl DataRoot {
    pub(crate) fn current() -> Result<Self, String> {
        let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        #[cfg(windows)]
        {
            windows::select(windows::registered_exe(), env::current_exe, local)
        }
        #[cfg(not(windows))]
        Self::portable(local)
    }

    pub(crate) fn portable(local: Option<PathBuf>) -> Result<Self, String> {
        let base = local
            .filter(|dir| local_path(dir))
            .ok_or("无法确定便携版数据目录，请检查 LOCALAPPDATA。")?;
        Ok(Self {
            edition: Edition::Portable,
            path: base.join("Fenlune"),
        })
    }

    pub(crate) fn prepare(self) -> Result<Self, String> {
        fs::create_dir_all(&self.path)
            .map_err(|err| format!("无法访问数据目录 {}。\n{err}", self.path.display()))?;
        Ok(self)
    }
}
