use std::fs;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use cpui::{App, Appearance, Bitmap, ClipboardImage, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::{Edition, Fenlune};
use crate::document::images::{self, Location};
use crate::file::trash::{DeleteMethod, SelectedFile};
use crate::tests::choose_path;
use crate::{launch_with_data, window_options};

use super::{DataRoot, windows};

fn resolve(record: Option<&Path>, exe: &Path, local: &Path) -> Result<DataRoot, String> {
    windows::select(
        Ok(record.map(Path::to_owned)),
        || Ok(exe.to_owned()),
        Some(local.to_owned()),
    )
}

#[test]
fn registered_path_selects_the_installation_without_reading_portable_preferences() {
    let temp = tempdir().unwrap();
    let local = temp.path().join("用户");
    let exe = temp.path().join("应用 程序").join("fenlune.exe");
    let registered = exe.with_file_name("FENLUNE.EXE");
    let data = exe.parent().unwrap().join("data");
    let portable = local.join("Fenlune");
    fs::create_dir_all(&portable).unwrap();
    crate::app::config::seed(&portable, serde_json::json!({"theme":"dark"}));

    let root = resolve(Some(&registered), &exe, &local).unwrap();
    assert_eq!(root.edition, Edition::Installed);
    assert_eq!(root.path, data);
    let app = launch_with_data(None, Ok(root));
    assert_eq!(app.appearance(), Appearance::System);
    assert_eq!(
        app.tabs.images.shared(),
        Some(data.join("images").as_path())
    );
    assert_eq!(app.tabs.trash.directory, Some(data.join("trash")));
    assert!(data.join("trash").is_dir());
    assert_eq!(fs::read_dir(&portable).unwrap().count(), 1);
    assert_eq!(crate::app::config::saved(&portable)["theme"], "dark");
}

#[test]
fn missing_record_and_moved_or_renamed_executables_keep_the_portable_root() {
    let temp = tempdir().unwrap();
    let local = temp.path().join("用户");
    let installed = temp.path().join("原目录").join("fenlune.exe");
    let moved = temp.path().join("另一个目录").join("fenlune.exe");
    let renamed = installed.with_file_name("fenlune-copy.exe");
    for (record, exe) in [
        (None, &installed),
        (Some(&installed), &moved),
        (Some(&installed), &renamed),
    ] {
        let adjacent = exe.parent().unwrap().join("data");
        fs::create_dir_all(&adjacent).unwrap();
        crate::app::config::seed(&adjacent, serde_json::json!({"theme":"dark"}));
        let root = resolve(record.map(PathBuf::as_path), exe, &local).unwrap();
        assert_eq!(root.edition, Edition::Portable);
        assert_eq!(root.path, local.join("Fenlune"));
        let app = launch_with_data(None, Ok(root));
        assert_eq!(app.appearance(), Appearance::System);
        assert!(local.join("Fenlune/trash").is_dir());
        assert_eq!(fs::read_dir(&adjacent).unwrap().count(), 1);
    }
}

#[test]
fn ambiguous_paths_and_read_errors_never_choose_a_fallback() {
    let exe = Path::new(r"C:\程序\fenlune.exe");
    let local = Path::new(r"C:\用户");
    for path in [
        "",
        "fenlune.exe",
        r"C:fenlune.exe",
        r"\目录\fenlune.exe",
        r"C:\目录",
        r"C:\错|误\fenlune.exe",
        r"C:\目录\文稿.md:fenlune.exe",
        r#""C:\目录\fenlune.exe""#,
        r"\\主机\目录\fenlune.exe",
    ] {
        assert!(
            resolve(Some(Path::new(path)), exe, local).is_err(),
            "{path}"
        );
    }
    assert!(
        windows::select(
            Err(io::ErrorKind::PermissionDenied.into()),
            || Ok(exe.into()),
            Some(local.into())
        )
        .is_err()
    );
    assert!(
        windows::select(
            Ok(Some(exe.into())),
            || Err(io::ErrorKind::PermissionDenied.into()),
            Some(local.into())
        )
        .is_err()
    );
    let installed = windows::select(
        Ok(Some(exe.into())),
        || Ok(r"\\?\C:\程序\fenlune.exe".into()),
        None,
    )
    .unwrap();
    assert_eq!(installed.path, Path::new(r"C:\程序\data"));
}

fn settings(app: Fenlune) -> Harness<Fenlune> {
    let mut h = Harness::new(app);
    let panel = Window::named("settings");
    h.ctx.set_windows(panel, &[Window::MAIN, panel]);
    h.resize(960, 680);
    h.settle();
    h
}

fn search(h: &mut Harness<Fenlune>, name: &str) {
    h.shortcut(Shortcut::command('f'));
    h.type_text(name);
    h.settle();
    h.key(Key::Enter);
    h.settle();
}

#[test]
fn long_directories_keep_the_actions_visible_at_minimum_size_and_copy_the_full_path() {
    let temp = tempdir().unwrap();
    let exe = temp
        .path()
        .join("含空格的安装路径".repeat(10))
        .join("fenlune.exe");
    let data = resolve(Some(&exe), &exe, temp.path()).unwrap();
    let root = data.path.clone();
    let mut h = settings(launch_with_data(None, Ok(data)));
    h.resize(660, 400);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    for (query, name, path) in [
        ("统一目录", "截图", root.join("images")),
        ("回收站目录", "回收站", root.join("trash")),
    ] {
        search(&mut h, query);
        let copy = format!("复制{name}路径");
        for button in [format!("打开{name}目录"), copy.clone()] {
            let rect = h.get(Role::Button, &button).rect();
            assert!(
                rect.y > 40. && rect.bottom() < 400. && rect.right() < 660.,
                "{button} {rect:?}"
            );
        }
        assert_eq!(
            h.click(Role::Button, &copy).clipboard.as_deref(),
            path.to_str()
        );
    }
}

#[test]
fn a_locked_installed_config_keeps_the_saved_value_without_writing_to_portable_storage() {
    let temp = tempdir().unwrap();
    let exe = temp.path().join("程序.exe");
    let local = temp.path().join("本机");
    let config = temp.path().join("data/settings.json");
    fs::create_dir(config.parent().unwrap()).unwrap();
    let original = br#"{"theme":"dark","other":"yes"}"#;
    fs::write(&config, original).unwrap();
    let locked = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&config)
        .unwrap();
    let mut h = settings(launch_with_data(None, resolve(Some(&exe), &exe, &local)));
    h.click(Role::RadioButton, "浅色");
    h.settle();
    assert_eq!(h.app.appearance(), Appearance::Dark);
    assert_eq!(fs::read(&config).unwrap(), original);
    assert!(!local.exists());
    drop(locked);
    h.click(Role::RadioButton, "浅色");
    h.settle();
    assert_eq!(h.app.appearance(), Appearance::Light);
    let updated = crate::app::config::saved(config.parent().unwrap());
    assert_eq!(updated["other"], "yes");
    assert_eq!(updated["theme"], "light");
    assert!(!local.exists());
}

#[test]
fn concurrent_editions_display_save_and_reset_their_own_directories() {
    let temp = tempdir().unwrap();
    let local = temp.path().join("本机 用户");
    let exe = temp.path().join("安装 甲").join("fenlune.exe");
    let copy = temp.path().join("下载").join("fenlune.exe");
    let installed = exe.parent().unwrap().join("data");
    let portable = local.join("Fenlune");
    let custom = temp.path().join("自定义图片");
    let bin = temp.path().join("自定义回收站");
    fs::create_dir(&custom).unwrap();
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("保留.md"), "旧文").unwrap();
    fs::write(custom.join("保留.png"), b"picture").unwrap();
    let start = |path| launch_with_data(None, resolve(Some(&exe), path, &local));
    let mut a = settings(start(&exe));
    let mut b = settings(start(&copy));
    a.click(Role::RadioButton, "深色");
    b.click(Role::RadioButton, "浅色");
    for (h, root) in [(&mut a, &installed), (&mut b, &portable)] {
        h.settle();
        assert!(h.find(Role::Label, "本机数据").is_none());
        assert!(h.find(Role::Label, root.to_str().unwrap()).is_none());
        assert!(h.find(Role::Button, "打开数据目录").is_none());
        assert!(h.find(Role::Button, "复制数据路径").is_none());
        for (query, button, dir) in [
            ("统一目录", "复制截图路径", root.join("images")),
            ("回收站目录", "复制回收站路径", root.join("trash")),
        ] {
            search(h, query);
            h.get(Role::Label, dir.to_str().unwrap());
            assert_eq!(
                h.click(Role::Button, button).clipboard.as_deref(),
                dir.to_str()
            );
        }
        h.shortcut(Shortcut::command('f'));
        h.type_text("应用数据目录");
        h.settle();
        h.get(Role::Label, "没有找到匹配的设置或快捷键");
        h.key(Key::Escape);
        h.settle();
    }
    search(&mut a, "统一目录");
    a.click(Role::Button, "选择文件夹…");
    choose_path(&mut a, vec![custom.clone()]);
    a.settle();
    search(&mut a, "回收站目录");
    a.click(Role::Button, "更改目录…");
    choose_path(&mut a, vec![bin.clone()]);
    a.settle();
    assert!(!portable.join("images.ini").exists());
    let original = fs::read(portable.join("settings.json")).unwrap();
    let mut again = settings(start(&exe));
    assert_eq!(again.app.appearance(), Appearance::Dark);
    assert_eq!(again.app.tabs.images.shared(), Some(custom.as_path()));
    assert_eq!(again.app.tabs.trash.directory.as_ref(), Some(&bin));
    again.click(Role::Button, "恢复外观默认值");
    again.settle();
    let appearance_reset = start(&exe);
    assert_eq!(
        appearance_reset.tabs.images.shared(),
        Some(custom.as_path())
    );
    assert_eq!(appearance_reset.tabs.trash.directory.as_ref(), Some(&bin));
    for page in ["图片与截图", "文件管理"] {
        again.click(Role::Button, page);
        again.settle();
        again.click(Role::Button, &format!("恢复{page}默认值"));
        again.settle();
    }
    let reset = start(&exe);
    assert_eq!(reset.appearance(), Appearance::System);
    assert_eq!(
        reset.tabs.images.shared(),
        Some(installed.join("images").as_path())
    );
    assert_eq!(reset.tabs.trash.directory, Some(installed.join("trash")));
    assert_eq!(fs::read(bin.join("保留.md")).unwrap(), "旧文".as_bytes());
    assert_eq!(fs::read(custom.join("保留.png")).unwrap(), b"picture");
    let moved = temp.path().join("移动 后/原样.exe");
    assert_eq!(start(&moved).appearance(), Appearance::Light);
    assert_eq!(fs::read(portable.join("settings.json")).unwrap(), original);
    assert!(!moved.parent().unwrap().exists());
}

fn screenshot() -> ClipboardImage {
    let bitmap = Bitmap::from_rgba(1, 1, vec![17, 66, 130, 255]).unwrap();
    ClipboardImage::from_bitmap(&bitmap).unwrap()
}

#[test]
fn saved_state_images_and_trash_index_survive_restart_without_crossing_roots() {
    let temp = tempdir().unwrap();
    let local = temp.path().join("用户");
    let exe = temp.path().join("安装 目录/程序.exe");
    let copy = temp.path().join("便携/程序.exe");
    let roots = [
        (&exe, temp.path().join("安装 目录/data"), "甲", 863, Key::F2),
        (&copy, local.join("Fenlune"), "乙", 982, Key::F3),
    ];
    for (running, root, name, width, key) in &roots {
        let folder = temp.path().join(name);
        fs::create_dir(&folder).unwrap();
        let note = folder.join("笔记.md");
        fs::write(&note, name.as_bytes()).unwrap();
        let mut h = Harness::new(launch_with_data(
            Some(note.clone()),
            resolve(Some(&exe), running, &local),
        ));
        h.ctx.set_window_position(Some((50., 60.)));
        h.resize(*width, 585);
        h.app.sidebar.add_folder(folder.clone()).unwrap();
        h.settle();
        for (location, dir) in [
            (Location::Shared, "images"),
            (Location::Assets, "draft-images"),
        ] {
            h.app.tabs.images.location = location;
            let address = h.app.tabs.images.paste(None, screenshot()).unwrap();
            let written = images::resolve(None, address.trim_matches(['<', '>'])).unwrap();
            assert_eq!(written.parent(), Some(root.join(dir).as_path()));
            assert_eq!(fs::read(written).unwrap(), screenshot().png());
        }
        let relative = h.app.tabs.images.paste(Some(&note), screenshot()).unwrap();
        assert!(relative.starts_with("assets/"));
        assert_eq!(fs::read(folder.join(relative)).unwrap(), screenshot().png());
        let old = folder.join("同名.md");
        fs::write(&old, name.as_bytes()).unwrap();
        h.app.tabs.trash.method = DeleteMethod::Fenlune;
        let selected = SelectedFile::read(old.clone()).unwrap();
        let stored = selected.delete(&h.app.tabs.trash).unwrap().unwrap();
        h.app.tabs.trash.remember(&stored, &old).unwrap();
        assert_eq!(stored, root.join("trash/同名.md"));
        assert_eq!(fs::read(note).unwrap(), name.as_bytes());
        assert!(!h.app.close_requested(Window::MAIN));
        h.frame();
        assert!(h.output().close_window);
        let mut panel = settings(launch_with_data(None, resolve(Some(&exe), running, &local)));
        panel.click(Role::Button, "快捷键");
        panel.settle();
        panel.click(Role::Button, "修改新建文稿快捷键");
        panel.key(*key);
        panel.click_at((255., 52.));
        panel.settle();
        assert!(crate::app::config::saved(root)["shortcuts"]["new"].is_string());
        for obsolete in [
            "shortcuts.ini",
            "images.ini",
            "settings.ini",
            "window.txt",
            "recent.txt",
            "folders.txt",
            "trash-index.txt",
        ] {
            assert!(!root.join(obsolete).exists());
        }
    }
    for (running, root, name, width, key) in &roots {
        let app = launch_with_data(None, resolve(Some(&exe), running, &local));
        assert_eq!(window_options(&app).size, (*width as f32, 585.));
        let folder = temp.path().join(name);
        let settings = crate::app::config::saved(root);
        assert_eq!(
            settings["recent"],
            serde_json::json!([folder.join("笔记.md")])
        );
        assert_eq!(
            settings["folders"]["roots"],
            serde_json::json!([{"path": folder, "expanded": ["."]}])
        );
        assert!(root.join("trash-index.json").is_file());
        let items = app.tabs.trash.list().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original.as_ref(), Some(&folder.join("同名.md")));
        assert_eq!(fs::read(&items[0].path).unwrap(), name.as_bytes());
        let mut h = Harness::new(app);
        h.settle();
        h.key(*key);
        h.settle();
        assert!(!h.app.tabs.current().is_start());
    }
}

#[test]
fn blocked_or_uncertain_data_root_keeps_the_document_editable_and_both_roots_untouched() {
    let temp = tempdir().unwrap();
    let local = temp.path().join("用户");
    let exe = temp.path().join("fenlune.exe");
    let occupied = temp.path().join("data");
    fs::write(&occupied, "同名文件").unwrap();
    let path = temp.path().join("笔记.md");
    for root in [
        resolve(Some(&exe), &exe, &local),
        resolve(Some(Path::new("错误")), &exe, &local),
    ] {
        fs::write(&path, "正文").unwrap();
        let app = launch_with_data(Some(path.clone()), root);
        assert!(app.data_warning.is_some());
        assert!(app.tabs.trash.directory.is_none());
        assert!(app.tabs.images.paste(None, screenshot()).is_err());
        let mut h = Harness::new(app);
        h.settle();
        h.type_text("新增");
        h.settle();
        h.get(Role::Label, "草稿备份失败，请手动保存");
        h.shortcut(Shortcut::command('s'));
        h.settle();
        assert_eq!(fs::read_to_string(&path).unwrap(), "新增正文");
        assert!(!local.exists());
        assert_eq!(fs::read_to_string(&occupied).unwrap(), "同名文件");
    }
}
