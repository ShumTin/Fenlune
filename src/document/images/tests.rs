use std::fs;
#[cfg(windows)]
use std::io::{Read, Write};
#[cfg(windows)]
use std::net::TcpListener;
use std::path::Path;
#[cfg(windows)]
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};

use cpui::{Bitmap, ClipboardImage};
use tempfile::tempdir;

use crate::reader::Reader;

use super::{Settings, address_from, fitted, load, resolve};

#[test]
fn svg_renders_the_readme_artwork_and_preserves_alpha() {
    let logo = super::decode(include_bytes!("../../../assets/fenlune.svg")).unwrap();
    assert_eq!(logo.size(), (1024, 1024));
    assert_eq!(logo.rgba()[3], 0);
    let badges = super::decode(include_bytes!("../../../docs/images/badges.svg")).unwrap();
    assert_eq!(badges.size(), (284, 22));
    assert!(
        badges
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 220 && p[3] > 200)
            .count()
            > 40
    );
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><rect width="4" height="4" fill="red" opacity=".5"/></svg>"#;
    let image = super::decode(svg).unwrap();
    assert_eq!(&image.rgba()[..4], &[255, 0, 0, 128]);
}

#[test]
fn svg_never_loads_other_images_or_allocates_oversized_canvases() {
    let nested = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%3E%3Crect%20width='4'%20height='4'/%3E%3C/svg%3E" width="4" height="4"/></svg>"#;
    assert!(super::decode(nested).is_none_or(|image| image.rgba().iter().all(|v| *v == 0)));
    for invalid in [
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="99999" height="99999"/>"#,
        r#"<!DOCTYPE svg [<!ENTITY e "x">]><svg xmlns="http://www.w3.org/2000/svg"><text>&e;</text></svg>"#,
        "<html><svg/></html>",
        "<svg",
    ] {
        assert!(super::decode(invalid.as_bytes()).is_none());
    }
}

#[test]
fn remote_only_recognizes_web_images_without_credentials() {
    for link in [
        "file://a.png",
        "ftp://a.png",
        "data:image/png,aaa",
        "//example.org/a.png",
        "https://user:pw@example.org/a.png",
        "https://a\nb/",
        "https:///empty",
        "http://a\\b",
    ] {
        assert!(super::remote_url(link).is_none(), "{link}");
    }
    assert_eq!(
        super::remote_url("HTTPS://example.org/图?x=1&y=2#test"),
        Some("HTTPS://example.org/图?x=1&y=2")
    );
}

#[cfg(windows)]
#[test]
fn remote_download_keeps_the_query_handles_redirects_and_does_not_send_cookies() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/图%20a?v=2&x=%25#段落",
        server.local_addr().unwrap()
    );
    server.set_nonblocking(true).unwrap();
    let task = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(8);
        for path in ["/%E5%9B%BE%20a?v=2&x=%25", "/1000"] {
            let mut socket = loop {
                if let Ok((socket, _)) = server.accept() {
                    break socket;
                }
                assert!(Instant::now() < deadline, "未收到请求");
                thread::sleep(Duration::from_millis(5));
            };
            // Windows 上新连接继承监听器的非阻塞模式，连接建立时请求头可能还没到。
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut buf = [0; 2048];
            let mut n = 0;
            while !buf[..n].ends_with(b"\r\n\r\n") {
                let count = socket.read(&mut buf[n..]).unwrap();
                assert!(count > 0, "未读到完整的图片请求头");
                n += count;
            }
            let request = String::from_utf8_lossy(&buf[..n]);
            assert!(request.starts_with(&format!("GET {path} ")), "{request}");
            for name in ["cookie:", "authorization:", "referer:"] {
                assert!(!request.to_ascii_lowercase().contains(name));
            }
            if path == "/1000" {
                let png = shot();
                write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", png.png().len()).unwrap();
                socket.write_all(png.png()).unwrap();
            } else {
                socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: /1000\r\nSet-Cookie: image=abc\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            }
        }
    });
    let image = super::download(&url, &AtomicBool::new(false))
        .unwrap_or_else(|| panic!("{}", std::io::Error::last_os_error()));
    assert_eq!(image.size(), (2, 1));
    task.join().unwrap();
}

fn shot() -> ClipboardImage {
    let bitmap = Bitmap::from_rgba(2, 1, vec![30, 60, 90, 255, 20, 70, 80, 255]).unwrap();
    ClipboardImage::from_bitmap(&bitmap).unwrap()
}

#[test]
fn screenshots_share_a_lazy_directory_and_never_overwrite_one_another() {
    let root = tempdir().unwrap();
    let settings = Settings::load(root.path());
    let dir = root.path().join("images");
    assert!(!dir.exists());
    let a = settings.paste(None, shot()).unwrap();
    let b = settings
        .paste(Some(&root.path().join("手记.md")), shot())
        .unwrap();
    assert_ne!(a, b);
    for address in [a, b] {
        let path = resolve(None, address.trim_matches(['<', '>'])).unwrap();
        assert_eq!(path.parent(), Some(dir.as_path()));
        assert_eq!(fs::read(&path).unwrap(), shot().png());
        assert_eq!(
            load(&path).unwrap().rgba(),
            &[30, 60, 90, 255, 20, 70, 80, 255]
        );
    }
}

#[test]
fn local_targets_decode_exactly_once_and_dont_fetch_urls_or_network_shares() {
    let root = tempdir().unwrap();
    let note = root.path().join("文稿.md");
    assert_eq!(
        resolve(Some(&note), "图 集/夜景%23%2520.png"),
        Some(root.path().join("图 集/夜景#%20.png"))
    );
    for url in [
        "https://invalid/a.png",
        "http%3A//a/b",
        "data:image/png;base64,a",
        "file://server/share/a",
        "//server/a",
        "%5c%5cserver%5ca",
        r"\\?\C:\e.png",
        "note.md:alt.png",
        "x%00.jpg",
    ] {
        assert_eq!(resolve(Some(&note), url), None, "{url}");
    }
    assert!(resolve(None, "relative.png").is_none());
}

#[test]
fn screenshot_location_alone_determines_the_path_even_with_legacy_overrides() {
    for (location, mode) in [
        ("assets", "auto"),
        ("assets", "absolute"),
        ("assets", "relative"),
        ("shared", "relative"),
        ("shared", "auto"),
        ("shared", "absolute"),
    ] {
        let root = tempdir().unwrap();
        let note = root.path().join("手记.md");
        let folder = root.path().join("图片 #20%");
        crate::app::config::seed(
            root.path(),
            serde_json::json!({"image_location":location,"path":mode,"image_directory":folder}),
        );
        let settings = Settings::load(root.path());
        let address = settings.paste(Some(&note), shot()).unwrap();
        let address = address.trim_matches(['<', '>']);
        let path = resolve(Some(&note), address).unwrap();
        let expected = if location == "assets" {
            assert!(address.starts_with("assets/shot-"), "{address}");
            root.path().join("assets")
        } else {
            assert_eq!(resolve(None, address).as_ref(), Some(&path));
            folder
        };
        assert_eq!(path.parent(), Some(expected.as_path()));
        assert_eq!(fs::read(path).unwrap(), shot().png());
    }
}

#[test]
fn a_bad_custom_directory_does_not_silently_write_to_the_default_folder() {
    let root = tempdir().unwrap();
    crate::app::config::seed(
        root.path(),
        serde_json::json!({"image_directory":"relative"}),
    );
    let settings = Settings::load(root.path());
    assert!(settings.paste(None, shot()).is_err());
    assert!(!root.path().join("images").exists());
}

#[test]
fn shared_screenshots_stay_absolute_on_first_save_even_with_legacy_relative_mode() {
    let root = tempdir().unwrap();
    crate::app::config::seed(
        root.path(),
        serde_json::json!({"image_location":"shared","path":"relative"}),
    );
    let settings = Settings::load(root.path());
    let address = settings.paste(None, shot()).unwrap();
    let doc = root.path().join("notes/文稿.md");
    fs::create_dir(root.path().join("notes")).unwrap();
    let source = format!("![截图]({address})");
    assert_eq!(settings.for_new_path(&source, None, &doc).unwrap(), None);
    let reader = Reader::parse(&source);
    let file = resolve(None, &reader.blocks[0].pictures[0].target).unwrap();
    assert_eq!(fs::read(file).unwrap(), shot().png());
}

#[test]
fn existing_images_are_relative_when_possible_and_absolute_across_drives() {
    let root = tempdir().unwrap();
    let note = root.path().join("笔记/正文.md");
    let file = root.path().join("图集/一.png");
    assert_eq!(address_from(Some(&note), &file), "../图集/一.png");
    if cfg!(windows) {
        assert_eq!(
            address_from(
                Some(Path::new(r"C:\笔记\正文.md")),
                Path::new(r"D:\图集\一.png")
            ),
            "D:/图集/一.png"
        );
        assert!(resolve(Some(Path::new(r"\\server\share\a.md")), "a.png").is_none());
    }
}

#[test]
fn changing_the_default_folder_does_not_redirect_staged_images_on_first_save() {
    let root = tempdir().unwrap();
    crate::app::config::seed(
        root.path(),
        serde_json::json!({"image_location":"assets","path":"absolute"}),
    );
    let mut settings = Settings::load(root.path());
    let address = settings.paste(None, shot()).unwrap();
    let body = format!("![截图]({address})");
    settings.location = super::Location::Shared;
    let note = root.path().join("草稿.md");
    let saved = settings.for_new_path(&body, None, &note).unwrap().unwrap();
    assert!(saved.starts_with("![截图](assets/shot-"), "{saved}");
    assert!(!root.path().join("images").exists());
    let reader = Reader::parse(&saved);
    let path = resolve(Some(&note), &reader.blocks[0].pictures[0].target).unwrap();
    assert_eq!(fs::read(path).unwrap(), shot().png());
}

#[test]
fn draft_transfer_only_updates_real_images_and_preserves_conflicting_files() {
    let root = tempdir().unwrap();
    crate::app::config::seed(root.path(), serde_json::json!({"image_location":"assets"}));
    let settings = Settings::load(root.path());
    let address = settings.paste(None, shot()).unwrap();
    let staged = resolve(None, address.trim_matches(['<', '>'])).unwrap();
    assert_eq!(staged.parent().unwrap(), root.path().join("draft-images"));
    let note = root.path().join("新文稿.md");
    let folder = root.path().join("assets");
    fs::create_dir(&folder).unwrap();
    let other = folder.join(staged.file_name().unwrap());
    fs::write(&other, b"already exists").unwrap();
    let prose = format!("`![截图]({address})` 和 [链接]({address})\n\n");
    let body = format!("{prose}![说明|48]({address} \"标题\")\n\n![]({address})");
    let saved = settings.for_new_path(&body, None, &note).unwrap().unwrap();
    assert!(saved.starts_with(&prose));
    assert!(saved.contains("![说明|48](assets/"));
    assert!(saved.contains(" \"标题\")"));
    assert_eq!(fs::read(other).unwrap(), b"already exists");
    assert_eq!(fs::read(staged).unwrap(), shot().png());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
}

#[test]
fn fit_keeps_the_native_size_and_clamps_only_the_display_width() {
    assert_eq!(fitted((640, 360), None, 700.), (640., 360.));
    assert_eq!(fitted((1280, 720), None, 640.), (640., 360.));
    assert_eq!(fitted((200, 400), Some(320), 500.), (320., 640.));
    assert_eq!(fitted((200, 400), Some(320), 120.), (120., 240.));
}

#[test]
fn preview_rejects_oversized_dimensions_and_damaged_files() {
    let root = tempdir().unwrap();
    let path = root.path().join("示例.png");
    let mut png = shot().png().to_vec();
    // 只修改头部尺寸，不在测试进程中分配大图的像素。
    png[16..20].copy_from_slice(&8193u32.to_be_bytes());
    png[20..24].copy_from_slice(&8193u32.to_be_bytes());
    let error = Bitmap::from_png(&png).err().unwrap();
    assert!(error.to_string().contains("too large"));
    fs::write(&path, &png).unwrap();
    assert!(load(&path).is_none());
    for damaged in [&png[..12], b"\xff\xd8\xff", b"RIFF\0\0\0\0WEBP", b""] {
        fs::write(&path, damaged).unwrap();
        assert_eq!(
            super::try_load(&path).err().unwrap().kind(),
            std::io::ErrorKind::InvalidData
        );
    }
}
