use std::fs;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

use cpui::{Appearance, Key, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::document::images::{Location, Settings};
use crate::editor::EditorSettings;
use crate::file::trash::DeleteMethod;
use crate::style;
use crate::tests::SettledInput;

use super::{Look, MIN, minimum_window, panel, search_settings, window_id};

const APPEARANCE: &str = "恢复外观默认值";
const FILES: &str = "恢复文件管理默认值";
const IMAGES: &str = "恢复图片与截图默认值";
const HISTORY: &str = "恢复历史版本默认值";

fn reset_buttons(h: &Harness<Fenlune>) -> Vec<String> {
    h.all(Role::Button)
        .into_iter()
        .filter_map(|button| button.name().map(str::to_owned))
        .filter(|name| name.starts_with("恢复") && name.ends_with("默认值"))
        .collect()
}

#[test]
fn each_page_resets_only_its_preferences_and_leaves_files_and_registration_alone() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let photos = root.join("个人图片");
    let trash = root.join("旧回收目录");
    fs::create_dir(&photos).unwrap();
    fs::create_dir(&trash).unwrap();
    fs::write(photos.join("保留.png"), [1, 2, 3]).unwrap();
    fs::write(trash.join("保留.md"), "原稿").unwrap();
    crate::app::config::seed(
        root,
        serde_json::json!({"indent_width":4,"auto_pair":false,"other":1,
        "delete_method":"permanent","confirm_delete":false,"trash_directory":trash,
        "image_location":"assets","image_directory":photos,"remote_images":"click",
        "history":{"enabled":false,"interval_minutes":15},"shortcuts":{"new":"f3"},"auto_update":false}),
    );
    let mut h = panel(root);
    h.click_and_settle(Role::RadioButton, "深色");
    h.click(Role::Slider, "正文字号");
    h.key(Key::Left);
    h.click_and_settle(Role::Switch, "快速调节字号");
    assert!(h.ctx.theme().is_dark());
    assert_eq!(h.app.preferences.look.font_size, 17);
    assert!(h.app.preferences.look.wheel_zoom);
    let look = h.app.preferences.look.clone();
    drop(h);
    let mut h = panel(root);
    assert_eq!(h.app.preferences.look, look);
    assert!(h.ctx.theme().is_dark());
    assert_eq!(reset_buttons(&h), [APPEARANCE]);
    assert_eq!(h.app.tabs.images.shared(), Some(photos.as_path()));
    assert_eq!(h.app.tabs.trash.directory.as_deref(), Some(trash.as_path()));
    let editor = h.app.tabs.editing;
    assert!(!editor.auto_pair);
    let button = h.get(Role::Button, APPEARANCE).rect();
    h.scroll_at((640., 500.), 0., 1200.);
    h.settle();
    assert_eq!(h.get(Role::Button, APPEARANCE).rect(), button);
    h.click_and_settle(Role::Button, APPEARANCE);
    assert!(reset_buttons(&h).is_empty());
    assert_eq!(h.app.preferences.look, Look::default());
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    let reopened = panel(root);
    assert_eq!(reopened.app.preferences.look, Look::default());
    assert_eq!(reopened.app.tabs.images.shared(), Some(photos.as_path()));
    assert_eq!(reopened.app.tabs.images.location, Location::Assets);
    assert!(!reopened.app.preferences.history.enabled);
    assert_eq!(reopened.app.tabs.trash.method, DeleteMethod::Permanent);

    h.click_and_settle(Role::Button, "图片与截图");
    assert!(h.find(Role::Button, "选择文件夹…").is_none());
    h.click_and_settle(Role::Button, IMAGES);
    let reopened = panel(root);
    assert_eq!(reopened.app.tabs.images, Settings::defaults(root));
    assert_eq!(
        reopened.app.tabs.trash.directory.as_deref(),
        Some(trash.as_path())
    );
    assert!(!reopened.app.preferences.history.enabled);

    h.click_and_settle(Role::Button, "文件管理");
    #[cfg(windows)]
    let registration = h.app.preferences.panel.association.clone();
    h.click_and_settle(Role::Button, FILES);
    #[cfg(windows)]
    assert_eq!(h.app.preferences.panel.association, registration);
    let reopened = panel(root);
    assert_eq!(reopened.app.tabs.trash.method, DeleteMethod::System);
    assert_eq!(reopened.app.preferences.history.interval_minutes.get(), 15);
    h.click_and_settle(Role::Button, "历史版本");
    h.click_and_settle(Role::Button, HISTORY);
    let saved = crate::app::config::saved(root);
    assert_eq!(saved["auto_update"], false);
    assert_eq!(saved["shortcuts"]["new"], "f3");
    assert_eq!(saved["indent_width"], 4);
    assert_eq!(saved["auto_pair"], false);
    assert!(saved["image_directory"].is_null() && saved["trash_directory"].is_null());
    assert_eq!(saved["other"], 1);
    assert_eq!(fs::read(photos.join("保留.png")).unwrap(), [1, 2, 3]);
    assert_eq!(fs::read_to_string(trash.join("保留.md")).unwrap(), "原稿");
    let loaded = panel(root);
    for app in [&h, &loaded] {
        assert!(reset_buttons(app).is_empty());
        assert_eq!(app.app.preferences.look, Look::default());
        assert_eq!(app.app.appearance(), Appearance::System);
        assert_eq!(app.app.tabs.images, Settings::defaults(root));
        assert_eq!(app.app.tabs.trash.method, DeleteMethod::System);
        assert!(app.app.tabs.trash.confirm);
        assert_eq!(
            app.app.tabs.trash.directory.as_deref(),
            Some(root.join("trash").as_path())
        );
        assert_eq!(app.app.tabs.editing, editor);
        assert_eq!(
            app.app.preferences.history,
            crate::app::versions::Settings::default()
        );
    }
    h.ctx.set_system_dark(false);
    h.settle();
    assert!(!h.ctx.theme().is_dark());
    h.ctx.set_system_dark(true);
    h.settle();
    assert!(h.ctx.theme().is_dark());
}

#[test]
fn reset_stays_on_its_page_at_minimum_size_and_search_and_about_have_none() {
    for scale in [1., 2.] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        crate::app::config::seed(
            root,
            serde_json::json!({"font_size":19,"auto_pair":false,"confirm_delete":false,"image_location":"assets",
            "history":{"enabled":false},"shortcuts":{"copy":"none","bold":"none"}}),
        );
        let mut h = panel(root);
        minimum_window(&mut h, scale);
        for (page, reset) in [
            ("外观", APPEARANCE),
            ("文件管理", FILES),
            ("图片与截图", IMAGES),
            ("历史版本", HISTORY),
            ("编辑器", "恢复编辑器默认值"),
            ("快捷键", "恢复快捷键默认值"),
        ] {
            h.click_and_settle(Role::Button, page);
            assert_eq!(reset_buttons(&h), [reset]);
            let button = h.get(Role::Button, reset).rect();
            assert!(
                button.right() < MIN.0 && button.bottom() < MIN.1 && button.y > 40.,
                "{page} {scale} {button:?}"
            );
            if page == "外观" {
                assert!(h.get(Role::Slider, "正文字号").rect().right() < MIN.0);
            }
            h.scroll_at((510., 315.), 0., 1800.);
            h.settle();
            assert_eq!(button, h.get(Role::Button, reset).rect());
        }
        search_settings(&mut h, "删除前确认");
        assert!(reset_buttons(&h).is_empty());
        h.key_and_settle(Key::Enter);
        assert_eq!(reset_buttons(&h), [FILES]);
        h.click_and_settle(Role::Button, "关于");
        assert!(reset_buttons(&h).is_empty());
        for (page, reset) in [
            ("编辑器", "恢复编辑器默认值"),
            ("快捷键", "恢复快捷键默认值"),
        ] {
            h.click_and_settle(Role::Button, page);
            h.click_and_settle(Role::Button, reset);
            assert!(reset_buttons(&h).is_empty());
            assert!(!h.app.tabs.trash.confirm);
        }
        assert_eq!(h.app.tabs.editing, EditorSettings::default());
        h.click_and_settle(Role::Button, "文件管理");
        h.click_and_settle(Role::Button, FILES);
        assert!(h.app.tabs.trash.confirm);
        assert!(reset_buttons(&h).is_empty());
    }
}

#[test]
fn a_blocked_default_trash_folder_only_prevents_resetting_file_preferences() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let trash = root.join("自定义回收站");
    fs::create_dir(&trash).unwrap();
    fs::write(root.join("trash"), "已有文件").unwrap();
    crate::app::config::seed(
        root,
        serde_json::json!({"trash_directory":trash,"confirm_delete":false,"font_size":21}),
    );
    let mut h = panel(root);
    h.click_and_settle(Role::Button, APPEARANCE);
    assert_eq!(panel(root).app.preferences.look, Look::default());
    h.click_and_settle(Role::Button, "文件管理");
    let before = fs::read(root.join("settings.json")).unwrap();
    h.click_and_settle(Role::Button, FILES);
    assert_eq!(reset_buttons(&h), [FILES]);
    assert!(!h.app.tabs.trash.confirm);
    assert_eq!(h.app.tabs.trash.directory.as_deref(), Some(trash.as_path()));
    assert_eq!(fs::read(root.join("settings.json")).unwrap(), before);
    assert_eq!(fs::read_to_string(root.join("trash")).unwrap(), "已有文件");
}

#[test]
fn unreadable_json_does_not_reset_any_preferences() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"font_size":22,"delete_method":"fenlune","image_location":"assets"}),
    );
    let mut h = panel(dir.path());
    let json = dir.path().join("settings.json");
    fs::write(&json, [255, 254]).unwrap();
    for (page, reset) in [
        ("外观", APPEARANCE),
        ("图片与截图", IMAGES),
        ("文件管理", FILES),
    ] {
        h.click_and_settle(Role::Button, page);
        h.click_and_settle(Role::Button, reset);
        assert_eq!(reset_buttons(&h), [reset]);
    }
    assert_eq!(h.app.preferences.look.font_size, 22);
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::Fenlune);
    assert_eq!(fs::read(&json).unwrap(), [255, 254]);
}

#[cfg(windows)]
#[test]
fn locked_settings_prevent_partial_appearance_reset_and_allow_retry() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"theme":"dark","wheel_zoom":true,"confirm_delete":false,"image_location":"assets"}),
    );
    let mut h = panel(dir.path());
    let json = dir.path().join("settings.json");
    let before = fs::read(&json).unwrap();
    let lock = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&json)
        .unwrap();
    h.click_and_settle(Role::Button, APPEARANCE);
    assert!(h.ctx.theme().is_dark());
    assert!(h.app.preferences.look.wheel_zoom);
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert!(!h.app.tabs.trash.confirm);
    assert_eq!(fs::read(&json).unwrap(), before);
    drop(lock);
    h.click_and_settle(Role::Button, APPEARANCE);
    assert!(reset_buttons(&h).is_empty());
    let saved = crate::app::config::saved(dir.path());
    assert_eq!(saved["theme"], "system");
    assert_eq!(saved["confirm_delete"], false);
    assert_eq!(saved["image_location"], "assets");
}

#[test]
fn appearance_defaults_work_in_memory_without_a_preferences_folder() {
    let setup = Setup::new()
        .size(960, 680)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::default());
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.settle();
    assert!(reset_buttons(&h).is_empty());
    h.click_and_settle(Role::Switch, "快速调节字号");
    assert_eq!(reset_buttons(&h), [APPEARANCE]);
    h.click_and_settle(Role::Button, APPEARANCE);
    assert_eq!(h.app.preferences.look, Look::default());
    assert_eq!(h.app.tabs.images, Settings::default());
    assert!(h.app.tabs.trash.directory.is_none());
    assert!(reset_buttons(&h).is_empty());
}
