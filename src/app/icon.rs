use std::ptr::null;

use cpui::Ui;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON,
    SM_CXSMICON, SendMessageW, USER_DEFAULT_SCREEN_DPI, WM_GETICON, WM_SETICON,
};
use windows_sys::core::PCWSTR;

use crate::workflow::window_handle;

#[cfg(test)]
mod tests;

// WindowsResource::set_icon 默认将图标组放在资源编号 1。
const APP_ICON: PCWSTR = 1u16 as _;

pub(super) fn install(ui: &mut Ui<'_>) {
    let Some(hwnd) = window_handle(ui) else {
        return;
    };
    let dpi = (ui.scale_factor() * USER_DEFAULT_SCREEN_DPI as f32).round() as u32;
    let key = ("window-icons", hwnd.0 as usize, dpi);
    ui.local_mut(key, || attach(hwnd.0, dpi), |_| {});
}

struct WindowIcon {
    hwnd: HWND,
    kind: usize,
    handle: HICON,
}

// CPUI 的 Windows 后端只传递小图标。两个尺寸直接取自当前可执行文件，避免窗口切换时放大小图。
fn attach(hwnd: HWND, dpi: u32) -> [WindowIcon; 2] {
    let module = unsafe { GetModuleHandleW(null()) };
    [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)].map(|(kind, metric)| {
        let kind = kind as usize;
        let size = unsafe { GetSystemMetricsForDpi(metric, dpi) };
        let handle =
            unsafe { LoadImageW(module, APP_ICON, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) };
        if !handle.is_null() {
            unsafe { SendMessageW(hwnd, WM_SETICON, kind, handle as isize) };
        }
        WindowIcon { hwnd, kind, handle }
    })
}

impl Drop for WindowIcon {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        // 换屏时新图标可能已接管同一个窗口，只解绑仍属于本次加载的句柄。
        unsafe {
            if SendMessageW(self.hwnd, WM_GETICON, self.kind, 0) == self.handle as isize {
                SendMessageW(self.hwnd, WM_SETICON, self.kind, 0);
            }
            DestroyIcon(self.handle);
        }
    }
}
