use std::fs;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

use cpui::{Appearance, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::document::images::{Location, Settings};
use crate::editor::EditorSettings;
use crate::file::trash::DeleteMethod;
use crate::style;

use super::{Look, MIN, panel, window_id};

const GENERAL: &str = "恢复常规默认值";

fn reset_buttons(h: &Harness<Fenlune>) -> Vec<String> {
    h.all(Role::Button)
        .into_iter()
        .filter_map(|button| button.name().map(str::to_owned))
        .filter(|name| name.starts_with("恢复") && name.ends_with("默认值"))
        .collect()
}

#[test]
fn general_reset_covers_hidden_and_visible_groups_preserving_other_pages_and_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let photos = root.join("个人图片");
    let trash = root.join("旧回收目录");
    fs::create_dir(&photos).unwrap();
    fs::create_dir(&trash).unwrap();
    fs::write(photos.join("保留.png"), [1, 2, 3]).unwrap();
    fs::write(trash.join("保留.md"), "原稿").unwrap();
    let settings = root.join("settings.ini");
    let images = root.join("images.ini");
    let keys = root.join("shortcuts.ini");
    let keep = "\u{feff}# 保留\r\nindent_width=4\r\nauto_pair=false\r\nother=1\r\n";
    fs::write(&settings, format!(
        "{keep}theme=dark\r\nfont_size=20\r\nwheel_zoom=true\r\ndelete_method=permanent\r\nconfirm_delete=false\r\ntrash_directory={}\r\n", trash.display()
    )).unwrap();
    fs::write(
        &images,
        format!(
            "\u{feff}# 保留\r\nlocation=assets\r\ndirectory={}\r\npath=absolute\r\nother=1",
            photos.display()
        ),
    )
    .unwrap();
    fs::write(&keys, "new=f3\n").unwrap();
    let mut h = panel(root);
    assert_eq!(reset_buttons(&h), [GENERAL]);
    assert!(h.ctx.theme().is_dark());
    assert!(h.find(Role::Button, "选择文件夹…").is_none());
    assert_eq!(h.app.tabs.images.shared(), Some(photos.as_path()));
    assert_eq!(h.app.tabs.trash.directory.as_deref(), Some(trash.as_path()));
    let editor = h.app.tabs.editing;
    assert_eq!(editor.indent, 4);
    let button = h.get(Role::Button, GENERAL).rect();
    h.scroll_at((640., 500.), 0., 1200.);
    h.settle();
    assert_eq!(h.get(Role::Button, GENERAL).rect(), button);
    h.click(Role::Button, GENERAL);
    h.settle();
    assert_eq!(fs::read_to_string(&settings).unwrap(), keep);
    assert_eq!(
        fs::read_to_string(&images).unwrap(),
        "\u{feff}# 保留\r\npath=absolute\r\nother=1"
    );
    assert_eq!(fs::read_to_string(&keys).unwrap(), "new=f3\n");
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
    let dir = tempdir().unwrap();
    let root = dir.path();
    for scale in [1., 2.] {
        fs::write(
            root.join("settings.ini"),
            "indent_width=4\nconfirm_delete=false\n",
        )
        .unwrap();
        fs::write(root.join("shortcuts.ini"), "copy=none\nbold=none\n").unwrap();
        let mut h = panel(root);
        h.resize(MIN.0, MIN.1);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        for (page, reset) in [
            ("常规", GENERAL),
            ("编辑器", "恢复编辑器默认值"),
            ("快捷键", "恢复快捷键默认值"),
        ] {
            h.click(Role::Button, page);
            h.settle();
            assert_eq!(reset_buttons(&h), [reset]);
            let button = h.get(Role::Button, reset).rect();
            assert!(
                button.right() < MIN.0 && button.bottom() < MIN.1 && button.y > 40.,
                "{page} {scale} {button:?}"
            );
            if page == "常规" {
                assert!(h.get(Role::Slider, "正文字号").rect().right() < MIN.0);
            }
            h.scroll_at((510., 315.), 0., 1800.);
            h.settle();
            assert_eq!(button, h.get(Role::Button, reset).rect());
        }
        h.shortcut(Shortcut::command('f'));
        h.type_text("删除前确认");
        h.settle();
        assert!(reset_buttons(&h).is_empty());
        h.key(Key::Enter);
        h.settle();
        assert_eq!(reset_buttons(&h), [GENERAL]);
        h.click(Role::Button, "关于");
        h.settle();
        assert!(reset_buttons(&h).is_empty());
        for (page, reset) in [
            ("编辑器", "恢复编辑器默认值"),
            ("快捷键", "恢复快捷键默认值"),
        ] {
            h.click(Role::Button, page);
            h.settle();
            h.click(Role::Button, reset);
            h.settle();
            assert!(reset_buttons(&h).is_empty());
            assert!(!h.app.tabs.trash.confirm);
        }
        assert_eq!(h.app.tabs.editing, EditorSettings::default());
        h.click(Role::Button, "常规");
        h.settle();
        h.click(Role::Button, GENERAL);
        h.settle();
        assert!(h.app.tabs.trash.confirm);
        assert!(reset_buttons(&h).is_empty());
    }
}

#[test]
fn unreadable_image_config_does_not_reset_the_other_general_preferences() {
    let dir = tempdir().unwrap();
    let settings = dir.path().join("settings.ini");
    let images = dir.path().join("images.ini");
    let original = "font_size=22\ndelete_method=fenlune\n";
    fs::write(&settings, original).unwrap();
    fs::write(&images, "location=assets\n").unwrap();
    let mut h = panel(dir.path());
    fs::write(&images, [255, 254]).unwrap();
    h.click(Role::Button, GENERAL);
    h.settle();
    assert_eq!(h.app.preferences.look.font_size, 22);
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::Fenlune);
    assert_eq!(fs::read(&images).unwrap(), [255, 254]);
    assert_eq!(fs::read_to_string(settings).unwrap(), original);
    assert_eq!(reset_buttons(&h), [GENERAL]);
}

#[cfg(windows)]
#[test]
fn a_locked_image_config_rolls_back_the_first_write_and_can_be_retried() {
    let dir = tempdir().unwrap();
    let settings = dir.path().join("settings.ini");
    let original = "\u{feff}# 保留\r\ntheme=dark\r\nwheel_zoom=true\r\nconfirm_delete=false\r\n";
    let images = dir.path().join("images.ini");
    fs::write(&settings, original).unwrap();
    fs::write(&images, "location=assets\n").unwrap();
    let mut h = panel(dir.path());
    let lock = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&images)
        .unwrap();
    h.click(Role::Button, GENERAL);
    h.settle();
    assert!(h.ctx.theme().is_dark());
    assert!(h.app.preferences.look.wheel_zoom);
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert!(!h.app.tabs.trash.confirm);
    assert_eq!(fs::read_to_string(&settings).unwrap(), original);
    assert_eq!(fs::read_to_string(&images).unwrap(), "location=assets\n");
    drop(lock);
    h.click(Role::Button, GENERAL);
    h.settle();
    assert!(reset_buttons(&h).is_empty());
    assert_eq!(fs::read_to_string(&settings).unwrap(), "\u{feff}# 保留\r\n");
    assert_eq!(fs::read_to_string(&images).unwrap(), "");
}

#[test]
fn general_defaults_work_in_memory_without_a_preferences_folder() {
    let setup = Setup::new()
        .size(960, 680)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::default());
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.settle();
    assert!(reset_buttons(&h).is_empty());
    h.click(Role::Switch, "快速调节字号");
    h.settle();
    assert_eq!(reset_buttons(&h), [GENERAL]);
    h.click(Role::Button, GENERAL);
    h.settle();
    assert_eq!(h.app.preferences.look, Look::default());
    assert_eq!(h.app.tabs.images, Settings::default());
    assert!(h.app.tabs.trash.directory.is_none());
    assert!(reset_buttons(&h).is_empty());
}
