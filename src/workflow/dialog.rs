use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use cpui::{FileDialog, FileDialogKind, FileFilter, Ui};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, PCWSTR, Result};

pub(crate) fn owner(ui: &Ui<'_>) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = ui.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(HWND(handle.hwnd.get() as _))
}

pub(super) fn show(ui: &Ui<'_>, picker: &FileDialog) -> std::result::Result<Option<PathBuf>, ()> {
    let hwnd = owner(ui).ok_or(())?;
    // 在主窗口所属线程显示系统模态框。沿用原窗口的消息队列，避免跨线程绑定输入。
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|_| ())?;
    let result = configure(picker).and_then(|dialog| choose(hwnd, &dialog));
    // 对话框与所有 COM 接口均已释放，包括初始化返回 S_FALSE 的情况也要配对释放。
    unsafe { CoUninitialize() };
    result.map_err(|_| ())
}

fn configure(picker: &FileDialog) -> Result<IFileDialog> {
    let (class, flags) = match picker.kind {
        FileDialogKind::SaveFile => (FileSaveDialog, FOS_OVERWRITEPROMPT),
        FileDialogKind::OpenFolder => (FileOpenDialog, FOS_PICKFOLDERS),
        _ => (FileOpenDialog, FOS_FILEMUSTEXIST),
    };
    // 所有字符串在对应调用期间有效，初始目录已移动时仍可使用系统默认目录。
    unsafe {
        let dialog: IFileDialog = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | flags
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | FOS_PATHMUSTEXIST,
        )?;
        if let Some(title) = &picker.title {
            dialog.SetTitle(&HSTRING::from(title))?;
        }
        if let Some(name) = &picker.file_name {
            dialog.SetFileName(&HSTRING::from(name))?;
        }
        if let Some(dir) = &picker.directory
            && let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(dir.as_os_str()),
                None,
            )
        {
            let _ = dialog.SetFolder(&folder);
        }
        set_filters(&dialog, &picker.filters)?;
        Ok(dialog)
    }
}

fn choose(hwnd: HWND, dialog: &IFileDialog) -> Result<Option<PathBuf>> {
    // 指定创建它的主窗口为所有者，层级由系统维护，切换应用时不抢占其他程序。
    unsafe {
        if let Err(error) = dialog.Show(Some(hwnd)) {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(None);
            }
            return Err(error);
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(value.into()))
    }
}

fn set_filters(dialog: &IFileDialog, filters: &[FileFilter]) -> Result<()> {
    if filters.is_empty() {
        return Ok(());
    }
    let values: Vec<_> = filters
        .iter()
        .map(|filter| {
            let pattern = format!("*.{}", filter.extensions.join(";*."));
            (
                HSTRING::from(format!("{} ({pattern})", filter.name)),
                HSTRING::from(pattern),
            )
        })
        .collect();
    let specs: Vec<_> = values
        .iter()
        .map(|(name, pattern)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        })
        .collect();
    // 过滤器引用的字符串由上面的数组持有，直到系统复制完全部条目。
    unsafe { dialog.SetFileTypes(&specs) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_pickers_validate_existing_files_folders_and_overwrites() {
        // 仅构造系统对象并读回其实际选项，不打开交互窗口。
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            for (picker, required) in [
                (
                    FileDialog::open_file().filter("图片", &["png", "jpg"]),
                    FOS_FILEMUSTEXIST,
                ),
                (FileDialog::open_folder(), FOS_PICKFOLDERS),
                (
                    FileDialog::save_file()
                        .file_name("月下手记.md")
                        .filter("Markdown", &["md", "markdown"])
                        .filter("所有文件", &["*"]),
                    FOS_OVERWRITEPROMPT,
                ),
            ] {
                let dialog = configure(&picker).unwrap();
                let flags = dialog.GetOptions().unwrap();
                assert!(flags.contains(
                    required | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST
                ));
                assert_eq!(
                    flags.contains(FOS_PICKFOLDERS),
                    picker.kind == FileDialogKind::OpenFolder
                );
                if let Some(expected) = picker.file_name {
                    let name = dialog.GetFileName().unwrap();
                    let actual = OsString::from_wide(name.as_wide());
                    CoTaskMemFree(Some(name.0.cast()));
                    assert_eq!(actual, OsString::from(expected));
                }
            }
            CoUninitialize();
        }
    }
}
