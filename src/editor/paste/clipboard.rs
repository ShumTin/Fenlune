#[cfg(windows)]
use windows_sys::Win32::Foundation::HGLOBAL;
#[cfg(all(windows, not(test)))]
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
#[cfg(windows)]
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
#[cfg(all(windows, not(test)))]
use windows_sys::core::w;

#[cfg(test)]
pub(super) use super::tests::html;

#[cfg(all(not(windows), not(test)))]
pub(super) fn html() -> Option<String> {
    None
}

#[cfg(all(windows, not(test)))]
pub(super) fn html() -> Option<String> {
    // 剪贴板句柄归系统所有。仅在锁定期间读取，完成复制后立即释放再转换。
    unsafe {
        let format = RegisterClipboardFormatW(w!("HTML Format"));
        if format == 0
            || IsClipboardFormatAvailable(format) == 0
            || OpenClipboard(std::ptr::null_mut()) == 0
        {
            return None;
        }
        let result = copy_fragment(GetClipboardData(format));
        CloseClipboard();
        result
    }
}

// 句柄在复制期间必须有效，不能把解锁后的地址传给解析器。
#[cfg(windows)]
pub(super) unsafe fn copy_fragment(handle: HGLOBAL) -> Option<String> {
    if handle.is_null() {
        return None;
    }
    unsafe {
        let len = GlobalSize(handle);
        if len == 0 || len > isize::MAX as usize {
            return None;
        }
        let data = GlobalLock(handle).cast::<u8>();
        if data.is_null() {
            return None;
        }
        let text = fragment(std::slice::from_raw_parts(data, len)).map(str::to_owned);
        GlobalUnlock(handle);
        text
    }
}

// CF_HTML 的位置是从整个载荷起点计算的 UTF-8 字节偏移，不能按字符或行计数。
#[cfg(any(windows, test))]
pub(super) fn fragment(bytes: &[u8]) -> Option<&str> {
    let first_tag = bytes.iter().position(|&b| b == b'<')?;
    let header = std::str::from_utf8(&bytes[..first_tag]).ok()?;
    let offset = |key| {
        header
            .split(['\r', '\n'])
            .find_map(|line| line.trim().strip_prefix(key))?
            .trim()
            .parse::<usize>()
            .ok()
    };
    let start = offset("StartFragment:")?;
    let end = offset("EndFragment:")?;
    if start < first_tag || end <= start || end - start > 8 * 1024 * 1024 {
        return None;
    }
    let html = std::str::from_utf8(bytes.get(start..end)?).ok()?;
    (!html.trim().is_empty() && !html.contains('\0')).then_some(html)
}
