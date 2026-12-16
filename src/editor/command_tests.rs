use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;
use crate::tests::select_view;

use super::View;

fn draft(source: &str) -> Harness<Fenlune> {
    let mut h = Harness::new(Fenlune::default());
    h.type_text(source);
    h.settle();
    h
}

#[test]
fn list_button_removes_one_recognized_marker_and_undo_restores_it() {
    for (raw, plain) in [
        ("+ 项", "项"),
        ("* 项", "项"),
        ("-\t项", "项"),
        ("- 上级\n  + 子项", "- 上级\n  子项"),
        ("> - 引用", "> 引用"),
    ] {
        let mut h = draft(raw);
        h.click(Role::Button, "无序列表");
        assert_eq!(h.app.tabs.current().document.source, plain, "{raw:?}");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.key(Key::Redo);
        h.type_text("末");
        assert_eq!(h.app.tabs.current().document.source, format!("{plain}末"));
    }
}

#[test]
fn mixed_list_selection_preserves_existing_markers_blank_lines_and_code() {
    let raw = "普通\n+ 甲\n* 乙\n\n```md\n- 代码\n```";
    let mut h = draft(raw);
    select_view(&mut h, "源码视图");
    h.key(Key::SelectAll);
    h.click(Role::Button, "无序列表");
    assert_eq!(h.app.tabs.current().document.source, format!("- {raw}"));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw));
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn live_enter_continues_the_current_item_and_exits_an_empty_one() {
    for (raw, after_enter, after_exit) in [
        ("- 项", "- 项\n- ", "- 项\n"),
        ("+ 项", "+ 项\n+ ", "+ 项\n"),
        ("* 项", "* 项\n* ", "* 项\n"),
        ("3. 甲", "3. 甲\n4. ", "3. 甲\n"),
        ("9) 甲", "9) 甲\n10) ", "9) 甲\n"),
        ("> 引文", "> 引文\n> ", "> 引文\n"),
        ("> > 引文", "> > 引文\n> > ", "> > 引文\n> "),
        ("> + 项", "> + 项\n> + ", "> + 项\n> "),
    ] {
        let mut h = draft(raw);
        h.key(Key::Enter);
        assert_eq!(h.app.tabs.current().document.source, after_enter, "{raw:?}");
        h.key(Key::Enter);
        assert_eq!(h.app.tabs.current().document.source, after_exit);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, after_enter);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
    }
}

#[test]
fn splitting_a_nested_item_keeps_the_suffix_and_caret_on_the_new_item() {
    let mut h = draft("- 甲\n  * 乙丙");
    h.key(Key::Left);
    h.key(Key::Enter);
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        "- 甲\n  * 乙\n  * 新丙"
    );
}

#[test]
fn tab_nests_and_shift_tab_restores_a_list_item_without_losing_focus() {
    for (raw, nested) in [
        ("- 甲\n- 乙", "- 甲\n  - 乙"),
        ("1. 甲\n2. 乙", "1. 甲\n   2. 乙"),
        ("> + 甲\n> + 乙", "> + 甲\n>   + 乙"),
    ] {
        let mut h = draft(raw);
        h.key(Key::Tab);
        assert_eq!(h.app.tabs.current().document.source, nested);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        h.type_text("丙");
        assert_eq!(h.app.tabs.current().document.source, format!("{raw}丙"));
    }
}

#[test]
fn empty_nested_item_leaves_one_level_without_erasing_the_parent() {
    let mut h = draft("- 甲\n  - 乙\n  - ");
    h.key(Key::Enter);
    assert_eq!(h.app.tabs.current().document.source, "- 甲\n  - 乙\n- ");
    h.key(Key::Enter);
    assert_eq!(h.app.tabs.current().document.source, "- 甲\n  - 乙\n");
}

#[test]
fn fenced_code_rejects_formatting_and_continues_only_indentation() {
    let raw = "```md\n  - 示例\n```";
    let mut h = draft(raw);
    h.app
        .tabs
        .current_mut()
        .editor
        .jump(raw.find("示例").unwrap() + "示例".len());
    h.settle();
    for action in ["加粗", "引用", "无序列表"] {
        h.click(Role::Button, action);
        assert_eq!(h.app.tabs.current().document.source, raw, "{action}");
    }
    h.key(Key::Enter);
    h.type_text("下一行");
    assert_eq!(
        h.app.tabs.current().document.source,
        "```md\n  - 示例\n  下一行\n```"
    );
}

#[test]
fn inline_code_wraps_embedded_backticks_and_toggles_without_losing_text() {
    for (raw, wrapped) in [("甲`乙", "``甲`乙``"), ("`甲", "`` `甲 ``")] {
        let mut h = draft(raw);
        h.key(Key::SelectAll);
        h.click(Role::Button, "行内代码");
        assert_eq!(h.app.tabs.current().document.source, wrapped);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw));
        h.click(Role::Button, "行内代码");
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn emphasis_inside_inline_code_leaves_the_literal_unchanged() {
    let raw = "运行 `cargo run`";
    let mut h = draft(raw);
    h.key(Key::Left);
    h.click(Role::Button, "加粗");
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn plain_break_does_not_continue_markup_in_source_or_on_shift_enter() {
    let mut h = draft("- 甲");
    h.shortcut(Shortcut::new(Key::Enter).shift());
    assert_eq!(h.app.tabs.current().document.source, "- 甲\n");
    h.key(Key::Undo);
    select_view(&mut h, "源码视图");
    h.key(Key::Enter);
    assert_eq!(h.app.tabs.current().document.source, "- 甲\n");
}
