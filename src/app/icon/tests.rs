use std::env;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetBitmapBits, GetObjectW};
use windows_sys::Win32::UI::Shell::SHDefExtractIconW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyIcon, DestroyWindow, GetIconInfo, HICON, HWND_MESSAGE, ICON_BIG,
    ICON_SMALL, ICONINFO, SendMessageW, WM_GETICON,
};
use windows_sys::core::w;

use super::attach;

fn current(hwnd: HWND, kind: u32) -> HICON {
    unsafe { SendMessageW(hwnd, WM_GETICON, kind as usize, 0) as HICON }
}

fn read_pixels(handle: HICON, size: usize) -> Vec<[u8; 4]> {
    let mut info = ICONINFO::default();
    let mut bitmap = BITMAP::default();
    let mut pixels = vec![[0u8; 4]; size * size];
    let bytes = (pixels.len() * 4) as i32;
    let read = unsafe {
        assert_ne!(GetIconInfo(handle, &mut info), 0);
        GetObjectW(
            info.hbmColor,
            size_of::<BITMAP>() as i32,
            (&raw mut bitmap).cast(),
        );
        let read = GetBitmapBits(info.hbmColor, bytes, pixels.as_mut_ptr().cast());
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        read
    };
    assert_eq!(read, bytes);
    assert_eq!(
        (bitmap.bmWidth, bitmap.bmHeight),
        (size as i32, size as i32)
    );
    pixels
}

fn check_art(handle: HICON, size: usize) {
    let pixels = read_pixels(handle, size);
    // 直接检查系统返回的图标。圆角透明，白色字干与星芒均应区别于墨蓝底色。
    let at = |x: usize, y: usize| pixels[(y * size / 100) * size + x * size / 100];
    assert_eq!(at(0, 0)[3], 0);
    let [blue, _, red, alpha] = at(22, 22);
    assert!(blue > red && red < 90 && alpha == 255);
    // 右下月弧应比旁边的底色更亮，且保留银蓝色调。
    let [blue, _, red, alpha] = at(82, 82);
    assert!(blue > red && red > at(70, 70)[2].saturating_add(35) && alpha == 255);
    for point in [at(39, 48), at(65, 63)] {
        assert!(
            point[2] > 170 && point[3] == 255,
            "{size} 像素图标 {point:?}"
        );
    }
}

#[test]
fn shell_extracts_the_document_by_resource_id_at_details_and_large_icon_sizes() {
    let exe: Vec<_> = env::current_exe()
        .unwrap()
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    for scale in [100, 150, 200] {
        let small = 16 * scale / 100;
        let large = 48 * scale / 100;
        let mut detail = null_mut();
        let mut tile = null_mut();
        // 按注册表 DefaultIcon 使用的负编号从真实 PE 中取出两种图标。
        let result = unsafe {
            SHDefExtractIconW(
                exe.as_ptr(),
                -2,
                0,
                &mut tile,
                &mut detail,
                (large | small << 16) as u32,
            )
        };
        assert_eq!(result, 0);
        for (handle, size) in [(detail, small), (tile, large)] {
            let pixels = read_pixels(handle, size);
            unsafe { DestroyIcon(handle) };
            let at = |x: usize, y: usize| pixels[(y * size / 100) * size + x * size / 100];
            assert_eq!(at(2, 20)[3], 0);
            assert!(at(23, 20)[2] > 200 && at(23, 20)[3] == 255);
            assert!(at(34, 49)[2] < 110, "月弧应比纸面深，尺寸为 {size}");
            assert!(at(80, 9)[3] < 16, "纸张右上角应透明，尺寸为 {size}");
        }
    }
}

#[test]
fn window_icons_follow_dpi_and_only_release_their_own_handles() {
    // 只创建本线程的消息窗口，不改变桌面焦点或显示缩放。
    let hwnd = unsafe {
        CreateWindowExW(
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
        )
    };
    assert!(!hwnd.is_null());
    let mut installed = None;
    for scale in [100, 125, 150, 175, 200, 225, 250, 300, 400] {
        let dpi = 96 * scale / 100;
        let small = 16 * scale as usize / 100;
        drop(installed.replace(attach(hwnd, dpi)));
        check_art(current(hwnd, ICON_SMALL), small);
        check_art(current(hwnd, ICON_BIG), small * 2);
    }
    drop(installed);
    assert!(current(hwnd, ICON_SMALL).is_null());
    assert!(current(hwnd, ICON_BIG).is_null());
    unsafe { DestroyWindow(hwnd) };
}
