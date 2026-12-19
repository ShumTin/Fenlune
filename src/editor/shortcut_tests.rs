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
fn optional_alt_arrows_move_text_without_first_moving_the_caret_or_editing_the_search_box() {
    let dir = tempdir().unwrap();
    let keys = serde_json::json!({"move_line_up":"alt-up","move_line_down":"alt-down","duplicate_line":"alt-shift-down"});
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), &keys, view);
        h.type_text("一\n二");
        h.settle();
        h.shortcut(Shortcut::new(Key::Up).alt());
        h.settle();
        assert_eq!(source(&h), "二\n一", "{view:?}");
        h.shortcut(Shortcut::new(Key::Down).alt());
        h.settle();
        assert_eq!(source(&h), "一\n二");
        h.shortcut(Shortcut::new(Key::Down).alt().shift());
        h.settle();
        assert_eq!(source(&h), "一\n二\n二");
        h.shortcut(Shortcut::command('f'));
        h.type_text("二");
        h.settle();
        h.shortcut(Shortcut::new(Key::Down).alt().shift());
        h.settle();
        assert_eq!(source(&h), "一\n二\n二");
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

#[test]
fn paragraph_bindings_share_markdown_transforms_and_undo_in_each_editor() {
    let dir = tempdir().unwrap();
    let shortcuts = serde_json::json!({
        "heading_1":"ctrl-1","heading_2":"ctrl-2","heading_3":"ctrl-3",
        "heading_4":"ctrl-4","heading_5":"ctrl-5","heading_6":"ctrl-6",
        "paragraph":"ctrl-0","quote":"f2","bullet_list":"f3","ordered_list":"f4","task_list":"f5"
    });
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), &shortcuts, view);
        h.type_text("章节");
        for (digit, prefix) in [
            ('1', "# "),
            ('2', "## "),
            ('3', "### "),
            ('4', "#### "),
            ('5', "##### "),
            ('6', "###### "),
            ('0', ""),
        ] {
            h.shortcut(Shortcut::command(digit));
            h.settle();
            assert_eq!(source(&h), format!("{prefix}章节"), "{view:?} {digit}");
        }
        for (key, prefix) in [
            (Key::F2, "> "),
            (Key::F3, "- "),
            (Key::F4, "1. "),
            (Key::F5, "- [ ] "),
        ] {
            h.key(key);
            h.settle();
            assert_eq!(source(&h), format!("{prefix}章节"), "{view:?} {key:?}");
            h.key(Key::Undo);
            h.settle();
            assert_eq!(source(&h), "章节");
        }
    }
}

#[test]
fn move_and_duplicate_lines_keep_reversed_selection_and_avoid_the_next_line_start() {
    let dir = tempdir().unwrap();
    let shortcuts =
        serde_json::json!({"move_line_up":"f2","move_line_down":"f3","duplicate_line":"f4"});
    let sample = "春\n夏🌙\n秋\n冬";
    let middle = "夏🌙\n秋\n";
    let first = "春\n".len();
    let end = first + middle.len();
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), &shortcuts, view);
        h.type_text(sample);
        h.app.tabs.current_mut().editor.reveal(end..first);
        h.settle();
        h.key(Key::F2);
        h.settle();
        assert_eq!(source(&h), "夏🌙\n秋\n春\n冬", "{view:?}");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(middle));
        h.key(Key::F2);
        h.settle();
        assert_eq!(source(&h), "夏🌙\n秋\n春\n冬");
        h.key(Key::Undo);
        h.settle();
        assert_eq!(source(&h), sample);
        assert_eq!(h.app.tabs.current().editor.selection(), end..first);
        h.key(Key::F4);
        h.settle();
        assert_eq!(source(&h), "春\n夏🌙\n秋\n夏🌙\n秋\n冬");
        assert_eq!(
            h.app.tabs.current().editor.selection(),
            end + middle.len()..end
        );
        h.key(Key::Undo);
        h.settle();
        h.key(Key::F3);
        h.settle();
        assert_eq!(source(&h), "春\n冬\n夏🌙\n秋");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("夏🌙\n秋"));
        h.key(Key::F3);
        h.settle();
        assert_eq!(source(&h), "春\n冬\n夏🌙\n秋");
    }
}

#[test]
fn task_shortcut_flips_only_real_tasks_in_the_selection_in_one_undo_step() {
    let dir = tempdir().unwrap();
    let bindings = serde_json::json!({"toggle_task":"f3"});
    let before = "前言\n\n- [ ] 事项\n  * [X] 校对\n\n> - [ ] 检查\n\n```\n- [x] 示例\n```\n\n结尾";
    let after = before.replace("[ ]", "[x]").replace("[X]", "[ ]");
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), &bindings, view);
        h.type_text(before);
        h.key(Key::SelectAll);
        h.settle();
        h.key(Key::F3);
        h.settle();
        assert_eq!(source(&h), after, "{view:?}");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(after.as_str()));
        h.key(Key::Undo);
        h.settle();
        assert_eq!(source(&h), before);
        h.app
            .tabs
            .current_mut()
            .editor
            .jump(before.find("校对").unwrap());
        h.settle();
        h.key(Key::F3);
        h.settle();
        assert_eq!(source(&h), before.replace("[X]", "[ ]"));
    }
}

#[test]
fn table_bindings_preserve_the_header_and_only_column_and_do_not_edit_outside_a_cell() {
    let dir = tempdir().unwrap();
    let bindings = serde_json::json!({
        "insert_row_above":"f1","insert_column_left":"f2","insert_column_right":"f3",
        "remove_row":"f4","remove_column":"f5","align_left":"f6","align_center":"f7",
        "align_right":"f8","align_default":"f9","move_line_up":"f10","duplicate_line":"f11"
    });
    let sample = "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n\n尾";
    for view in [View::Live, View::Source, View::Split] {
        let mut h = configured(dir.path(), &bindings, view);
        h.type_text(sample);
        h.settle();
        h.key(Key::F4);
        h.settle();
        assert_eq!(source(&h), sample);
        h.app
            .tabs
            .current_mut()
            .editor
            .jump(sample.find('乙').unwrap());
        h.settle();
        for key in [Key::F1, Key::F4, Key::F10, Key::F11] {
            h.key(key);
            h.settle();
            assert_eq!(source(&h), sample, "{view:?} {key:?}");
        }
        h.app
            .tabs
            .current_mut()
            .editor
            .jump(sample.find('二').unwrap());
        h.settle();
        for (key, delimiter) in [
            (Key::F6, ":---"),
            (Key::F7, ":---:"),
            (Key::F8, "---:"),
            (Key::F9, "---"),
        ] {
            h.key(key);
            h.settle();
            assert_eq!(
                source(&h),
                sample.replace("| --- |\n| 一", &format!("| {delimiter} |\n| 一")),
                "{view:?} {key:?}"
            );
        }
        for (key, expected) in [
            (Key::F1, "|     |     |\n| 一 | 二 |"),
            (Key::F2, "| 一 |     | 二 |"),
            (Key::F3, "| 一 | 二 |     |"),
            (Key::F4, "| --- | --- |\n\n尾"),
        ] {
            h.key(key);
            h.settle();
            assert!(
                source(&h).contains(expected),
                "{view:?} {key:?} {:?}",
                source(&h)
            );
            h.key(Key::Undo);
            h.settle();
            assert_eq!(source(&h), sample);
        }
        h.key(Key::F5);
        h.settle();
        let only = "| 甲 |\n| --- |\n| 一 |\n\n尾";
        assert_eq!(source(&h), only);
        h.key(Key::F5);
        h.settle();
        assert_eq!(source(&h), only);
    }
}
