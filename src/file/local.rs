use std::fs;
use std::io;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, absolute};

#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW};
#[cfg(windows)]
use windows_sys::Win32::System::WindowsProgramming::{
    DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE,
};

use super::local_path;

#[cfg(windows)]
fn local_drive(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    if !matches!(bytes, [b'a'..=b'z' | b'A'..=b'Z', b':', b'\\', ..]) {
        return false;
    }
    let root = [u16::from(bytes[0]), b':' as u16, b'\\' as u16, 0];
    // 只向系统查询盘符类别，不对映射盘上的文件调用元数据或打开操作。
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    matches!(
        kind,
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK
    )
}

pub(crate) fn local_reference(path: &Path) -> io::Result<bool> {
    match local_entry(path)? {
        Some(kind) if !kind.is_file() => Err(io::ErrorKind::InvalidData.into()),
        kind => Ok(kind.is_some()),
    }
}

// 拖入路径、文稿检查和离线输出都逐层排除符号链接、联接和远程占位文件。
pub(crate) fn local_entry(path: &Path) -> io::Result<Option<fs::FileType>> {
    if !local_path(path) {
        return Ok(None);
    }
    let full = absolute(path)?;
    #[cfg(windows)]
    if !local_drive(&full) {
        return Ok(None);
    }
    let mut current = PathBuf::new();
    for part in full.components() {
        current.push(part);
        if !matches!(part, Component::Normal(_)) {
            continue;
        }
        let meta = fs::symlink_metadata(&current)?;
        if meta.file_type().is_symlink() {
            return Ok(None);
        }
        #[cfg(windows)]
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Ok(None);
        }
        if current == full {
            return Ok(Some(meta.file_type()));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::Path;
    use tempfile::tempdir;

    use super::local_reference;

    #[test]
    fn checks_only_absolute_paths_leading_to_regular_files() {
        let dir = tempdir().unwrap();
        let notes = dir.path().join("笔记");
        fs::create_dir(&notes).unwrap();
        let path = notes.join("图.png");
        fs::write(&path, b"data").unwrap();
        assert!(local_reference(&path).unwrap());
        assert!(local_reference(&notes.join("../笔记/图.png")).unwrap());
        assert!(!local_reference(Path::new("图.png")).unwrap());
        assert_eq!(
            local_reference(&notes).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        assert_eq!(
            local_reference(&notes.join("缺失")).unwrap_err().kind(),
            ErrorKind::NotFound
        );
    }

    #[cfg(windows)]
    #[test]
    fn shares_and_device_names_are_excluded_before_file_access() {
        for name in [
            r"\\host\folder\note.md",
            r"\\?\UNC\host\abc",
            r"\\.\NUL",
            r"//host/dir/note.md",
            r"\\?\C:\note.md",
        ] {
            assert!(!local_reference(Path::new(name)).unwrap());
        }
    }
}
