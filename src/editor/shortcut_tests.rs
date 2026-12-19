use std::path::Path;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;

use super::{View, paste::with_html};

fn configured(root: &Path, shortcuts: &serde_json::Value, view: View) -> Harness<Fenlune> {
    crate::app::config::seed(root, serde_json::json!({"shortcuts":shortcuts}));
    let mut app = Fenlune::with_draft();
    app.restore_local(root);
    app.tabs.current_mut().editor.view = view;
    Harness::new(app)
}

fn source(h: &Harness<Fenlune>) -> &str {
    &h.app.tabs.current().document.source
}

#[test]
fn remapped_edit_commands_replace_native_shortcuts_without_losing_selection_or_history() {
    let dir = tempdir().unwrap();
    let bindings =
        &serde_json::json!({"undo":"f2","redo":"f3","cut":"f4","copy":"f5","select_all":"f6"});
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), bindings, view);
        let text = "首行\n\n尾段";
        h.type_text(text);
        h.shortcut(Shortcut::command('z'));
        assert_eq!(source(&h), text, "{view:?}");
        h.shortcut(Shortcut::command('a'));
        assert!(h.key(Key::F5).clipboard.is_none());
        h.key(Key::F6);
        h.settle();
        assert!(h.shortcut(Shortcut::command('c')).clipboard.is_none());
        assert_eq!(h.key(Key::F5).clipboard.as_deref(), Some(text), "{view:?}");
        h.shortcut(Shortcut::command('x'));
        assert_eq!(source(&h), text);
        assert_eq!(h.key(Key::F4).clipboard.as_deref(), Some(text));
        h.settle();
        assert_eq!(source(&h), "", "{view:?}");
        h.key(Key::F2);
        h.settle();
        assert_eq!(source(&h), text);
        h.shortcut(Shortcut::command('y'));
        h.shortcut(Shortcut::command('z').shift());
        assert_eq!(source(&h), text);
        h.key(Key::F3);
        h.settle();
        assert_eq!(source(&h), "");
    }
}

#[test]
fn native_paste_chords_stop_inserting_after_rebinding_and_new_chords_paste_once() {
    let dir = tempdir().unwrap();
    let bindings = &serde_json::json!({"paste":"ctrl-j","paste_plain":"ctrl-shift-j"});
    with_html("<b>冬</b>", || {
        for view in [View::Live, View::Source, View::Split] {
            let mut h = configured(dir.path(), bindings, view);
            h.type_text("选中");
            h.key(Key::SelectAll);
            for key in [Shortcut::command('v'), Shortcut::command('v').shift()] {
                h.ctx.input.text.push('冬');
                h.shortcut(key);
                h.settle();
                assert_eq!(source(&h), "选中", "{view:?} {key}");
            }
            h.ctx.input.text.push('冬');
            h.shortcut(Shortcut::command('j'));
            h.settle();
            assert_eq!(source(&h), "**冬**", "{view:?}");
            h.key(Key::Undo);
            h.settle();
            assert_eq!(source(&h), "选中");
            h.key(Key::SelectAll);
            h.ctx.input.text.push('冬');
            h.shortcut(Shortcut::command('j').shift());
            h.settle();
            assert_eq!(source(&h), "冬", "{view:?}");
        }
    });
}

#[test]
fn former_copy_chords_can_format_text_without_copying_or_inserting_code() {
    let dir = tempdir().unwrap();
    let bindings =
        &serde_json::json!({"copy":"f5","bold":"ctrl-c","code_block":"f6","italic":"ctrl-shift-c"});
    for (key, expected) in [
        (Shortcut::command('c'), "**月光**"),
        (Shortcut::command('c').shift(), "*月光*"),
    ] {
        let mut h = configured(dir.path(), bindings, View::Live);
        h.type_text("月光");
        h.key(Key::SelectAll);
        h.shortcut(Shortcut::command('b'));
        h.shortcut(Shortcut::command('i'));
        assert_eq!(source(&h), "月光");
        assert!(h.shortcut(key).clipboard.is_none());
        h.settle();
        assert_eq!(source(&h), expected, "{key}");
        h.key(Key::Undo);
        assert_eq!(source(&h), "月光");
    }
}

#[test]
fn cleared_clipboard_chords_do_not_copy_cut_or_insert_text() {
    let dir = tempdir().unwrap();
    let bindings =
        &serde_json::json!({"copy":"none","cut":"none","paste":"none","paste_plain":"none"});
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), bindings, view);
        h.type_text("稿件");
        h.key(Key::SelectAll);
        for key in [Shortcut::command('c'), Shortcut::command('x')] {
            assert!(h.shortcut(key).clipboard.is_none());
            assert_eq!(source(&h), "稿件");
        }
        for key in [Shortcut::command('v'), Shortcut::command('v').shift()] {
            h.ctx.input.text.push_str("剪贴板");
            h.shortcut(key);
            h.settle();
            assert_eq!(source(&h), "稿件");
        }
        h.type_text("换");
        assert_eq!(source(&h), "换");
    }
}

#[test]
fn a_freed_paste_chord_can_be_reused_for_formatting() {
    let dir = tempdir().unwrap();
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(
            dir.path(),
            &serde_json::json!({"paste":"none","bold":"ctrl-v"}),
            view,
        );
        h.type_text("选择");
        h.key(Key::SelectAll);
        h.ctx.input.text.push_str("剪贴板");
        h.shortcut(Shortcut::command('v'));
        h.settle();
        assert_eq!(source(&h), "**选择**", "{view:?}");
        h.key(Key::Undo);
        assert_eq!(source(&h), "选择");
    }
}

#[test]
fn custom_indent_does_not_depend_on_shift_or_interfere_with_cell_navigation() {
    let dir = tempdir().unwrap();
    let bindings = &serde_json::json!({"indent":"ctrl-shift-j","outdent":"ctrl-j"});
    let mut h = configured(dir.path(), bindings, View::Live);
    h.type_text("段落");
    h.shortcut(Shortcut::command('j').shift());
    h.settle();
    assert_eq!(source(&h), "\t段落");
    h.shortcut(Shortcut::command('j'));
    h.settle();
    assert_eq!(source(&h), "段落");
    let table = "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |";
    h.key(Key::SelectAll);
    h.type_text(table);
    h.settle();
    h.click(Role::Label, "甲");
    h.settle();
    h.shortcut(Shortcut::command('j').shift());
    h.settle();
    assert_eq!(source(&h), table);
    h.key(Key::Tab);
    h.settle();
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前单元格").node.value(),
        Some("乙")
    );
}

#[test]
fn remapped_table_commands_keep_old_keys_from_changing_the_markdown() {
    let dir = tempdir().unwrap();
    let bindings = &serde_json::json!({"insert_row":"f5","next_cell":"f6","previous_cell":"f7","leave_table":"f8","next_row":"f9","cell_break":"f10"});
    let mut h = configured(dir.path(), bindings, View::Live);
    let table = "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n\n下文";
    h.type_text(table);
    h.settle();
    h.click(Role::Label, "甲");
    h.settle();
    for key in [
        Shortcut::new(Key::Tab),
        Shortcut::new(Key::Tab).shift(),
        Shortcut::new(Key::Enter),
        Shortcut::new(Key::Enter).shift(),
        Shortcut::command(Key::Enter),
        Shortcut::command(Key::Enter).shift(),
    ] {
        h.shortcut(key);
        h.settle();
        assert_eq!(source(&h), table, "{key}");
        assert_eq!(
            h.get(Role::MultilineTextInput, "当前单元格").node.value(),
            Some("甲")
        );
    }
    for (key, expected) in [(Key::F6, "乙"), (Key::F7, "甲")] {
        h.key(key);
        h.settle();
        assert_eq!(
            h.get(Role::MultilineTextInput, "当前单元格").node.value(),
            Some(expected)
        );
    }
    h.key(Key::F9);
    h.settle();
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前单元格").node.value(),
        Some("一")
    );
    h.key(Key::F10);
    h.settle();
    assert_eq!(source(&h), table.replace("一", "一<br>"));
    h.key(Key::F5);
    h.settle();
    assert_eq!(source(&h).lines().count(), table.lines().count() + 1);
    h.key(Key::F8);
    h.settle();
    assert!(h.find(Role::MultilineTextInput, "当前单元格").is_none());
    h.type_text("尾");
    assert!(source(&h).ends_with("尾下文"));
}
