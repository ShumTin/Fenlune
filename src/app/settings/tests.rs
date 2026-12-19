use std::fs;
use std::path::Path;
use std::time::Duration;

use cpui::{App, Appearance, Bitmap, ClipboardImage, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::document::Document;
use crate::document::images::{Location, RemoteImages, Settings, resolve};
use crate::editor::{EditorSettings, View};
use crate::style::{self, BodyWidth, LineSpacing, PageLayout};
use crate::tests::choose_path;
use crate::workflow::Flow;

use super::store::{Look, MAX_FONT, MIN_FONT};
use super::{Group, MIN, Page, SIZE, Target, window_id};

mod about;
#[cfg(windows)]
mod association;
mod fonts;
mod history;
mod motion;
mod reset;
mod shortcuts;
mod trash;
#[cfg(windows)]
mod updates;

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
fn all_categories_are_reachable_in_a_short_window_without_changing_preferences() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.resize(MIN.0, MIN.1);
    for scale in [1., 1.5, 2., 2.25] {
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        let mut previous = h.get(Role::TextInput, "搜索设置").rect();
        for (page, label) in [
            ("外观", "界面主题"),
            ("编辑器", "默认打开视图"),
            ("快捷键", "新建文稿"),
            ("文件管理", "删除方式"),
            ("图片与截图", "截图保存位置"),
            ("历史版本", "保留方式"),
            ("关于", "当前版本"),
        ] {
            let entry = h.get(Role::Button, page).rect();
            assert!(
                entry.y >= previous.bottom() && entry.bottom() <= MIN.1,
                "{page} {scale} {entry:?}"
            );
            h.click(Role::Button, page);
            h.settle();
            assert_eq!(
                h.get(Role::Button, page).node.description(),
                Some("当前分类")
            );
            let name = h
                .all(Role::Label)
                .into_iter()
                .find(|item| item.name() == Some(page) && item.rect().x < entry.right())
                .unwrap()
                .rect();
            assert!(
                name.h < entry.h * 1.5 && name.right() <= entry.right(),
                "{page} {scale} {name:?} {entry:?}"
            );
            assert!(h.get(Role::Label, label).rect().x > entry.right());
            previous = entry;
        }
    }
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn editor_controls_fit_a_short_window_without_changing_document_font_size() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"font_size":20}));
    let mut h = panel(dir.path());
    h.resize(SIZE.0, MIN.1);
    h.click(Role::Button, "编辑器");
    h.settle();
    let mut previous = h.get(Role::Label, "设置").rect();
    for (role, name) in [
        (Role::ComboBox, "默认打开视图"),
        (Role::Switch, "自动配对 Markdown 符号"),
        (Role::Switch, "回车延续列表和引用"),
    ] {
        let label = h.get(Role::Label, name).rect();
        let control = h.get(role, name).rect();
        assert!(label.y > previous.bottom() && label.right() < control.x);
        assert!(control.y > previous.bottom() && control.bottom() < MIN.1);
        previous = control;
    }
    assert_eq!(h.app.preferences.look.font_size, 20);
    assert_eq!(h.ctx.theme().font_size, style::light().font_size);
}

#[test]
fn only_enabled_switches_use_fenlune_blue_in_both_themes() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let dir = tempdir().unwrap();
        let mut h = panel(dir.path());
        h.ctx.set_appearance(appearance);
        h.settle();
        h.click(Role::Button, "编辑器");
        h.move_to((10., 6.));
        h.settle();
        assert_eq!(h.ctx.theme().is_dark(), appearance == Appearance::Dark);
        let blue_pixels = |h: &Harness<Fenlune>, name: &str| {
            let rect = h.get(Role::Switch, name).rect();
            let frame = h.snapshot();
            frame
                .pixels
                .chunks_exact(frame.width as usize)
                .skip(rect.y as usize)
                .take(rect.h as usize)
                .flat_map(|row| &row[rect.x as usize..rect.right() as usize])
                .filter(|&&pixel| (pixel & 255) > ((pixel >> 16) & 255) + 40)
                .count()
        };
        let pairing = "自动配对 Markdown 符号";
        assert!(blue_pixels(&h, pairing) > 100);
        h.click(Role::Switch, pairing);
        h.move_to((10., 6.));
        h.settle();
        assert_eq!(blue_pixels(&h, pairing), 0);
        assert!(blue_pixels(&h, "回车延续列表和引用") > 100);
    }
}

#[test]
fn editor_controls_persist_independently_and_reset_only_the_editor() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"font_size":19,"other":"yes"}),
    );
    let mut h = panel(dir.path());
    h.click(Role::Button, "编辑器");
    h.settle();
    assert!(h.find(Role::Button, "恢复编辑器默认值").is_none());
    assert_eq!(h.all(Role::Switch).len(), 2);
    assert!(h.find(Role::Switch, "使用制表符").is_none());
    assert!(h.find(Role::Slider, "制表符宽度").is_none());
    h.shortcut(Shortcut::command('f'));
    h.type_text("富文本");
    h.settle();
    h.get(Role::Label, "没有找到匹配的设置或快捷键");
    h.key(Key::Escape);
    h.settle();
    h.click(Role::ComboBox, "默认打开视图");
    h.settle();
    h.click(Role::ListBoxOption, "阅读视图");
    h.settle();
    for name in ["自动配对 Markdown 符号", "回车延续列表和引用"] {
        h.click(Role::Switch, name);
        h.settle();
    }
    let mut restored = panel(dir.path());
    assert_eq!(
        restored.app.tabs.editing,
        EditorSettings {
            default_view: View::Read,
            auto_pair: false,
            continue_lists: false,
            ..EditorSettings::default()
        }
    );
    restored.click(Role::Button, "编辑器");
    restored.settle();
    restored.click(Role::Button, "恢复编辑器默认值");
    restored.settle();
    assert_eq!(restored.app.tabs.editing, EditorSettings::default());
    assert_eq!(
        panel(dir.path()).app.tabs.editing,
        EditorSettings::default()
    );
    let saved = crate::app::config::saved(dir.path());
    assert_eq!(saved["font_size"], 19);
    assert_eq!(saved["other"], "yes");
}

#[test]
fn default_view_applies_to_startup_and_first_open_only() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("一.md");
    let second = dir.path().join("二.md");
    fs::write(&first, "甲乙").unwrap();
    fs::write(&second, "丙").unwrap();
    for (key, view) in [
        ("source", View::Source),
        ("read", View::Read),
        ("split", View::Split),
        ("live", View::Live),
    ] {
        let profile = tempdir().unwrap();
        let root = profile.path().join("Fenlune");
        fs::create_dir(&root).unwrap();
        crate::app::config::seed(&root, serde_json::json!({"default_view":key}));
        let mut h = Harness::new(crate::launch(
            Some(first.clone()),
            Some(profile.path().into()),
        ));
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, view);
        h.app.tabs.current_mut().editor.view = View::Live;
        h.app.tabs.current_mut().editor.jump("甲".len());
        h.settle();
        h.type_text("中");
        h.app.open(second.clone());
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, view);
        h.app.open(first.clone());
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
        h.type_text("文");
        assert_eq!(h.app.tabs.current().document.source, "甲中文乙");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "甲中乙");
        h.shortcut(Shortcut::command('n'));
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
    }
}

#[test]
fn changing_preferences_keeps_the_current_selection_and_applies_to_the_next_edit() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.app.restore_local(dir.path());
    h.type_text("月光");
    h.shortcut(Shortcut::new(Key::Left).shift());
    let revision = h.app.tabs.current().revision;
    h.shortcut(Shortcut::command(','));
    let mut settings = panel(dir.path());
    std::mem::swap(&mut settings.app, &mut h.app);
    settings.settle();
    settings.click(Role::Button, "编辑器");
    settings.settle();
    settings.click(Role::ComboBox, "默认打开视图");
    settings.settle();
    settings.click(Role::ListBoxOption, "阅读视图");
    settings.settle();
    settings.click(Role::Switch, "自动配对 Markdown 符号");
    settings.settle();
    assert!(settings.app.close_requested(window_id()));
    std::mem::swap(&mut settings.app, &mut h.app);
    h.settle();
    assert_eq!(h.app.tabs.current().revision, revision);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.type_text("*");
    assert_eq!(h.app.tabs.current().document.source, "月*");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "月光");
    let path = dir.path().join("旧文.md");
    fs::write(&path, "旧文").unwrap();
    h.app.open(path);
    assert_eq!(h.app.tabs.current().editor.view, View::Read);
    h.app.tabs.create_in(dir.path()).unwrap();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    let recovered = Document::recovered("副本".into(), Default::default(), None);
    h.app.tabs.recover("恢复稿", recovered, 0);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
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
        ("下一行", "移到下一行（表格）", Shortcut::new(Key::Enter)),
        (
            "Shift+Enter",
            "单元格内换行",
            Shortcut::new(Key::Enter).shift(),
        ),
        (
            "表格下方",
            "移到表格下方（即时模式）",
            Shortcut::command(Key::Enter).shift(),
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
        let binding = panel
            .group
            .bindings()
            .find(|item| item.label() == action)
            .unwrap();
        assert!(panel.highlighted(Target::Binding(binding)));
        assert_eq!(binding.resolve(&h.app.preferences.keymap), Some(key));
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
    h.type_text("相对路径");
    h.settle();
    h.get(Role::Button, "截图保存位置");
    assert!(h.find(Role::Button, "图片引用方式").is_none());
    // 指针仍在清空按钮上，先按一次 Esc 收起提示，不能同时清空搜索或关闭窗口。
    h.only(Role::Tooltip);
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.all(Role::Tooltip).is_empty());
    assert_eq!(h.app.preferences.panel.query, "相对路径");
    h.leave();
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.preferences.panel.query.is_empty());
    assert!(h.key(Key::Escape).request_close);
    assert!(h.app.close_requested(window_id()));
    assert!(h.app.preferences.panel.page == Page::Appearance);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    assert!(
        dir.path()
            .join("trash")
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn screenshot_location_controls_the_path_and_leaves_existing_files_alone() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("相册");
    fs::create_dir(&folder).unwrap();
    let config = root.join("settings.json");
    let mut h = panel(root);
    assert!(h.find(Role::ComboBox, "图片引用方式").is_none());
    assert!(h.find(Role::Button, "路径示例").is_none());
    h.click(Role::Button, "图片与截图");
    h.settle();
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
    assert_eq!(h.app.tabs.images, Settings::load(root));
    let note = root.join("正文.md");
    let bitmap = Bitmap::from_rgba(1, 1, vec![12, 34, 56, 255]).unwrap();
    let image = ClipboardImage::from_bitmap(&bitmap).unwrap();
    let reference = h.app.tabs.images.paste(Some(&note), image.clone()).unwrap();
    let first = resolve(None, reference.trim_matches(['<', '>'])).unwrap();
    assert_eq!(first.parent(), Some(folder.as_path()));
    assert!(h.find(Role::Button, "恢复默认目录").is_none());
    h.click(Role::Button, "恢复图片与截图默认值");
    h.settle();
    assert_eq!(
        Settings::load(root).shared(),
        Some(root.join("images").as_path())
    );
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.click(Role::ListBoxOption, "随文稿存放");
    h.settle();
    assert_eq!(h.app.tabs.images.location, Location::Assets);
    assert!(h.find(Role::Button, "选择文件夹…").is_none());
    assert!(!root.join("assets").exists());
    let saved = crate::app::config::saved(root);
    assert_eq!(saved["image_location"], "assets");
    assert!(saved["image_directory"].is_null() && saved.get("path").is_none());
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
    fs::write(root.join("settings.json"), [255, 254, 253]).unwrap();
    let mut h = panel(root);
    h.click(Role::RadioButton, "深色");
    h.settle();
    assert!(!h.ctx.theme().is_dark());
    assert_eq!(h.app.appearance(), Appearance::System);
    h.click(Role::Slider, "正文字号");
    h.settle();
    assert_eq!(h.app.preferences.look, Look::default());
    h.click(Role::Button, "图片与截图");
    h.settle();
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.click(Role::ListBoxOption, "随文稿存放");
    h.settle();
    let mut expected = Settings::defaults(root);
    expected.remote = RemoteImages::Click;
    assert_eq!(h.app.tabs.images, expected);
    h.click(Role::ComboBox, "网络图片");
    h.settle();
    h.click(Role::ListBoxOption, "可见时自动加载");
    h.settle();
    assert_eq!(h.app.tabs.images.remote, RemoteImages::Click);
    assert_eq!(
        fs::read(root.join("settings.json")).unwrap(),
        [255, 254, 253]
    );
    h.click(Role::Button, "编辑器");
    h.settle();
    h.click(Role::Switch, "回车延续列表和引用");
    h.settle();
    assert!(h.app.tabs.editing.continue_lists);
    assert!(h.find(Role::Button, "恢复编辑器默认值").is_none());
}

#[test]
fn obsolete_tab_settings_are_ignored_without_discarding_other_fields() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"indent_width":1,"use_tabs":false,"auto_pair":false,"continue_lists":false}),
    );
    assert_eq!(
        panel(dir.path()).app.tabs.editing,
        EditorSettings {
            auto_pair: false,
            continue_lists: false,
            ..EditorSettings::default()
        }
    );
}

#[test]
fn enter_in_settings_search_scrolls_to_the_entire_stacked_row() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.resize(MIN.0, MIN.1);
    h.click(Role::Button, "编辑器");
    h.settle();
    h.shortcut(Shortcut::command('f'));
    h.type_text("正文行距");
    h.settle();
    h.key(Key::Enter);
    h.settle();
    let label = h.get(Role::Label, "正文行距").rect();
    let control = h.get(Role::ComboBox, "正文行距").rect();
    assert!(
        label.y > 40. && control.bottom() <= MIN.1,
        "{label:?} {control:?}"
    );
}

#[test]
fn search_reveals_editor_controls_at_minimum_size_with_large_text() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    for (term, name, role, target) in [
        (
            "源码视图",
            "默认打开视图",
            Role::ComboBox,
            Target::DefaultView,
        ),
        (
            "自动配对",
            "自动配对 Markdown 符号",
            Role::Switch,
            Target::AutoPair,
        ),
        (
            "回车延续",
            "回车延续列表和引用",
            Role::Switch,
            Target::ContinueLists,
        ),
        ("正文宽度", "正文宽度", Role::ComboBox, Target::BodyWidth),
        ("正文行距", "正文行距", Role::ComboBox, Target::LineSpacing),
    ] {
        h.shortcut(Shortcut::command('f'));
        h.type_text(term);
        h.settle();
        h.click(Role::Button, name);
        h.settle();
        assert!(h.app.preferences.panel.page == Page::Editor);
        assert!(h.app.preferences.panel.highlighted(target));
        let rect = h.get(role, name).rect();
        assert!(
            rect.y > 40. && rect.bottom() <= MIN.1 && rect.right() < MIN.0,
            "{name} {rect:?}"
        );
    }
}

#[test]
fn body_size_keeps_its_limits_and_invalid_settings_fall_back_per_field() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"theme":"dark","font_size":27}),
    );
    assert_eq!(
        super::store::load(dir.path()).0,
        Look {
            theme: Appearance::Dark,
            ..Look::default()
        }
    );
    for (limit, key) in [(MIN_FONT, Key::Left), (MAX_FONT, Key::Right)] {
        let dir = tempdir().unwrap();
        crate::app::config::seed(dir.path(), serde_json::json!({"font_size":limit}));
        let mut h = panel(dir.path());
        let slider = h.get(Role::Slider, "正文字号");
        let rect = slider.rect();
        let x = if limit == MIN_FONT {
            rect.x + 2.
        } else {
            rect.right() - 2.
        };
        h.click_at((x, slider.center().1));
        h.key(key);
        h.settle();
        assert_eq!(h.app.appearance(), Appearance::System);
        assert_eq!(h.app.preferences.look.font_size, limit);
    }
}

#[test]
fn slider_and_mouse_wheel_share_one_persistent_size_for_every_document_view() {
    let dir = tempdir().unwrap();
    let mut settings = panel(dir.path());
    let slider = settings.get(Role::Slider, "正文字号");
    let rect = slider.rect();
    assert_eq!(slider.node.numeric_value(), Some(16.));
    assert!(!settings.app.preferences.look.wheel_zoom);
    settings.drag_at(slider.center(), (rect.right() - 1., slider.center().1));
    settings.settle();
    assert_eq!(settings.app.preferences.look.font_size, MAX_FONT);
    settings.key(Key::Home);
    settings.settle();
    assert_eq!(settings.app.preferences.look.font_size, MIN_FONT);
    settings.key(Key::Right);
    settings.click(Role::Switch, "快速调节字号");
    settings.settle();
    let mut h = Harness::new(Fenlune::with_draft());
    h.app.restore_local(dir.path());
    h.resize(1024, 720);
    h.type_text("正文🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.settle();
    let revision = h.app.tabs.current().revision;
    h.move_to((530., 302.));
    h.hold_command(true);
    h.ctx.input.scroll = -48.;
    h.ctx.input.scroll_notches = true;
    h.frame();
    h.settle();
    assert_eq!(h.app.preferences.look.font_size, MIN_FONT + 2);
    assert_eq!(h.app.tabs.current().revision, revision);
    h.hold_command(false);
    h.type_text("。");
    assert_eq!(h.app.tabs.current().document.source, "正文。");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "正文🌙");
    for view in [View::Read, View::Split, View::Source, View::Live] {
        h.app.tabs.current_mut().editor.view = view;
        h.settle();
        h.hold_command(true);
        for delta in [48., -48.] {
            h.ctx.input.scroll = delta;
            h.ctx.input.scroll_notches = true;
            h.frame();
            h.settle();
            let size = if delta > 0. {
                MIN_FONT + 1
            } else {
                MIN_FONT + 2
            };
            assert_eq!(h.app.preferences.look.font_size, size, "{view:?}");
            assert_eq!(super::store::load(dir.path()).0.font_size, size);
        }
        h.hold_command(false);
    }
    let restored = panel(dir.path());
    assert_eq!(
        restored.get(Role::Slider, "正文字号").node.numeric_value(),
        Some(14.)
    );
}

#[test]
fn pinch_zoom_accumulates_small_steps_and_ignores_plain_scrolling_and_non_document_areas() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(1024, 720);
    h.settle();
    h.move_to((520., 320.));
    h.hold_command(true);
    h.ctx.input.scroll_notches = true;
    h.ctx.input.scroll = -48.;
    h.frame();
    assert_eq!(h.app.preferences.look, Look::default());
    h.app.preferences.look.wheel_zoom = true;
    h.frame();
    h.settle();
    h.hold_command(false);
    for _ in 0..4 {
        h.ctx.input.pinch = Some(cpui::Pinch {
            center: (520., 320.),
            factor: 1.01,
        });
        h.frame();
    }
    assert_eq!(
        h.app.preferences.look.font_size, 17,
        "{:?}",
        h.app.preferences.pinch_size
    );
    h.ctx.input.pinch = Some(cpui::Pinch {
        center: (520., 320.),
        factor: 1.5,
    });
    h.frame();
    assert_eq!(h.app.preferences.look.font_size, MAX_FONT);
    h.ctx.input.pinch = Some(cpui::Pinch {
        center: (520., 320.),
        factor: 2. / 3.,
    });
    h.frame();
    assert_eq!(h.app.preferences.look.font_size, 16);
    h.ctx.input.scroll = -12.;
    h.frame();
    h.hold_command(false);
    h.ctx.input.scroll_notches = true;
    h.ctx.input.scroll = -48.;
    h.frame();
    h.hold_command(true);
    for point in [(30., 370.), (510., 30.), (550., 707.)] {
        h.move_to(point);
        h.ctx.input.pinch = Some(cpui::Pinch {
            center: point,
            factor: 1.15,
        });
        h.frame();
        h.ctx.input.scroll_notches = true;
        h.ctx.input.scroll = -48.;
        h.frame();
    }
    assert_eq!(h.app.preferences.look.font_size, Look::default().font_size);
}

#[test]
fn resetting_appearance_preserves_image_preferences_after_restart() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"image_location":"assets","custom_option":"keep"}),
    );
    let mut h = panel(dir.path());
    h.click(Role::RadioButton, "深色");
    h.settle();
    h.click(Role::Slider, "正文字号");
    h.key(Key::Left);
    h.click(Role::Switch, "快速调节字号");
    h.settle();
    assert!(h.ctx.theme().is_dark());
    assert_eq!(h.app.preferences.look.font_size, 17);
    assert!(h.app.preferences.look.wheel_zoom);
    let mut restored = panel(dir.path());
    assert_eq!(restored.app.preferences.look, h.app.preferences.look);
    assert!(restored.ctx.theme().is_dark());
    restored.click(Role::Button, "恢复外观默认值");
    restored.settle();
    assert_eq!(restored.app.preferences.look, Look::default());
    assert_eq!(super::store::load(dir.path()).0, Look::default());
    assert_eq!(
        crate::app::config::saved(dir.path())["custom_option"],
        "keep"
    );
    assert_eq!(Settings::load(dir.path()).location, Location::Assets);
    assert_eq!(restored.app.tabs.images.location, Location::Assets);
    assert!(restored.find(Role::Button, "恢复外观默认值").is_none());
}

#[test]
fn search_reveals_the_correct_control_when_the_directory_is_hidden_or_offscreen() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"image_location":"assets"}));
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
fn image_changes_preserve_unrelated_fields_in_a_hand_written_json_file() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let config = root.join("settings.json");
    let original = format!(
        "\u{feff}{}\r\n",
        serde_json::json!({"image_directory":root,"other":{"名字":"保留"}})
    );
    fs::write(&config, &original).unwrap();
    let mut h = panel(root);
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    h.click(Role::Button, "图片与截图");
    h.settle();
    h.click(Role::ComboBox, "截图保存位置");
    h.settle();
    h.click(Role::ListBoxOption, "随文稿存放");
    h.settle();
    let saved = crate::app::config::saved(root);
    assert_eq!(saved["other"]["名字"], "保留");
    assert_eq!(saved["image_location"], "assets");
    assert_eq!(saved["image_directory"], serde_json::json!(root));
    assert_eq!(Settings::load(root).shared(), Some(root));
    assert_eq!(h.app.tabs.images, Settings::load(root));
}

#[test]
fn settings_from_the_hidden_sidebar_persist_theme_and_resume_system_tracking() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::default());
    h.ctx.set_themes(style::light(), style::dark());
    h.app.restore_local(dir.path());
    h.settle();
    h.click(Role::Button, "切换侧栏");
    h.settle();
    let opened = h.click(Role::Button, "设置").open_windows;
    assert_eq!(opened[0].0, window_id());
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.resize(SIZE.0, SIZE.1);
    h.settle();
    h.click(Role::RadioButton, "深色");
    h.settle();
    assert_eq!(super::store::load(dir.path()).0.theme, Appearance::Dark);
    let mut preferences = panel(dir.path());
    assert!(preferences.ctx.theme().is_dark());
    preferences.click(Role::RadioButton, "跟随系统");
    preferences.settle();
    assert_eq!(super::store::load(dir.path()).0.theme, Appearance::System);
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
        let appearance = h.get(Role::Label, "界面主题").rect();
        assert!(search.right() < appearance.x);
        let zoom = h.get(Role::Switch, "快速调节字号").rect();
        assert!(zoom.bottom() < SIZE.1 && zoom.right() < SIZE.0);
        h.click(Role::Button, "图片与截图");
        h.settle();
        let last = h.get(Role::Button, "选择文件夹…").rect();
        assert!(last.y > title.bottom());
        assert!(last.bottom() < SIZE.1 && last.right() < SIZE.0);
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

#[test]
fn page_layout_controls_survive_restart_reset_together_and_revert_if_blocked() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"theme":"dark"}));
    let mut h = panel(dir.path());
    assert_eq!(h.app.tabs.editing.layout, PageLayout::default());
    h.click(Role::Button, "编辑器");
    h.settle();
    for (label, choice) in [("正文宽度", "较窄"), ("正文行距", "宽松")] {
        h.click(Role::ComboBox, label);
        h.settle();
        h.click(Role::ListBoxOption, choice);
        h.settle();
    }
    let expected = PageLayout {
        width: BodyWidth::Narrow,
        spacing: LineSpacing::Loose,
    };
    assert_eq!(h.app.tabs.editing.layout, expected);
    let mut next = panel(dir.path());
    assert_eq!(next.app.tabs.editing.layout, expected);
    next.click(Role::Button, "编辑器");
    next.settle();
    next.click(Role::Button, "恢复编辑器默认值");
    next.settle();
    let (look, edit, _, _) = super::store::load(dir.path());
    assert_eq!(look.theme, Appearance::Dark);
    assert_eq!(edit.layout, PageLayout::default());

    let blocked = tempdir().unwrap();
    fs::create_dir(blocked.path().join("settings.json")).unwrap();
    let mut h = panel(blocked.path());
    h.click(Role::Button, "编辑器");
    h.settle();
    h.click(Role::ComboBox, "正文行距");
    h.settle();
    h.click(Role::ListBoxOption, "紧凑");
    h.settle();
    assert_eq!(h.app.tabs.editing.layout, PageLayout::default());
    assert!(blocked.path().join("settings.json").is_dir());
}

#[test]
fn remote_loading_round_trips_on_images_page_and_preserves_unknown_options() {
    let dir = tempdir().unwrap();
    let config = dir.path().join("settings.json");
    fs::write(&config, r#"{"image_location":"assets","next_version":42}"#).unwrap();
    let mut h = panel(dir.path());
    assert_eq!(h.app.tabs.images.remote, RemoteImages::Visible);
    h.click(Role::TextInput, "搜索设置");
    h.type_text("联网");
    h.settle();
    h.click(Role::Button, "网络图片");
    h.settle();
    h.click(Role::ComboBox, "网络图片");
    h.settle();
    h.click(Role::ListBoxOption, "点击后加载");
    h.settle();
    assert_eq!(h.app.tabs.images.remote, RemoteImages::Click);
    let mut restored = panel(dir.path());
    assert_eq!(restored.app.tabs.images.remote, RemoteImages::Click);
    assert_eq!(restored.app.tabs.images.location, Location::Assets);
    restored.click(Role::Button, "图片与截图");
    restored.settle();
    restored.click(Role::Button, "恢复图片与截图默认值");
    restored.settle();
    assert_eq!(Settings::load(dir.path()), Settings::defaults(dir.path()));
    assert_eq!(crate::app::config::saved(dir.path())["next_version"], 42);
}
