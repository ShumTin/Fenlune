use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, absolute};

use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};

use windows_sys::Win32::Storage::FileSystem::MoveFileW;

use crate::local_path;

pub use self::association::{Association, Status};
use self::registry::Registry;

mod association;
mod crypto;
pub mod http;
mod registry;
pub mod setup;
#[cfg(test)]
mod tests;
pub mod update;

const INSTALL: &str = r"Software\Fenlune\Install";

pub fn registered_exe() -> io::Result<Option<PathBuf>> {
    read_record(&Registry::current())
}

fn read_record(user: &Registry) -> io::Result<Option<PathBuf>> {
    match user.read(INSTALL, "Executable")? {
        None => Ok(None),
        Some(text) if text.is_empty() => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "安装记录格式无效。",
        )),
        Some(text) => Ok(Some(text.into())),
    }
}

pub fn executable(path: &Path) -> Result<PathBuf, String> {
    let invalid = "主程序路径无效。";
    let text = path.to_str().ok_or(invalid)?;
    let path = Path::new(text.strip_prefix(r"\\?\").unwrap_or(text));
    if !local_path(path)
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || path.components().any(|part| match part {
            Component::Normal(name) => name
                .to_string_lossy()
                .chars()
                .any(|c| c.is_control() || matches!(c, '"' | ':' | '<' | '>' | '|' | '?' | '*')),
            _ => false,
        })
    {
        return Err(invalid.into());
    }
    absolute(path).map_err(|err| err.to_string())
}

pub fn same_path(left: &Path, right: &Path) -> io::Result<bool> {
    let a: Vec<_> = left.as_os_str().encode_wide().collect();
    let b: Vec<_> = right.as_os_str().encode_wide().collect();
    // 按 Windows 路径比较大小写，不访问记录中的旧目录，也不按文件内容识别副本。
    match unsafe { CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1) }
    {
        0 => Err(io::Error::last_os_error()),
        result => Ok(result == CSTR_EQUAL),
    }
}

pub fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    let from: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    // 两个路径均以零结尾，调用期间保持有效。由系统保证重命名不会替换已有文件。
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
