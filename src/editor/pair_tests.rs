use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;
use crate::tests::draft;

use super::View;

fn editor(view: View) -> Harness<Fenlune> {
    let mut app = Fenlune::with_draft();
    app.tabs.current_mut().editor.view = view;
    let mut h = Harness::new(app);
    h.resize(960, 680);
    h.settle();
    h
}

fn type_marker(h: &mut Harness<Fenlune>, marker: &str) {
    for ch in marker.chars() {
        h.type_text(&ch.to_string());
    }
}

#[test]
fn disabled_pairing_leaves_input_literal_and_preserves_deletion_and_undo() {
    for view in [View::Live, View::Source, View::Split] {
        let mut h = editor(view);
        h.app.tabs.editing.auto_pair = false;
        h.compose("yue");
        h.type_text("月");
        h.key(Key::SelectAll);
        h.type_text("*");
        assert_eq!(h.app.tabs.current().document.source, "*", "{view:?}");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "月");
        h.key(Key::SelectAll);
        h.type_text("**月**");
        h.app.tabs.current_mut().editor.jump(2);
        h.settle();
        h.key(Key::Backspace);
        assert_eq!(h.app.tabs.current().document.source, "月");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "**月**");
        h.key(Key::SelectAll);
        type_marker(&mut h, "```");
        assert_eq!(h.app.tabs.current().document.source, "```");
    }
}

#[test]
fn markers_pair_around_the_caret_and_typing_the_closer_exits_the_format() {
    for view in [View::Live, View::Source, View::Split] {
        for marker in ["*", "**", "_", "__", "~~", "==", "`"] {
            let mut h = editor(view);
            type_marker(&mut h, marker);
            assert_eq!(
                h.app.tabs.current().document.source,
                marker.repeat(2),
                "{view:?} {marker}"
            );
            h.type_text("月光");
            type_marker(&mut h, marker);
            h.type_text("。");
            assert_eq!(
                h.app.tabs.current().document.source,
                format!("{marker}月光{marker}。"),
                "{view:?} {marker}"
            );
        }
    }
}

#[test]
fn delete_or_backspace_removes_the_empty_pair_and_undo_returns_inside() {
    for key in [Key::Backspace, Key::Delete] {
        for marker in ["**", "*", "__", "_", "~~", "==", "`"] {
            let mut h = draft("");
            h.type_text(marker);
            h.key(key);
            assert_eq!(h.app.tabs.current().document.source, "", "{marker} {key:?}");
            h.key(Key::Undo);
            assert_eq!(h.app.tabs.current().document.source, marker.repeat(2));
            h.type_text("中");
            assert_eq!(
                h.app.tabs.current().document.source,
                format!("{marker}中{marker}")
            );
        }
    }
}

#[test]
fn typing_over_a_backward_selection_wraps_and_keeps_it_selected() {
    let mut h = draft("开头月光");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.shortcut(Shortcut::new(Key::Left).shift());
    type_marker(&mut h, "**");
    assert_eq!(h.app.tabs.current().document.source, "开头**月光**");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
    h.type_text("风");
    assert_eq!(h.app.tabs.current().document.source, "开头**风**");
    h.key(Key::Undo);
    h.key(Key::Backspace);
    assert_eq!(h.app.tabs.current().document.source, "开头");
}

#[test]
fn removing_an_opening_or_closing_marker_preserves_the_content() {
    for view in [View::Live, View::Source, View::Split] {
        for (key, at, expected) in [
            (Key::Backspace, "前**".len(), "前新月光后"),
            (Key::Delete, "前**月光".len(), "前月光新后"),
        ] {
            let mut h = editor(view);
            h.type_text("前**月光**后");
            h.app.tabs.current_mut().editor.jump(at);
            h.settle();
            h.key(key);
            assert_eq!(
                h.app.tabs.current().document.source,
                "前月光后",
                "{view:?} {key:?}"
            );
            h.key(Key::Undo);
            assert_eq!(h.app.tabs.current().document.source, "前**月光**后");
            h.key(Key::Redo);
            h.type_text("新");
            assert_eq!(h.app.tabs.current().document.source, expected);
        }
    }
}

#[test]
fn a_space_after_a_star_continues_a_list_and_ordinary_characters_stay_literal() {
    let mut h = draft("");
    h.type_text("*");
    h.type_text(" ");
    h.type_text("项目");
    h.key(Key::Enter);
    assert_eq!(h.app.tabs.current().document.source, "* 项目\n* ");
    for (prefix, text) in [
        ("变量", "="),
        ("约", "~"),
        ("var", "_"),
        ("\\", "*"),
        ("```rs\n", "**"),
    ] {
        let mut h = draft(prefix);
        type_marker(&mut h, text);
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{prefix}{text}")
        );
    }
}

#[test]
fn composition_and_literal_regions_accept_the_original_input() {
    for view in [View::Live, View::Source, View::Split] {
        let mut h = editor(view);
        h.compose("xing");
        assert_eq!(h.app.tabs.current().document.source, "");
        h.type_text("*");
        assert_eq!(h.app.tabs.current().document.source, "*", "{view:?}");
        h.type_text(" ");
        h.type_text("**");
        h.compose("guang");
        h.type_text("光");
        assert_eq!(h.app.tabs.current().document.source, "* **光**");
        h.key(Key::Backspace);
        assert_eq!(h.app.tabs.current().document.source, "* ");
        for raw in ["`代码 `", "[链接](abc)", "```md\n内容\n```", "a = b"] {
            let mut h = editor(view);
            h.type_text(raw);
            let at = match raw {
                "`代码 `" => raw.len() - 1,
                "[链接](abc)" => raw.len() - 1,
                "a = b" => 4,
                _ => raw.find("内容").unwrap() + "内容".len(),
            };
            h.app.tabs.current_mut().editor.jump(at);
            h.settle();
            h.type_text("*");
            let mut expected = raw.to_owned();
            expected.insert(at, '*');
            assert_eq!(
                h.app.tabs.current().document.source,
                expected,
                "{view:?} {raw}"
            );
        }
    }
}

#[test]
fn the_last_grapheme_and_empty_toolbar_marks_delete_as_single_edits() {
    for view in [View::Live, View::Source, View::Split] {
        let mut h = editor(view);
        h.click(Role::Button, "加粗");
        assert_eq!(h.app.tabs.current().document.source, "****");
        h.key(Key::Delete);
        assert_eq!(h.app.tabs.current().document.source, "");
        h.click(Role::Button, "高亮");
        h.type_text("👩‍💻");
        h.key(Key::Backspace);
        assert_eq!(h.app.tabs.current().document.source, "");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "==👩‍💻==");
    }
}

#[test]
fn pasting_searching_and_typing_in_a_link_dialog_do_not_pair_symbols() {
    let mut h = draft("");
    h.ctx.input.text.push_str("**");
    h.shortcut(Shortcut::command('v'));
    assert_eq!(h.app.tabs.current().document.source, "**");
    h.shortcut(Shortcut::command('f'));
    h.settle();
    h.type_text("*");
    assert_eq!(h.get(Role::TextInput, "查找内容").node.value(), Some("*"));
    h.key(Key::Escape);
    h.shortcut(Shortcut::command('k'));
    h.settle();
    h.type_text("*");
    assert_eq!(h.get(Role::TextInput, "链接地址").node.value(), Some("*"));
    assert_eq!(h.app.tabs.current().document.source, "**");
}
