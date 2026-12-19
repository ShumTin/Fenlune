use cpui::{Key, Shortcut};
use cpui_test::Role;

use crate::tests::{draft, select_view};

use super::View;

#[test]
fn disabling_continuation_keeps_empty_exits_and_code_indentation() {
    for raw in ["- 项", "3. 甲", "- [x] 完成", "> 引文", "> - 引用列表"] {
        let mut h = draft(raw);
        h.app.tabs.editing.continue_lists = false;
        h.key(Key::Enter);
        h.type_text("续");
        assert_eq!(h.app.tabs.current().document.source, format!("{raw}\n续"));
    }
    for (raw, expected) in [
        ("- ", ""),
        ("> > ", "> "),
        ("- 甲\n  - 乙\n  - ", "- 甲\n  - 乙\n- "),
    ] {
        let mut h = draft(raw);
        h.app.tabs.editing.continue_lists = false;
        h.key(Key::Enter);
        assert_eq!(h.app.tabs.current().document.source, expected);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
    let mut h = draft("```md\n  - 代码\n```");
    h.app.tabs.editing.continue_lists = false;
    h.app
        .tabs
        .current_mut()
        .editor
        .jump("```md\n  - 代码".len());
    h.settle();
    h.key(Key::Enter);
    h.type_text("续");
    assert_eq!(
        h.app.tabs.current().document.source,
        "```md\n  - 代码\n  续\n```"
    );
}

#[test]
fn tab_indentation_keeps_the_source_until_a_command_and_undoes_as_one_edit() {
    for view in [View::Live, View::Split, View::Source] {
        let raw = "第一行\n  第二行\n末行";
        let mut h = draft(raw);
        h.app.tabs.editing.use_tabs = true;
        h.app.tabs.editing.indent = 3;
        let editor = &mut h.app.tabs.current_mut().editor;
        editor.view = view;
        editor.reveal(0..raw.find("末行").unwrap());
        h.settle();
        h.key(Key::Tab);
        let indented = "\t第一行\n\t  第二行\n末行";
        assert_eq!(h.app.tabs.current().document.source, indented, "{view:?}");
        h.app.tabs.editing.indent = 8;
        h.app.tabs.editing.use_tabs = false;
        h.settle();
        assert_eq!(h.app.tabs.current().document.source, indented);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, indented);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn fenced_code_preserves_real_tabs_across_enter_and_outdent() {
    let raw = "~~~rust\n  let n = 1;\n~~~";
    let mut h = draft(raw);
    h.app.tabs.editing.use_tabs = true;
    h.app.tabs.editing.indent = 4;
    h.app
        .tabs
        .current_mut()
        .editor
        .jump(raw.find(';').unwrap() + 1);
    h.settle();
    h.key(Key::Tab);
    h.key(Key::Enter);
    h.type_text("n");
    assert_eq!(
        h.app.tabs.current().document.source,
        "~~~rust\n\t  let n = 1;\n\t  n\n~~~"
    );
    h.shortcut(Shortcut::new(Key::Tab).shift());
    assert_eq!(
        h.app.tabs.current().document.source,
        "~~~rust\n\t  let n = 1;\n  n\n~~~"
    );
}

#[test]
fn four_space_indentation_round_trips_ranges_without_changing_list_or_table_navigation() {
    for view in [View::Live, View::Split, View::Source] {
        let raw = "第一行\n  第二行\n末行";
        let mut h = draft(raw);
        h.app.tabs.editing.indent = 4;
        let editor = &mut h.app.tabs.current_mut().editor;
        editor.view = view;
        editor.reveal(raw.find("末行").unwrap()..0);
        h.settle();
        h.key(Key::Tab);
        let indented = "    第一行\n      第二行\n末行";
        assert_eq!(h.app.tabs.current().document.source, indented, "{view:?}");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.key(Key::Redo);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, "第一行\n第二行\n末行");
    }
    let mut h = draft("- 甲\n- 乙");
    h.app.tabs.editing.use_tabs = true;
    h.app.tabs.editing.indent = 4;
    h.key(Key::Tab);
    assert_eq!(h.app.tabs.current().document.source, "- 甲\n  - 乙");
    let mut h = draft("| 甲 | 乙 |\n| --- | --- |");
    h.app.tabs.editing.use_tabs = true;
    h.app.tabs.editing.indent = 4;
    h.app.tabs.current_mut().editor.jump(2);
    h.settle();
    h.key(Key::Tab);
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        "| 甲 | 乙新 |\n| --- | --- |"
    );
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
fn tab_indents_the_current_line_in_every_editor_without_moving_focus() {
    for view in [View::Live, View::Split, View::Source] {
        let mut h = draft("");
        h.app.tabs.current_mut().editor.view = view;
        h.app.tabs.current_mut().editor.activate();
        h.settle();
        h.key(Key::Tab);
        h.type_text("第一行");
        assert_eq!(h.app.tabs.current().document.source, "  第一行", "{view:?}");
        h.shortcut(Shortcut::new(Key::Tab).shift());
        h.type_text("。\n甲乙");
        h.key(Key::Left);
        h.key(Key::Tab);
        h.type_text("🌙");
        assert_eq!(
            h.app.tabs.current().document.source,
            "第一行。\n  甲🌙乙",
            "{view:?}"
        );
    }
}

#[test]
fn tab_shifts_selected_lines_once_and_keeps_the_trailing_line_outside() {
    let raw = "前言\n\n```rs\n甲🌙\n  乙\n丙\n```";
    let start = raw.find('🌙').unwrap();
    let end = raw.find('丙').unwrap();
    for selection in [start..end, end..start] {
        let mut h = draft(raw);
        h.app.tabs.current_mut().editor.reveal(selection);
        h.settle();
        h.key(Key::Tab);
        let shifted = "前言\n\n```rs\n  甲🌙\n    乙\n丙\n```";
        assert_eq!(h.app.tabs.current().document.source, shifted);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙\n    乙\n"));
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.key(Key::Redo);
        assert_eq!(h.app.tabs.current().document.source, shifted);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙\n  乙\n"));
    }
}

#[test]
fn shift_tab_handles_hard_tabs_short_indents_and_unindented_text() {
    let mut h = draft("\t甲\n 乙\n丙\n   丁");
    select_view(&mut h, "源码视图");
    h.key(Key::SelectAll);
    h.shortcut(Shortcut::new(Key::Tab).shift());
    assert_eq!(h.app.tabs.current().document.source, "甲\n乙\n丙\n 丁");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "\t甲\n 乙\n丙\n   丁");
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
fn tab_moves_selected_items_once_and_preserves_both_selection_directions() {
    let raw = "- 甲\n- 乙\n- 丙\n- 丁";
    let nested = "- 甲\n  - 乙\n  - 丙\n- 丁";
    let start = raw.find('乙').unwrap();
    let end = raw.find('丙').unwrap() + '丙'.len_utf8();
    for selection in [start..end, end..start] {
        let mut h = draft(raw);
        h.app.tabs.current_mut().editor.reveal(selection.clone());
        h.settle();
        h.key(Key::Tab);
        assert_eq!(h.app.tabs.current().document.source, nested);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("乙\n  - 丙"));
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("乙\n- 丙"));
        h.key(Key::Redo);
        assert_eq!(h.app.tabs.current().document.source, nested);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.shortcut(Shortcut::new(Key::Right).shift());
        let expected = if selection.start < selection.end {
            "乙\n- 丙\n"
        } else {
            "\n- 丙"
        };
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(expected));
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
    }
}

#[test]
fn list_indentation_excludes_the_line_at_the_selection_end() {
    let raw = "1) 甲\n2) 乙\n3) 丙\n4) 丁";
    let mut h = draft(raw);
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(raw.find("2)").unwrap()..raw.find("4)").unwrap());
    h.settle();
    h.key(Key::Tab);
    assert_eq!(
        h.app.tabs.current().document.source,
        "1) 甲\n   2) 乙\n   3) 丙\n4) 丁"
    );
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("   2) 乙\n   3) 丙\n")
    );
    h.shortcut(Shortcut::new(Key::Tab).shift());
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn tab_in_mixed_selection_preserves_non_list_text_and_quote_prefixes() {
    let raw = "正文\n\n+ 首\n*\t次\n\n> - 引用\n> - 后文\n\n```md\n- 代码\n```\n";
    let nested = "正文\n\n  + 首\n  *\t次\n\n>   - 引用\n>   - 后文\n\n```md\n- 代码\n```\n";
    let mut h = draft(raw);
    h.key(Key::SelectAll);
    h.key(Key::Tab);
    assert_eq!(h.app.tabs.current().document.source, nested);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(nested));
    h.shortcut(Shortcut::new(Key::Tab).shift());
    assert_eq!(h.app.tabs.current().document.source, raw);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw));
}

#[test]
fn shift_tab_dedents_to_the_parent_even_when_markers_have_different_widths() {
    for (raw, plain) in [
        ("1. 甲\n   + 乙", "1. 甲\n+ 乙"),
        ("- 甲\n  * 乙\n    1. 丙", "- 甲\n  * 乙\n  1. 丙"),
    ] {
        let mut h = draft(raw);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, plain);
        h.type_text("末");
        assert_eq!(h.app.tabs.current().document.source, format!("{plain}末"));
    }
}

#[test]
fn tab_keeps_the_selected_subtree_together_without_turning_lists_into_code() {
    let raw = "- 甲\n- 乙\n  1. 子\n- 丙";
    let mut h = draft(raw);
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(raw.find('乙').unwrap()..raw.len());
    h.settle();
    h.key(Key::Tab);
    assert_eq!(
        h.app.tabs.current().document.source,
        "- 甲\n  - 乙\n    1. 子\n  - 丙"
    );
    h.shortcut(Shortcut::new(Key::Tab).shift());
    assert_eq!(h.app.tabs.current().document.source, raw);

    let mut h = draft("10. 甲");
    h.key(Key::Tab);
    h.key(Key::Enter);
    assert!(h.app.tabs.current().document.source.ends_with("11. "));
}

#[test]
fn tab_follows_the_width_of_the_previous_sibling() {
    for (raw, nested) in [
        ("9) 甲\n10) 乙", "9) 甲\n   10) 乙"),
        ("1. 甲\n+ 乙", "1. 甲\n   + 乙"),
        ("- 甲\n1. 乙", "- 甲\n  1. 乙"),
    ] {
        let mut h = draft(raw);
        h.key(Key::Tab);
        assert_eq!(h.app.tabs.current().document.source, nested);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn shift_tab_never_treats_a_parent_marker_as_indentation() {
    for raw in [
        "- - 子",
        "> + - 子",
        "1. * 子",
        "- 甲\n\n```md\n  - 代码\n```",
    ] {
        let mut h = draft(raw);
        h.key(Key::SelectAll);
        h.shortcut(Shortcut::new(Key::Tab).shift());
        assert_eq!(h.app.tabs.current().document.source, raw);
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
fn typing_three_backticks_opens_two_lines_and_enter_stays_inside() {
    let mut h = draft("");
    h.type_text("`");
    h.type_text("`");
    assert_eq!(h.app.tabs.current().document.source, "``");
    h.type_text("`");
    h.settle();
    let paired = "```\n```";
    assert_eq!(h.app.tabs.current().document.source, paired);
    let field = h.get(Role::MultilineTextInput, "当前段落");
    assert_eq!(field.node.value(), Some(paired));
    let area = field.rect();
    let first = h.output().ime_area.unwrap();
    assert!(first.x > area.x && first.y < area.y + area.h / 2.);
    h.type_text("powershell");
    assert_eq!(h.app.tabs.current().document.source, "```powershell\n```");
    h.key(Key::Enter);
    h.settle();
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前段落").node.value(),
        Some("```powershell\n\n```")
    );
    let body = h.output().ime_area.unwrap();
    assert!(body.y > first.y && (body.x - area.x).abs() < 1.);
    h.type_text("cargo run");
    let raw = "```powershell\ncargo run\n```";
    assert_eq!(h.app.tabs.current().document.source, raw);
    select_view(&mut h, "阅读视图");
    h.get(Role::Label, "cargo run");
    h.get(Role::Label, "powershell");
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn paired_fences_preserve_the_following_paragraph_and_undo_as_one_edit() {
    let raw = "前文\n\n\n后文";
    let mut h = draft(raw);
    let at = "前文\n\n".len();
    h.app.tabs.current_mut().editor.jump(at);
    h.settle();
    h.type_text("```");
    let paired = "前文\n\n```\n```\n后文";
    assert_eq!(h.app.tabs.current().document.source, paired);
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, paired);
    h.key(Key::Enter);
    h.type_text("第一行");
    h.key(Key::Enter);
    h.type_text("第二行");
    assert_eq!(
        h.app.tabs.current().document.source,
        "前文\n\n```\n第一行\n第二行\n```\n后文"
    );
    h.get(Role::Label, "后文");
}

#[test]
fn unclosed_fences_keep_the_first_newline_in_the_active_code_block() {
    for opening in ["```rust", "~~~md"] {
        let mut h = draft("");
        h.ctx.input.text.push_str(opening);
        h.shortcut(Shortcut::command('v'));
        h.key(Key::Enter);
        h.settle();
        let text = format!("{opening}\n");
        assert_eq!(
            h.get(Role::MultilineTextInput, "当前段落").node.value(),
            Some(text.as_str())
        );
        h.type_text("第一行");
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{text}第一行")
        );
    }
}

#[test]
fn longer_fences_stay_matched_without_absorbing_the_text_below() {
    let mut h = draft("  ");
    for _ in 0..4 {
        h.type_text("`");
    }
    assert_eq!(h.app.tabs.current().document.source, "  ````\n  ````");
    h.type_text("md");
    h.key(Key::Enter);
    h.type_text("```");
    assert_eq!(
        h.app.tabs.current().document.source,
        "  ````md\n  ```\n  ````"
    );
    h.shortcut(Shortcut::command(Key::End));
    h.key(Key::Enter);
    h.type_text("后文");
    h.settle();
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前段落").node.value(),
        Some("  后文")
    );
}

#[test]
fn literal_backticks_in_paste_prose_and_existing_code_are_left_alone() {
    let mut h = draft("");
    h.ctx.input.text.push_str("```");
    h.shortcut(Shortcut::command('v'));
    assert_eq!(h.app.tabs.current().document.source, "```");
    for prefix in ["文字 ", "    ", "~~~md\n示例\n", "```md\n示例\n"] {
        let mut h = draft(prefix);
        for _ in 0..3 {
            h.type_text("`");
        }
        assert_eq!(h.app.tabs.current().document.source, format!("{prefix}```"));
    }
    let mut h = draft("```rust\n示例\n");
    h.type_text("```");
    assert_eq!(h.app.tabs.current().document.source, "```rust\n示例\n```");
    for view in ["源码视图", "分栏模式"] {
        let mut h = draft("");
        select_view(&mut h, view);
        h.type_text("```");
        assert_eq!(h.app.tabs.current().document.source, "```");
    }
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
