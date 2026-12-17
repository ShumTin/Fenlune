use std::ptr::null_mut;

use cpui::Ui;
use cpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyCursor, GetCursor, HCURSOR, HTCLIENT, ICONINFO, IDC_ARROW,
    LoadCursorW, PostMessageW, SetCursor, WM_SETCURSOR,
};
use zeno::{Cap, Mask, Stroke, Transform};

use super::{GRID, Icon};

// 当前 winit 的 Windows 后端将 ZoomIn 映射为箭头。只在图片主体悬停时接管本窗口的客户区指针。
pub(super) fn show(ui: &mut Ui<'_>) {
    let Ok(handle) = ui.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as HWND;
    let size = (22. * ui.scale_factor()).round().clamp(16., 128.) as u32;
    ui.local_mut(("zoom-cursor", size), || Cursor::attach(hwnd, size), |_| {});
}

struct Cursor {
    hwnd: HWND,
    handle: HCURSOR,
}

impl Cursor {
    fn attach(hwnd: HWND, size: u32) -> Option<Self> {
        let handle = create(size);
        if handle.is_null() {
            return None;
        }
        let cursor = Self { hwnd, handle };
        // 以指针句柄区分不同图片，切换时旧图片释放资源不影响新图片。
        unsafe {
            if SetWindowSubclass(hwnd, Some(cursor_proc), handle as usize, 0) == 0 {
                return None;
            }
            // 选中时鼠标可以完全不动。等窗口库应用完本帧指针后再让窗口更新一次。
            PostMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as LPARAM);
        }
        Some(cursor)
    }
}

impl Drop for Cursor {
    fn drop(&mut self) {
        // 离开图片、进入预览或切换标签时，CPUI 会释放本帧未再声明的局部状态。
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(cursor_proc), self.handle as usize);
            if GetCursor() == self.handle {
                SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            }
            DestroyCursor(self.handle);
        }
    }
}

unsafe extern "system" fn cursor_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_SETCURSOR && wparam == hwnd as usize && lparam as u16 == HTCLIENT as u16 {
        unsafe { SetCursor(id as HCURSOR) };
        return 1;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn cursor_pixels(size: u32, hot: u32) -> Vec<[u8; 4]> {
    // 图标的加号中心在 (11, 11)，将它对齐到点击像素的中心，避免细线偏向一边。
    let scale = size as f32 / GRID;
    let shift = hot as f32 + 0.5 - 11. * scale;
    let placement = Transform::scale(scale, scale).then_translate(shift, shift);
    let paths: Vec<_> = Icon::ZOOM_IN.commands().collect();
    let mut raster = Mask::new(&paths);
    raster.size(size, size).transform(Some(placement));
    // 只有镜圈是闭合路径。填白镜面，深色背景上的加号也只显示一道笔画。
    let (lens, _) = raster.render();
    let mut rim = Stroke::new(3.4);
    let (outline, _) = raster.style(rim.cap(Cap::Round)).render();
    let (stroke, _) = raster.style(Stroke::new(1.55).cap(Cap::Round)).render();
    outline
        .into_iter()
        .zip(lens)
        .zip(stroke)
        .map(|((edge, fill), ink)| {
            // Windows 使用预乘 BGRA，笔画为深灰，外缘透明。
            let alpha = edge.max(fill);
            let gray = alpha.saturating_sub(ink - ink / 8);
            [gray, gray, gray, alpha]
        })
        .collect()
}

fn create(size: u32) -> HCURSOR {
    let hot = (size as f32 * 11.5 / GRID).floor() as u32;
    let pixels = cursor_pixels(size, hot);
    let mask = vec![0xff_u8; (size.div_ceil(16) * 2 * size) as usize];
    let side = size as i32;
    // 单色掩码按 16 位对齐。系统复制两张位图后即可释放临时 GDI 对象。
    unsafe {
        let color = CreateBitmap(side, side, 1, 32, pixels.as_ptr().cast());
        if color.is_null() {
            return null_mut();
        }
        let mask = CreateBitmap(side, side, 1, 1, mask.as_ptr().cast());
        if mask.is_null() {
            DeleteObject(color);
            return null_mut();
        }
        let cursor = CreateIconIndirect(&ICONINFO {
            fIcon: 0,
            xHotspot: hot,
            yHotspot: hot,
            hbmMask: mask,
            hbmColor: color,
        });
        DeleteObject(mask);
        DeleteObject(color);
        cursor
    }
}

#[cfg(test)]
mod tests {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Graphics::Gdi::{DeleteObject, GetBitmapBits};
    use windows_sys::Win32::UI::Shell::RemoveWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyCursor, DestroyWindow, DispatchMessageW, GetCursor, GetIconInfo,
        HTCLIENT, HWND_MESSAGE, ICONINFO, MSG, PM_REMOVE, PeekMessageW, SendMessageW, SetCursor,
        WM_SETCURSOR,
    };
    use windows_sys::core::w;

    use super::{Cursor, create, cursor_proc};

    #[test]
    fn windows_cursor_has_a_centered_plus_and_a_solid_white_lens() {
        for size in [22, 28, 33, 44] {
            let mut info = ICONINFO::default();
            let mut pixels = vec![[0_u8; 4]; (size * size) as usize];
            let bytes = (pixels.len() * 4) as i32;
            let read = unsafe {
                let cursor = create(size);
                assert!(!cursor.is_null());
                let ok = GetIconInfo(cursor, &mut info);
                DestroyCursor(cursor);
                assert_ne!(ok, 0);
                let read = GetBitmapBits(info.hbmColor, bytes, pixels.as_mut_ptr().cast());
                DeleteObject(info.hbmColor);
                DeleteObject(info.hbmMask);
                read
            };
            assert_eq!(read, bytes);
            assert_eq!(info.fIcon, 0);
            let at = |x, y| pixels[(y * size + x) as usize];
            let (x, y) = (info.xHotspot, info.yHotspot);
            let arm = size / 12;
            for point in [
                at(x, y),
                at(x - arm, y),
                at(x + arm, y),
                at(x, y - arm),
                at(x, y + arm),
            ] {
                assert!(point[0] < 90 && point[3] > 180, "{size} {point:?}");
            }
            assert_eq!(at(0, 0)[3], 0);
            let gap = size / 6;
            for col in [x - gap, x + gap] {
                for row in [y - gap, y + gap] {
                    assert_eq!(at(col, row), [255; 4], "{size} ({col}, {row})");
                }
            }
            assert!(pixels.iter().all(|p| p[0] <= p[3]));
        }
    }

    #[test]
    fn windows_updates_the_cursor_without_moving_the_mouse_and_releases_it_on_exit() {
        // 使用本线程自己的消息窗口，不激活桌面窗口，也不移动鼠标。
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            let before = GetCursor();
            let cursor = Cursor::attach(hwnd, 22).unwrap();
            let handle = cursor.handle;
            let mut message = MSG::default();
            assert_ne!(
                PeekMessageW(&mut message, hwnd, WM_SETCURSOR, WM_SETCURSOR, PM_REMOVE),
                0
            );
            DispatchMessageW(&message);
            assert_eq!(GetCursor(), handle);
            SetCursor(before);
            SendMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as isize);
            assert_eq!(GetCursor(), handle);
            drop(cursor);
            assert_ne!(GetCursor(), handle);
            SetCursor(before);
            assert_eq!(
                RemoveWindowSubclass(hwnd, Some(cursor_proc), handle as usize),
                0
            );
            DestroyWindow(hwnd);
        }
    }
}
