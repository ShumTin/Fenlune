use std::fs;
use std::path::Path;

use cpui::{Action, Appearance, Key, Shortcut, TextScale};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::app::shortcuts::{Binding, changed, parse};
use crate::editor::View;
use crate::sidebar::Section;
use crate::tests::choose_path;

use super::{Group, MIN, Target, panel};

const RESET: &str = "恢复快捷键默认值";

fn shortcuts(root: &Path) -> Harness<Fenlune> {
    let mut h = panel(root);
    h.click(Role::Button, "快捷键");
    h.settle();
    h
}

fn edit(h: &mut Harness<Fenlune>, name: &str) {
    h.click(Role::Button, &format!("修改{name}快捷键"));
    h.settle();
    assert!(h.app.preferences.panel.capture.is_some());
    h.get(Role::Label, "请输入快捷键");
    assert!(h.all(Role::Dialog).is_empty());
}

fn click_away(h: &mut Harness<Fenlune>) {
    h.click_at((255., 52.));
    h.settle();
    assert!(h.app.preferences.panel.capture.is_none());
}

#[test]
fn restore_appears_only_for_saved_changes_and_hides_after_manual_rebinding() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    assert!(h.find(Role::Button, RESET).is_none());
    edit(&mut h, "新建文稿");
    h.key(Key::F2);
    h.settle();
    assert!(h.find(Role::Button, RESET).is_none());
    click_away(&mut h);
    h.get(Role::Button, RESET);
    edit(&mut h, "新建文稿");
    h.shortcut(Shortcut::command('n'));
    click_away(&mut h);
    assert!(h.find(Role::Button, RESET).is_none());
    h.click(Role::Button, "清除新建文稿快捷键");
    h.settle();
    h.click(Role::Button, RESET);
    h.settle();
    assert!(h.find(Role::Button, RESET).is_none());
    assert_eq!(
        Binding::New.resolve(&h.app.preferences.keymap),
        Some(Shortcut::command('n'))
    );
    assert_eq!(
        h.get(Role::Button, "修改新建文稿快捷键").node.description(),
        Some("Ctrl+N")
    );
}

#[test]
fn restore_resets_all_groups_discards_pending_input_and_preserves_unrelated_settings() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{"other":"retained","new":"f3","start_tab":"none","indent":"f4","bold":"none","leave_table":"f5"},
           "font_size":20,"indent_width":4}),
    );
    let mut h = shortcuts(dir.path());
    h.click(Role::RadioButton, "格式与插入");
    h.settle();
    edit(&mut h, "斜体");
    h.key(Key::F6);
    h.click(Role::Button, RESET);
    h.settle();
    assert!(h.app.preferences.panel.capture.is_none());
    assert!(h.find(Role::Button, RESET).is_none());
    h.get(Role::Label, "斜体");
    let saved = crate::app::config::saved(dir.path());
    assert_eq!(saved["shortcuts"], serde_json::json!({"other":"retained"}));
    assert_eq!(saved["font_size"], 20);
    assert_eq!(saved["indent_width"], 4);
    let reopened = shortcuts(dir.path());
    assert!(reopened.find(Role::Button, RESET).is_none());
    for &binding in Binding::all() {
        for app in [&h.app, &reopened.app] {
            assert_eq!(
                binding.resolve(&app.preferences.keymap),
                binding.default_key(),
                "{binding:?}"
            );
        }
    }
}

#[test]
fn compact_restore_stays_visible_and_keeps_changes_if_writing_fails() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"shortcuts":{"copy":"none"}}));
    let mut h = shortcuts(dir.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    let button = h.get(Role::Button, RESET).rect();
    let group = h.get(Role::ComboBox, "快捷键分组").rect();
    let title = h
        .all(Role::Label)
        .into_iter()
        .find(|label| label.name() == Some("快捷键") && label.rect().x >= group.x)
        .unwrap();
    assert!(button.x > title.rect().right());
    assert!(button.right() <= MIN.0 && button.bottom() <= group.y);
    let file = dir.path().join("settings.json");
    fs::write(&file, [0xff, 0xfe, 0x80]).unwrap();
    h.click(Role::Button, RESET);
    h.settle();
    assert_eq!(fs::read(&file).unwrap(), [0xff, 0xfe, 0x80]);
    assert_eq!(Binding::Copy.resolve(&h.app.preferences.keymap), None);
    h.get(Role::Button, RESET);
}

#[test]
fn recording_prompt_has_a_blue_background_and_legible_text_in_both_themes() {
    let dir = tempdir().unwrap();
    for appearance in [Appearance::Light, Appearance::Dark] {
        let mut h = shortcuts(dir.path());
        h.ctx.set_appearance(appearance);
        h.settle();
        edit(&mut h, "新建文稿");
        let rect = h.get(Role::Label, "请输入快捷键").rect();
        let frame = h.snapshot();
        let mut fill = 0;
        let mut ink = 0;
        for y in rect.y as usize..rect.bottom() as usize {
            for x in rect.x as usize..rect.right() as usize {
                let [b, g, r, _] = frame.pixels[y * frame.width as usize + x].to_le_bytes();
                fill += usize::from(b > r.saturating_add(60) && g > r);
                ink += usize::from(if appearance == Appearance::Light {
                    r.min(g).min(b) > 230
                } else {
                    r.max(g).max(b) < 40
                });
            }
        }
        assert!(
            fill > 300 && ink > 40,
            "{appearance:?} 蓝底 {fill} 文字 {ink}"
        );
    }
}

#[test]
fn keycaps_start_inline_capture_and_the_new_chord_is_searchable_and_works_after_restart() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    let row = h.get(Role::Button, "修改新建文稿快捷键").rect();
    h.click_at((row.right() - 12., row.y + row.h * 0.5));
    h.settle();
    h.get(Role::Label, "请输入快捷键");
    let key = Shortcut::command('l').shift().alt();
    h.shortcut(key);
    h.settle();
    assert!(h.find(Role::Label, "请输入快捷键").is_none());
    assert!(!dir.path().join("settings.json").exists());
    click_away(&mut h);
    assert_eq!(Binding::New.resolve(&h.app.preferences.keymap), Some(key));
    h.shortcut(Shortcut::command('f'));
    h.type_text("Ctrl + Shift + Alt + L");
    h.settle();
    h.click(Role::Button, "新建文稿");
    h.settle();
    assert!(
        h.app
            .preferences
            .panel
            .highlighted(Target::Binding(Binding::New))
    );

    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    h.type_text("原稿");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.shortcut(key);
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert!(h.app.tabs.current().document.source.is_empty());
    assert_eq!(h.app.tabs.pages[0].document.source, "原稿");
}

#[test]
fn conflicts_display_below_the_binding_and_never_replace_the_saved_key() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    edit(&mut h, "打开文件");
    h.shortcut(Shortcut::command('f'));
    h.settle();
    let message = h.get(Role::Label, "Ctrl+F 已用于「查找」").rect();
    let field = h.get(Role::Button, "修改打开文件快捷键").rect();
    let below = h.get(Role::Label, "打开文件夹").rect();
    assert!(field.bottom() <= message.y && message.bottom() < below.y);
    click_away(&mut h);
    h.get(Role::Label, "Ctrl+F 已用于「查找」");
    assert_eq!(
        Binding::Open.resolve(&h.app.preferences.keymap),
        Some(Shortcut::command('o'))
    );
    edit(&mut h, "打开文件");
    h.shortcut(Shortcut::new('j'));
    h.settle();
    h.get(Role::Label, "请使用 Ctrl、Alt 组合键或 F1 至 F12");
    h.key(Key::F2);
    h.settle();
    assert!(
        h.find(Role::Label, "请使用 Ctrl、Alt 组合键或 F1 至 F12")
            .is_none()
    );
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.preferences.panel.capture.is_none());
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn switching_rows_saves_the_previous_key_and_clicking_clear_discards_the_new_input() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{"open":"f3","other":"yes"}}),
    );
    let mut h = shortcuts(dir.path());
    edit(&mut h, "新建文稿");
    h.key(Key::F2);
    h.settle();
    edit(&mut h, "保存");
    assert_eq!(
        Binding::New.resolve(&h.app.preferences.keymap),
        Some(Shortcut::new(Key::F2))
    );
    h.key(Key::F4);
    h.click(Role::Button, "清除保存快捷键");
    h.settle();
    assert!(h.app.preferences.panel.capture.is_none());
    assert!(h.get(Role::Button, "清除保存快捷键").node.is_disabled());
    assert_eq!(
        h.get(Role::Button, "修改保存快捷键").node.description(),
        Some("未设置")
    );
    let saved = crate::app::config::saved(dir.path());
    assert_eq!(
        saved["shortcuts"],
        serde_json::json!({"open":"f3","other":"yes","new":"f2","save":"none"})
    );
    let mut h = shortcuts(dir.path());
    assert_eq!(Binding::Save.resolve(&h.app.preferences.keymap), None);
    assert_eq!(
        Binding::Open.resolve(&h.app.preferences.keymap),
        Some(Shortcut::new(Key::F3))
    );
    edit(&mut h, "新建文稿");
    h.shortcut(Shortcut::command('n'));
    h.click(Role::Button, "外观");
    h.settle();
    h.click(Role::Button, "快捷键");
    h.settle();
    edit(&mut h, "保存");
    h.shortcut(Shortcut::command('s'));
    click_away(&mut h);
    assert_eq!(
        crate::app::config::saved(dir.path())["shortcuts"],
        serde_json::json!({"open":"f3","other":"yes"})
    );
}

#[test]
fn failed_writes_keep_the_current_shortcut_intact() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("settings.json");
    fs::write(&file, [0xff, 0xfe, 0x80]).unwrap();
    let mut h = shortcuts(dir.path());
    edit(&mut h, "保存");
    h.key(Key::F3);
    click_away(&mut h);
    assert_eq!(
        Binding::Save.resolve(&h.app.preferences.keymap),
        Some(Shortcut::command('s'))
    );
    h.click(Role::Button, "清除保存快捷键");
    h.settle();
    assert_eq!(
        Binding::Save.resolve(&h.app.preferences.keymap),
        Some(Shortcut::command('s'))
    );
    assert_eq!(fs::read(file).unwrap(), [0xff, 0xfe, 0x80]);
}

#[test]
fn inline_capture_and_the_clear_button_fit_large_text_in_the_smallest_window() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    edit(&mut h, "新建文稿");
    h.shortcut(Shortcut::command('l').shift().alt());
    h.settle();
    let rect = h.get(Role::Button, "修改新建文稿快捷键").rect();
    let clear = h.get(Role::Button, "清除新建文稿快捷键").rect();
    assert!(
        rect.x >= 0. && rect.w > 200. && rect.right() <= clear.x,
        "改键 {rect:?}，清除 {clear:?}"
    );
    assert!(clear.right() <= MIN.0 && clear.bottom() < MIN.1);
    click_away(&mut h);
}

#[test]
fn invalid_saved_keys_do_not_steal_defaults_or_break_valid_customizations() {
    let map = parse([
        ("save", "ctrl-o"),
        ("new", "ctrl-s"),
        ("open_folder", "f7"),
        ("cut", "q"),
        ("copy", "f8"),
        ("paste", "f8"),
        ("invalid", "f4"),
    ]);
    assert_eq!(Binding::Save.resolve(&map), Some(Shortcut::command('s')));
    assert_eq!(Binding::New.resolve(&map), Some(Shortcut::command('n')));
    assert_eq!(Binding::Folder.resolve(&map), Some(Shortcut::new(Key::F7)));
    assert_eq!(Binding::Cut.resolve(&map), Some(Shortcut::command('x')));
    assert_ne!(Binding::Copy.resolve(&map), Binding::Paste.resolve(&map));
}

#[test]
fn clearing_and_rebinding_each_action_leaves_every_other_context_alone() {
    let defaults = parse([]);
    for &action in Binding::all() {
        let cleared = changed(&defaults, action, None);
        assert_eq!(action.resolve(&cleared), None, "{action:?}");
        let key = Shortcut::command('l').shift().alt();
        action.validate(key, &cleared).unwrap();
        let custom = changed(&cleared, action, Some(key));
        assert_eq!(action.resolve(&custom), Some(key));
        let restored = changed(&custom, action, action.default_key());
        for &other in Binding::all() {
            let expected = other.default_key();
            assert_eq!(other.resolve(&restored), expected, "{action:?} / {other:?}");
            if action != other {
                assert_eq!(other.resolve(&cleared), expected);
                assert_eq!(other.resolve(&custom), expected);
            }
        }
    }
}

#[test]
fn switching_windows_refreshes_bindings_and_cleared_commands_remain_available_by_mouse() {
    let dir = tempdir().unwrap();
    let mut main = Harness::new(Fenlune::with_draft());
    main.app.restore_local(dir.path());
    main.type_text("原来的内容");
    main.shortcut(Shortcut::command(','));
    let mut settings = panel(dir.path());
    std::mem::swap(&mut settings.app, &mut main.app);
    settings.settle();
    settings.click(Role::Button, "快捷键");
    settings.settle();
    edit(&mut settings, "新建文稿");
    settings.key(Key::F2);
    settings.ctx.set_window_focused(false);
    settings.settle();
    std::mem::swap(&mut settings.app, &mut main.app);
    main.settle();
    assert_eq!(
        main.get(Role::Button, "新建文稿").node.description(),
        Some("新建  F2")
    );
    main.shortcut(Shortcut::command('n'));
    assert_eq!(main.app.tabs.pages.len(), 1);
    main.key(Key::F2);
    main.settle();
    assert_eq!(main.app.tabs.pages.len(), 2);
    main.type_text("新稿");
    std::mem::swap(&mut settings.app, &mut main.app);
    settings.ctx.set_window_focused(true);
    settings.settle();
    settings.click(Role::Button, "清除新建文稿快捷键");
    settings.settle();
    std::mem::swap(&mut settings.app, &mut main.app);
    main.settle();
    assert_eq!(
        main.get(Role::Button, "新建文稿").node.description(),
        Some("新建")
    );
    main.key(Key::F2);
    main.shortcut(Shortcut::command('n'));
    assert_eq!(main.app.tabs.pages.len(), 2);
    main.click(Role::Button, "文件");
    main.click(Role::MenuItem, "新建");
    main.settle();
    assert_eq!(main.app.tabs.pages.len(), 3);
    assert_eq!(main.app.tabs.pages[1].document.source, "新稿");
}

#[test]
fn clearing_a_context_specific_default_does_not_disable_its_other_use() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{"start_tab":"none","indent":"none"}}),
    );
    let mut app = Fenlune::start(None);
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    h.shortcut(Shortcut::command('t'));
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.click(Role::Button, "新建文件");
    h.settle();
    h.key(Key::Tab);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "");
    h.shortcut(Shortcut::command('t'));
    h.settle();
    assert!(h.app.tabs.current().document.source.contains("| --- |"));
    let cell = h.get(Role::MultilineTextInput, "当前单元格").rect();
    h.key(Key::Tab);
    h.settle();
    assert!(h.get(Role::MultilineTextInput, "当前单元格").rect().x > cell.x);
}

fn search_keys(h: &mut Harness<Fenlune>, query: &str) {
    h.click(Role::TextInput, "搜索快捷键");
    h.shortcut(Shortcut::command('a'));
    h.type_text(query);
    h.settle();
}

#[test]
fn all_lists_each_command_once_and_filters_by_group_name_key_and_binding_state() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    assert_eq!(h.app.preferences.panel.group, Group::All);
    for &binding in Binding::all() {
        let name = format!("修改{}快捷键", binding.label());
        let button = h.get(Role::Button, &name);
        if binding.default_key().is_none() {
            assert_eq!(button.node.description(), Some("未设置"), "{name}");
        }
    }
    let field = h.get(Role::TextInput, "搜索快捷键").rect();
    h.scroll_at((515., 490.), 0., 1820.);
    h.settle();
    assert_eq!(h.get(Role::TextInput, "搜索快捷键").rect(), field);
    search_keys(&mut h, "cTrL + t");
    h.get(Role::Button, "修改新建标签页（起始页）快捷键");
    h.get(Role::Button, "修改插入表格（正文）快捷键");
    assert!(h.find(Role::Button, "修改下一个标签页快捷键").is_none());
    h.click(Role::RadioButton, "表格");
    h.settle();
    h.get(Role::Label, "没有找到匹配的快捷键");
    h.click(Role::Button, "清空快捷键搜索");
    h.settle();
    h.get(Role::Button, "修改列居中快捷键");
    assert!(h.find(Role::Button, "修改新建文稿快捷键").is_none());
    search_keys(&mut h, "未设置");
    h.get(Role::Button, "修改左侧插入列快捷键");
    assert!(h.find(Role::Button, "修改单元格内换行快捷键").is_none());
    h.click(Role::RadioButton, "全部");
    h.settle();
    h.get(Role::Button, "修改一级标题快捷键");
    h.get(Role::Button, "修改显示大纲快捷键");
    assert!(h.find(Role::Button, "修改保存快捷键").is_none());
    search_keys(&mut h, "加粗");
    h.get(Role::Button, "修改粗体快捷键");
    search_keys(&mut h, "pdf");
    h.get(Role::Button, "修改导出为 PDF快捷键");
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert!(h.app.preferences.panel.key_query.is_empty());
    h.get(Role::Button, "修改保存快捷键");
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn filtered_rebinding_rejects_hidden_conflicts_persists_and_clears_an_optional_key() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    search_keys(&mut h, "h1");
    edit(&mut h, "一级标题");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    h.get(Role::Label, "Ctrl+N 已用于「新建文稿」");
    assert!(!h.key(Key::Escape).request_close);
    h.settle();
    assert_eq!(h.app.preferences.panel.key_query, "h1");
    assert!(!dir.path().join("settings.json").exists());
    edit(&mut h, "一级标题");
    h.shortcut(Shortcut::command('1'));
    click_away(&mut h);
    search_keys(&mut h, "ctrl + 1");
    assert_eq!(
        h.get(Role::Button, "修改一级标题快捷键").node.description(),
        Some("Ctrl+1")
    );
    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut doc = Harness::new(app);
    doc.type_text("星月");
    doc.shortcut(Shortcut::command('1'));
    doc.settle();
    assert_eq!(doc.app.tabs.current().document.source, "# 星月");

    let mut h = shortcuts(dir.path());
    search_keys(&mut h, "1级标题");
    h.click(Role::Button, "清除一级标题快捷键");
    h.settle();
    assert!(h.find(Role::Button, RESET).is_none());
    assert_eq!(
        h.get(Role::Button, "修改一级标题快捷键").node.description(),
        Some("未设置")
    );
    assert!(
        crate::app::config::saved(dir.path())["shortcuts"]
            .get("heading_1")
            .is_none()
    );
    let h = shortcuts(dir.path());
    assert_eq!(Binding::Heading1.resolve(&h.app.preferences.keymap), None);
}

#[test]
fn shortcut_search_and_global_navigation_do_not_hide_each_others_results() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    h.click(Role::RadioButton, "编辑与查找");
    search_keys(&mut h, "移动行");
    h.get(Role::Button, "修改向上移动行快捷键");
    h.shortcut(Shortcut::command('f'));
    h.type_text("恢复默认列对齐");
    h.settle();
    h.click(Role::Button, "恢复默认列对齐");
    h.settle();
    assert!(h.app.preferences.panel.key_query.is_empty());
    assert_eq!(h.app.preferences.panel.group, Group::Cells);
    let target = h.get(Role::Button, "修改恢复默认列对齐快捷键").rect();
    assert!(target.y > h.get(Role::TextInput, "搜索快捷键").rect().bottom());
    assert!(target.bottom() <= super::SIZE.1);
}

#[test]
fn compact_key_filters_and_conflict_stay_visible_at_maximum_text_scale() {
    let dir = tempdir().unwrap();
    let mut h = shortcuts(dir.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    let group = h.get(Role::ComboBox, "快捷键分组").rect();
    let search = h.get(Role::TextInput, "搜索快捷键").rect();
    assert!(group.right() < search.x && search.right() <= MIN.0);
    search_keys(&mut h, "标题");
    edit(&mut h, "二级标题");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    let issue = h.get(Role::Label, "Ctrl+N 已用于「新建文稿」").rect();
    assert!(
        issue.y > search.bottom() && issue.bottom() <= MIN.1,
        "{issue:?}"
    );
    assert!(issue.x > group.x && issue.right() <= MIN.0, "{issue:?}");
}

#[test]
fn workspace_keys_switch_views_and_sidebars_keep_the_draft_and_respect_modal_prompts() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{
            "read_view":"f1","source_view":"f2","split_view":"f3","live_view":"f4",
            "toggle_sidebar":"f5","show_outline":"f6","show_files":"f7","close_all":"f8",
            "zoom_in":"f9","zoom_out":"f10","zoom_reset":"f11","heading_2":"f12"
        }}),
    );
    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    h.resize(1000, 680);
    h.type_text("草稿");
    h.settle();
    for (key, view) in [
        (Key::F1, View::Read),
        (Key::F2, View::Source),
        (Key::F3, View::Split),
        (Key::F4, View::Live),
    ] {
        h.key(key);
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, view);
        if view == View::Read {
            h.key(Key::F12);
            h.settle();
            assert_eq!(h.app.tabs.current().document.source, "草稿");
        }
    }
    let size = h.app.preferences.look.font_size;
    for (key, expected) in [
        (Key::F9, size + 1),
        (Key::F10, size),
        (Key::F10, size - 1),
        (Key::F11, size),
    ] {
        h.key(key);
        h.settle();
        assert_eq!(h.app.preferences.look.font_size, expected);
    }
    h.key(Key::F5);
    h.settle();
    assert!(h.app.collapsed);
    h.key(Key::F6);
    h.settle();
    assert!(!h.app.collapsed && h.app.sidebar.section == Section::Outline);
    h.resize(600, 480);
    h.key(Key::F7);
    h.settle();
    assert!(h.app.floating && h.app.sidebar.section == Section::Files);
    h.key(Key::F5);
    h.settle();
    assert!(!h.app.floating);
    h.key(Key::F8);
    h.settle();
    h.get(Role::Button, "取消");
    h.key(Key::F1);
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.click(Role::Button, "取消");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "草稿");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn file_bindings_use_the_active_document_and_open_cancellable_pickers() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("一页.md");
    fs::write(&file, "原稿").unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{
            "copy_path":"f1","history":"f2","export_pdf":"f3","export_html":"f4",
            "export_offline":"f5","insert_image":"f6","reveal":"f7"
        }}),
    );
    let mut app = Fenlune::start(Some(file.clone()));
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    h.settle();
    assert_eq!(h.key(Key::F1).clipboard.as_deref(), file.to_str());
    h.key(Key::F2);
    h.settle();
    h.get(Role::Dialog, "历史版本");
    h.key(Key::Escape);
    h.settle();
    for (key, name) in [
        (Key::F3, "导出为 PDF"),
        (Key::F4, "导出为 HTML"),
        (Key::F5, "导出为离线 HTML"),
        (Key::F6, "插入图片"),
    ] {
        let output = h.key(key);
        let picker = &output.file_dialog.as_ref().expect(name).1;
        assert_eq!(picker.title.as_deref(), Some(name));
        assert_eq!(picker.directory.as_deref(), file.parent());
        choose_path(&mut h, Vec::new());
        h.settle();
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "原稿");
    assert!(!h.app.tabs.current().document.dirty());
    h.shortcut(Shortcut::command('n'));
    h.settle();
    assert!(h.key(Key::F1).clipboard.is_none());
    h.key(Key::F7);
    h.settle();
    assert!(h.app.reveal.is_none());
}
