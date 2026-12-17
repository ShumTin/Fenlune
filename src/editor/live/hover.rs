use std::ptr;

use cpui::Ui;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{RDW_INTERNALPAINT, RedrawWindow};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEMOVE;

use crate::workflow::window_handle;

// CPUI 只在悬停控件变化时重绘。仅在带链接的段落内监听移动，停住时不轮询。
pub(super) fn watch(ui: &mut Ui<'_>) -> bool {
    let Some(hwnd) = window_handle(ui) else {
        return false;
    };
    ui.local_mut(
        "link-motion",
        || Listener::attach(hwnd.0),
        |listener| listener.is_some(),
    )
}

struct Listener(HWND);

impl Listener {
    fn attach(hwnd: HWND) -> Option<Box<Self>> {
        let listener = Box::new(Self(hwnd));
        let installed = unsafe { SetWindowSubclass(hwnd, Some(mouse_move), listener.id(), 0) };
        (installed != 0).then_some(listener)
    }

    // 切换段落时旧监听可能稍后才释放。地址只用作标识，回调不解引用。
    fn id(&self) -> usize {
        ptr::from_ref(self) as usize
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { RemoveWindowSubclass(self.0, Some(mouse_move), self.id()) };
    }
}

unsafe extern "system" fn mouse_move(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEMOVE {
        unsafe { RedrawWindow(hwnd, ptr::null(), ptr::null_mut(), RDW_INTERNALPAINT) };
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
