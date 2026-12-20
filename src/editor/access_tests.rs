use cpui::{Key, Locale, Shortcut};
use cpui_test::Role;

use crate::tests::{SettledInput, draft, select_view};

use super::View;

#[test]
fn assistive_technology_only_sees_the_visible_document_and_its_editor() {
    let mut h = draft("后台正文");
    h.shortcut(Shortcut::command('n'));
    h.type_and_settle("第一段\n\n**第二段**");
    for (mode, names) in [
        (None, &["当前段落"][..]),
        (Some("阅读视图"), &[]),
        (Some("分栏模式"), &["Markdown 源码"]),
        (Some("源码视图"), &["Markdown 源码"]),
    ] {
        if let Some(mode) = mode {
            select_view(&mut h, mode);
        }
        let inputs = h.all(Role::MultilineTextInput);
        let actual = inputs
            .iter()
            .filter_map(|field| field.name())
            .collect::<Vec<_>>();
        assert_eq!(actual, names, "{mode:?}");
        let tree = h.ctx.accessibility();
        assert!(
            !tree
                .nodes
                .iter()
                .any(|(_, node)| node.value().is_some_and(|text| text.contains("后台正文")))
        );
        for field in inputs {
            assert!(field.rect().x >= 0.);
        }
    }
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    h.type_text("追加");
    assert_eq!(h.app.source(), "后台正文追加");
}

#[test]
fn tab_traversal_skips_hidden_fields_but_reaches_the_current_paragraph() {
    let mut h = draft("第一份");
    h.shortcut(Shortcut::command('n'));
    h.type_and_settle("第二份");
    let field = h.get(Role::MultilineTextInput, "当前段落");
    h.shortcut_and_settle(Shortcut::new(Key::Tab).shift());
    let prior = h.focused().unwrap();
    assert_ne!(prior.id, field.id);
    assert!(prior.rect().x >= 0.);
    h.key_and_settle(Key::Tab);
    assert_eq!(h.focused().unwrap().id, field.id);
    h.type_text("续");
    assert_eq!(h.app.source(), "第二份续");
}

#[test]
fn live_context_menu_selects_the_whole_document_and_cuts_across_rows() {
    let source = "第一段\n\n- 末段";
    let mut h = draft(source);
    h.ctx.set_locale(Locale::zh_cn());
    h.secondary_click(Role::MultilineTextInput, "当前段落");
    h.settle();
    h.click_and_settle(Role::MenuItem, "全选");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    h.secondary_click(Role::Label, "第一段");
    h.settle();
    assert_eq!(
        h.click(Role::MenuItem, "剪切").clipboard.as_deref(),
        Some(source)
    );
    h.settle();
    assert_eq!(h.app.source(), "");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn cancelling_the_menu_restores_focus_and_does_not_affect_other_tabs() {
    let mut h = draft("不要改动");
    h.shortcut(Shortcut::command('n'));
    h.type_and_settle("开头\n\n正文");
    h.secondary_click(Role::Label, "开头");
    h.settle();
    assert!(h.get(Role::MenuItem, "Cut").node.is_disabled());
    h.key_and_settle(Key::Escape);
    h.type_text("后续");
    assert_eq!(h.app.source(), "开头\n\n正文后续");
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert!(h.find(Role::MenuItem, "Paste").is_none());
    assert_eq!(h.app.source(), "不要改动");
}

#[test]
fn composing_in_find_never_inserts_the_query_into_the_document() {
    let mut h = draft("甲乙\n\n**后文**");
    let revision = h.app.tabs.current().revision;
    h.shortcut_and_settle(Shortcut::command('f'));
    let field = h.get(Role::TextInput, "查找内容").rect();
    h.compose("hou");
    h.settle();
    let caret = h.output().ime_area.unwrap();
    assert!(field.contains(caret.x, caret.y + caret.h / 2.));
    h.compose("");
    h.compose("hou");
    h.type_and_settle("后");
    h.get(Role::Label, "1/1");
    h.key_and_settle(Key::Escape);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("后"));
    assert_eq!(h.app.tabs.current().revision, revision);
    assert_eq!(h.app.source(), "甲乙\n\n**后文**");
}

#[test]
fn menu_copy_in_a_paragraph_keeps_the_selection_and_input_focus() {
    let mut h = draft("上段\n\n- *你好*");
    let start = "上段\n\n- *".len();
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(start..start + "你好".len());
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.secondary_click_at((field.x + 18., field.y + 5.));
    h.settle();
    assert_eq!(
        h.click(Role::MenuItem, "Copy").clipboard.as_deref(),
        Some("你好")
    );
    h.settle();
    h.type_text("再见");
    assert_eq!(h.app.source(), "上段\n\n- *再见*");
}
