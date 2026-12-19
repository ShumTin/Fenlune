use std::fs;
use std::path::Path;

use cpui::{Action, Appearance, Key, Shortcut, TextScale};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::app::shortcuts::{Binding, changed, parse};

use super::{MIN, Target, panel};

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
    assert!(h.find(Role::Label, "未设置").is_none());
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
                Some(binding.default_key()),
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
    h.get(Role::Label, "未设置");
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
    h.click(Role::Button, "常规");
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
        let restored = changed(&custom, action, Some(action.default_key()));
        for &other in Binding::all() {
            let expected = Some(other.default_key());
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
