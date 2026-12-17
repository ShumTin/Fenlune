use cpui::Ui;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, HTCAPTION, HTCLIENT, WM_NCDESTROY, WM_NCHITTEST,
};

use crate::chrome::{CAPTION, WINDOW_CONTROLS_WIDTH};
use crate::workflow::window_handle;

// 让系统在按下鼠标时就接管标题栏，避免快速拖动在下一帧之前已经松开。
pub(super) fn install(ui: &Ui<'_>) -> bool {
    let Some(hwnd) = window_handle(ui) else {
        return false;
    };
    let scale = ui.scale_factor().to_bits() as usize;
    // 仅在窗口所属线程注册，关联数据保存缩放值，不持有应用状态指针。
    unsafe { SetWindowSubclass(hwnd.0, Some(caption_hit), 1, scale) != 0 }
}

unsafe extern "system" fn caption_hit(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    if message == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(hwnd, Some(caption_hit), id) };
    }
    // 保留系统边框、CPUI 最大化按钮和系统贴靠菜单的命中结果。
    let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
    if message != WM_NCHITTEST || result != HTCLIENT as LRESULT {
        return result;
    }
    // 相邻显示器的屏幕坐标可能为负，先按有符号数解码再换算到客户区。
    let mut pos = POINT {
        x: i32::from(lparam as i16),
        y: i32::from((lparam >> 16) as i16),
    };
    let mut area = RECT::default();
    if unsafe { ScreenToClient(hwnd, &mut pos) == 0 || GetClientRect(hwnd, &mut area) == 0 } {
        return result;
    }
    if can_drag(pos.x, pos.y, area.right, f32::from_bits(data as u32)) {
        return HTCAPTION as LRESULT;
    }
    result
}

fn can_drag(x: i32, y: i32, width: i32, scale: f32) -> bool {
    // CPUI 在窗口顶部保留 5 个逻辑像素调整大小，右上角三个按钮也保留原有行为。
    let edge = 5. * scale;
    (edge..CAPTION * scale).contains(&(y as f32))
        && (edge..width as f32 - WINDOW_CONTROLS_WIDTH * scale).contains(&(x as f32))
}

#[test]
fn native_caption_excludes_the_resize_edge_and_all_three_window_buttons() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let px = |value: f32| (value * scale).round() as i32;
        let width = px(960.);
        assert!(can_drag(px(80.), px(20.), width, scale));
        assert!(can_drag(px(480.), px(20.), width, scale));
        assert!(!can_drag(px(80.), px(4.), width, scale));
        assert!(!can_drag(px(80.), px(40.), width, scale));
        for x in [840., 860., 900., 940.] {
            assert!(!can_drag(px(x), px(20.), width, scale));
        }
    }
}
