use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf, absolute};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, RRF_NOEXPAND, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::core::w;

use crate::app::Edition;
use crate::file::local_path;

use super::DataRoot;

#[cfg(test)]
mod tests;

pub(super) fn registered_exe() -> io::Result<Option<PathBuf>> {
    read_record(HKEY_CURRENT_USER)
}

fn read_record(user: HKEY) -> io::Result<Option<PathBuf>> {
    // 安装器登记未加引号的主程序绝对路径。只读当前用户，不展开环境变量或解析命令行。
    let mut buffer = vec![0u16; 32_768];
    let mut bytes = size_of_val(buffer.as_slice()) as u32;
    let result = unsafe {
        RegGetValueW(
            user,
            w!("Software\\Fenlune\\Install"),
            w!("Executable"),
            RRF_RT_REG_SZ | RRF_NOEXPAND,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => {
            let raw = &buffer[..bytes as usize / 2];
            let invalid = || io::Error::new(io::ErrorKind::InvalidData, "安装记录格式无效。");
            let text = raw.strip_suffix(&[0]).ok_or_else(invalid)?;
            if !bytes.is_multiple_of(2) || text.is_empty() || text.contains(&0) {
                return Err(invalid());
            }
            Ok(Some(
                String::from_utf16(text).map_err(|_| invalid())?.into(),
            ))
        }
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

fn executable(path: &Path) -> Result<PathBuf, String> {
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

fn same_path(left: &Path, right: &Path) -> io::Result<bool> {
    let a: Vec<_> = left.as_os_str().encode_wide().collect();
    let b: Vec<_> = right.as_os_str().encode_wide().collect();
    // 按 Windows 路径比较大小写，不访问记录中的旧目录，也不按文件内容识别副本。
    match unsafe { CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1) }
    {
        0 => Err(io::Error::last_os_error()),
        result => Ok(result == CSTR_EQUAL),
    }
}

pub(super) fn select(
    record: io::Result<Option<PathBuf>>,
    current: impl FnOnce() -> io::Result<PathBuf>,
    local: Option<PathBuf>,
) -> Result<DataRoot, String> {
    let Some(record) = record.map_err(|err| format!("无法读取当前用户的安装记录。{err}"))?
    else {
        return DataRoot::portable(local);
    };
    let installed = executable(&record).map_err(|err| format!("安装记录中的{err}"))?;
    let running = current().map_err(|err| format!("无法读取当前主程序路径。{err}"))?;
    let running = executable(&running).map_err(|err| format!("当前{err}"))?;
    if !same_path(&installed, &running).map_err(|err| format!("无法核对安装记录。{err}"))?
    {
        return DataRoot::portable(local);
    }
    Ok(DataRoot {
        edition: Edition::Installed,
        path: running.parent().ok_or("无法确定安装目录。")?.join("data"),
    })
}
