use std::fs;
use std::path::Path;
use std::time::Duration;

use cpui::{App, Appearance, Bitmap, ClipboardImage, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::document::images::{Location, Reference, Settings};
use crate::style;
use crate::tests::choose_path;
use crate::workflow::Flow;

use super::store::{Look, MAX_FONT, MIN_FONT};
use super::{Group, MIN, Page, SIZE, Target, window_id};

fn panel(root: &Path) -> Harness<Fenlune> {
    panel_at_scale(root, 1.)
}

fn panel_at_scale(root: &Path, scale: f32) -> Harness<Fenlune> {
    let setup = Setup::new()
        .size(SIZE.0, SIZE.1)
        .scale(scale)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::default());
    h.app.restore_local(root);
    h.ctx.set_themes(style::light(), style::dark());
    h.ctx.set_appearance(h.app.appearance());
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.settle();
    h
}

#[test]
fn settings_window_is_independent_of_a_narrow_document_and_its_close_flow() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    h.type_text("尚未保存");
    h.ctx.set_window_position(Some((120., 68.)));
    let output = h.shortcut(Shortcut::command(','));
    assert_eq!(output.open_windows.len(), 1);
    let (id, options) = &output.open_windows[0];
    assert_eq!(*id, window_id());
    assert_eq!(options.size, (960., 680.));
    assert_eq!(options.min_size, Some(MIN));
    assert!(!options.decorations);
    h.ctx.set_windows(Window::MAIN, &[Window::MAIN, *id]);
    let again = h.shortcut(Shortcut::command(','));
    assert_eq!(again.open_windows[0].0, *id);
    let original = h.app.window.normal.unwrap();
    h.ctx.set_windows(*id, &[Window::MAIN, *id]);
    h.ctx.set_window_position(Some((320., 45.)));
    h.resize(960, 680);
    h.settle();
    assert_eq!(h.app.window.normal, Some(original));
    assert!(h.click(Role::Button, "关闭窗口").request_close);
    assert!(h.app.close_requested(*id));
    h.ctx.set_windows(Window::MAIN, &[Window::MAIN]);
    h.ctx.set_window_position(Some((120., 68.)));
    h.resize(440, 300);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.app.tabs.current().document.source, "尚未保存");
    assert!(!h.output().close_window);
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    assert!(!matches!(h.app.flow, Flow::Idle));
}

#[test]
fn settings_caption_hands_drag_and_window_commands_to_the_native_host() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.press_at((100., 22.));
    assert!(h.move_to((145., 36.)).drag_window);
    h.release_at((145., 36.));
    assert!(h.click(Role::Button, "最小化").minimize_window);
    assert_eq!(h.click(Role::Button, "最大化").window_maximized, Some(true));
    h.ctx.set_window_maximized(true);
    h.settle();
    assert_eq!(h.click(Role::Button, "还原").window_maximized, Some(false));
    assert!(h.click(Role::Button, "关闭窗口").request_close);
    assert!(!h.output().quit);
    assert!(!h.output().close_window);
}

#[test]
fn start_page_menu_uses_the_same_window_and_does_not_open_a_tab() {
    let mut h = Harness::new(Fenlune::default());
    h.click(Role::Button, "文件");
    h.settle();
    let opened = h.click(Role::MenuItem, "设置").open_windows;
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].0, window_id());
    h.settle();
    assert!(h.app.tabs.current().is_start());
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(
        h.shortcut(Shortcut::command(',')).open_windows[0].0,
        window_id()
    );
}

#[test]
fn table_navigation_search_reveals_the_requested_action_instead_of_indentation() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    for (query, action, key) in [
        ("单元格", "下一单元格（即时模式）", Shortcut::new(Key::Tab)),
        (
            "Shift+Tab",
            "上一单元格（即时模式）",
            Shortcut::new(Key::Tab).shift(),
        ),
        (
            "表格下方",
            "移到表格下方（即时模式）",
            Shortcut::new(Key::Enter),
        ),
        (
            "Ctrl+Enter",
            "下方插入行（表格）",
            Shortcut::command(Key::Enter),
        ),
    ] {
        h.shortcut(Shortcut::command('f'));
        h.type_text(query);
        h.settle();
        if query == "Shift+Tab" {
            h.get(Role::Button, "减少缩进");
        }
        h.click(Role::Button, action);
        h.settle();
        let panel = &h.app.preferences.panel;
        assert!(panel.highlighted(Target::Binding(panel.group, key)));
        assert_eq!(
            panel
                .group
                .bindings()
                .iter()
                .filter(|(_, k)| *k == key)
                .count(),
            1
        );
        let row = h.get(Role::Label, action).rect();
        assert!(row.y >= 0. && row.bottom() <= SIZE.1);
    }
}

#[test]
fn search_navigates_by_name_and_shortcut_and_escape_first_clears_the_query() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.shortcut(Shortcut::command('f'));
    h.type_text("字号");
    h.settle();
    h.click(Role::Button, "正文字号");
    h.settle();
    assert!(h.app.preferences.panel.highlighted(Target::Size));
    h.advance(Duration::from_secs(2));
    assert!(h.app.preferences.panel.highlight.is_none());
    h.click(Role::TextInput, "搜索设置");
    h.type_text("Ctrl + t");
    h.settle();
    h.get(Role::Button, "新建标签页（起始页）");
    assert!(h.find(Role::Button, "下一个标签页").is_none());
    h.click(Role::Button, "插入表格（正文）");
    h.settle();
    assert!(h.app.preferences.panel.page == Page::Keys);
    assert!(h.app.preferences.panel.group == Group::Format);
    h.get(Role::Label, "插入表格（正文）");
    h.shortcut(Shortcut::command('f'));
    h.type_text("不存在的功能");
    h.settle();
    h.get(Role::Label, "没有找到匹配的设置或快捷键");
    h.click(Role::Button, "清空搜索");
    h.settle();
    assert!(h.app.preferences.panel.query.is_empty());
    h.type_text("示例");
    h.settle();
    h.get(Role::Button, "图片引用方式");
    // 指针仍在清空按钮上，先按一次 Esc 收起提示，不能同时清空搜索或关闭窗口。
    h.only(Role::Tooltip);
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.all(Role::Tooltip).is_empty());
    assert_eq!(h.app.preferences.panel.query, "示例");
    h.leave();
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.preferences.panel.query.is_empty());
    assert!(h.key(Key::Escape).request_close);
    assert!(h.app.close_requested(window_id()));
    assert!(h.app.preferences.panel.page == Page::General);
    assert!(dir.path().read_dir().unwrap().next().is_none());
}

#[test]
fn changing_directory_and_reference_controls_real_screenshots_and_leaves_old_files_alone() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("相册");
    fs::create_dir(&folder).unwrap();
    let config = root.join("images.ini");
    let mut h = panel(root);
    h.click(Role::Button, "选择文件夹…");
    choose_path(&mut h, Vec::new());
    h.settle();
    assert!(!config.exists());
    h.click(Role::Button, "选择文件夹…");
    choose_path(&mut h, vec![root.join("已失效")]);
    h.settle();
    assert!(!config.exists());
    h.click(Role::Button, "选择文件夹…");
    choose_path(&mut h, vec![folder.clone()]);
    h.settle();
    assert_eq!(Settings::load(root).shared(), Some(folder.as_path()));
    h.click(Role::ComboBox, "图片引用方式");
    h.settle();
    h.click(Role::ListBoxOption, "优先相对路径");
    h.settle();
    assert_eq!(h.app.tabs.images.reference, Reference::Relative);
    assert_eq!(h.app.tabs.images, Settings::load(root));
    let note = root.join("正文.md");
    let bitmap = Bitmap::from_rgba(1, 1, vec![12, 34, 56, 255]).unwrap();
    let image = ClipboardImage::from_bitmap(&bitmap).unwrap();
    let reference = h.app.tabs.images.paste(Some(&note), image.clone()).unwrap();
    assert!(reference.starts_with("相册/shot-"), "{reference}");
    let first = root.join(&reference);
    h.click(Role::Button, "恢复默认目录");
    h.settle();
    assert_eq!(
        Settings::load(root).shared(),
        Some(root.join("images").as_path())
    );
    assert_eq!(h.app.tabs.images.reference, Reference::Relative);
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.click(Role::ListBoxOption, "随文稿存放");
    h.settle();
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert!(h.find(Role::Button, "选择文件夹…").is_none());
    assert!(!root.join("assets").exists());
    h.click(Role::Button, "路径示例");
    h.settle();
    h.get(Role::Label, "![截图](assets/shot-示例.png)");
    assert!(!root.join("assets").exists());
    let second = Settings::load(root)
        .paste(Some(&note), image.clone())
        .unwrap();
    assert!(second.starts_with("assets/shot-"));
    h.click(Role::Button, "恢复图片与截图默认值");
    h.settle();
    assert_eq!(Settings::load(root), Settings::defaults(root));
    assert_eq!(fs::read(first).unwrap(), image.png());
    assert_eq!(fs::read(root.join(second)).unwrap(), image.png());
    assert!(!note.exists());
}

#[test]
fn failed_writes_leave_themes_sizes_and_image_settings_in_sync_with_disk() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("settings.ini")).unwrap();
    fs::write(root.join("images.ini"), [255, 254, 253]).unwrap();
    let mut h = panel(root);
    h.click(Role::RadioButton, "深色");
    h.settle();
    assert!(!h.ctx.theme().is_dark());
    assert_eq!(h.app.appearance(), Appearance::System);
    h.click(Role::Button, "增大字号");
    h.settle();
    assert_eq!(h.app.preferences.look, Look::default());
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.click(Role::ListBoxOption, "随文稿存放");
    h.settle();
    assert_eq!(h.app.tabs.images, Settings::defaults(root));
    assert_eq!(fs::read(root.join("images.ini")).unwrap(), [255, 254, 253]);
}

#[test]
fn body_size_keeps_its_limits_and_invalid_settings_fall_back_per_field() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.ini");
    fs::write(&path, "theme=dark\nfont_size=27").unwrap();
    assert_eq!(
        Look::load(dir.path()),
        Look {
            theme: Appearance::Dark,
            ..Look::default()
        }
    );
    for (limit, button) in [(MIN_FONT, "减小字号"), (MAX_FONT, "增大字号")] {
        fs::write(&path, format!("theme=未知\nfont_size={limit}")).unwrap();
        let mut h = panel(dir.path());
        h.click(Role::Button, button);
        assert_eq!(h.app.appearance(), Appearance::System);
        assert_eq!(h.app.preferences.look.font_size, limit);
    }
}

#[test]
fn appearance_persists_and_resets_separately_from_image_preferences() {
    let dir = tempdir().unwrap();
    let images = dir.path().join("images.ini");
    let original = "location=assets\npath=absolute\n";
    fs::write(&images, original).unwrap();
    let mut h = panel(dir.path());
    h.click(Role::RadioButton, "深色");
    h.settle();
    h.click(Role::Button, "增大字号");
    h.settle();
    assert!(h.ctx.theme().is_dark());
    assert_eq!(h.app.preferences.look.font_size, 17);
    let mut restored = panel(dir.path());
    assert_eq!(restored.app.preferences.look, h.app.preferences.look);
    assert!(restored.ctx.theme().is_dark());
    restored.click(Role::Button, "恢复外观默认值");
    restored.settle();
    assert_eq!(restored.app.preferences.look, Look::default());
    assert_eq!(Look::load(dir.path()), Look::default());
    assert_eq!(fs::read_to_string(images).unwrap(), original);
}

#[test]
fn search_reveals_the_correct_control_when_the_directory_is_hidden_or_offscreen() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("images.ini"), "location=assets\n").unwrap();
    let mut h = panel(dir.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.click(Role::TextInput, "搜索设置");
    h.type_text("统一目录");
    h.settle();
    assert!(h.find(Role::Button, "统一目录").is_none());
    h.key(Key::Enter);
    h.settle();
    assert!(h.app.preferences.panel.highlighted(Target::Location));
    let rect = h.get(Role::ComboBox, "截图保存位置").rect();
    assert!(
        rect.y > 40. && rect.bottom() <= MIN.1 && rect.right() < MIN.0,
        "{rect:?}"
    );
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.get(Role::ListBoxOption, "统一目录");
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    h.click(Role::Button, "快捷键");
    h.settle();
    let tabs = h.get(Role::ComboBox, "快捷键分组").rect();
    assert!(tabs.right() < MIN.0 && tabs.bottom() <= MIN.1);
    h.click(Role::ComboBox, "快捷键分组");
    h.settle();
    h.click(Role::ListBoxOption, "编辑与查找");
    h.settle();
    h.get(Role::Label, "撤销");
}

#[test]
fn settings_preserve_unrelated_fields_and_encoding_when_editing_manually_configured_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let config = root.join("images.ini");
    let prefix = format!(
        "\u{feff}# 保留我的注释\r\ndirectory={}\r\nother=1\r\n",
        root.display()
    );
    fs::write(&config, format!("{prefix}path = auto\r\npath=relative\r\n")).unwrap();
    let mut h = panel(root);
    h.click(Role::ComboBox, "图片引用方式");
    h.settle();
    h.click(Role::ListBoxOption, "绝对路径");
    h.settle();
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        format!("{prefix}path=absolute\r\n")
    );
    assert_eq!(Settings::load(root).shared(), Some(root));
    assert_eq!(h.app.tabs.images, Settings::load(root));
    assert!(!root.join("settings.ini").exists());
}

#[test]
fn the_document_theme_button_persists_and_system_mode_resumes_tracking() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::default());
    h.ctx.set_themes(style::light(), style::dark());
    h.app.restore_local(dir.path());
    h.settle();
    h.click(Role::Button, "切换到深色");
    h.settle();
    assert_eq!(Look::load(dir.path()).theme, Appearance::Dark);
    let mut preferences = panel(dir.path());
    assert!(preferences.ctx.theme().is_dark());
    preferences.click(Role::RadioButton, "跟随系统");
    preferences.settle();
    assert_eq!(Look::load(dir.path()).theme, Appearance::System);
    for dark in [true, false] {
        preferences.ctx.set_system_dark(dark);
        preferences.settle();
        assert_eq!(preferences.ctx.theme().is_dark(), dark);
    }
}

#[test]
fn controls_fit_the_default_window_at_each_display_scale_and_leave_the_title_bar_clear() {
    let dir = tempdir().unwrap();
    for scale in [1., 1.25, 1.5, 2.] {
        let mut h = panel_at_scale(dir.path(), scale);
        let title = h.get(Role::Label, "设置").rect();
        assert!((title.x + title.w / 2. - SIZE.0 / 2.).abs() < 1.);
        assert!(h.find(Role::Label, "Fenlune").is_none());
        let search = h.get(Role::TextInput, "搜索设置").rect();
        let appearance = h.get(Role::Label, "外观").rect();
        let last = h.get(Role::Button, "路径示例").rect();
        assert!(search.right() < appearance.x);
        assert!(last.bottom() < SIZE.1 && last.right() < SIZE.0);
        assert!(h.find(Role::Button, "恢复外观默认值").is_none());
        assert!(h.find(Role::Button, "恢复图片与截图默认值").is_none());
        h.click(Role::Button, "关于");
        h.settle();
        h.get(Role::Label, env!("CARGO_PKG_VERSION"));
        h.click(Role::Button, "快捷键");
        h.settle();
        h.get(Role::Label, "新建文稿");
        h.click(Role::RadioButton, "格式与插入");
        h.settle();
        h.get(Role::Label, "插入链接");
    }
}
