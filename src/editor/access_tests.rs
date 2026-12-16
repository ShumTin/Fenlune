use cpui::{Key, Locale, Shortcut};
use cpui_test::Role;

use crate::tests::{draft, select_view};

use super::View;

#[test]
fn assistive_technology_only_sees_the_visible_document_and_its_editor() {
    let mut h = draft("后台正文");
    h.shortcut(Shortcut::command('n'));
    h.type_text("第一段\n\n**第二段**");
    h.settle();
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
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    h.type_text("追加");
    assert_eq!(h.app.tabs.current().document.source, "后台正文追加");
}

#[test]
fn tab_traversal_skips_hidden_fields_but_reaches_the_current_paragraph() {
    let mut h = draft("第一份");
    h.shortcut(Shortcut::command('n'));
    h.type_text("第二份");
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落");
    h.shortcut(Shortcut::new(Key::Tab).shift());
    h.settle();
    let prior = h.focused().unwrap();
    assert_ne!(prior.id, field.id);
    assert!(prior.rect().x >= 0.);
    h.key(Key::Tab);
    h.settle();
    assert_eq!(h.focused().unwrap().id, field.id);
    h.type_text("续");
    assert_eq!(h.app.tabs.current().document.source, "第二份续");
}

#[test]
fn live_context_menu_selects_the_whole_document_and_cuts_across_rows() {
    let source = "第一段\n\n- 末段";
    let mut h = draft(source);
    h.ctx.set_locale(Locale::zh_cn());
    h.secondary_click(Role::MultilineTextInput, "当前段落");
    h.settle();
    h.click(Role::MenuItem, "全选");
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    h.secondary_click(Role::Label, "第一段");
    h.settle();
    assert_eq!(
        h.click(Role::MenuItem, "剪切").clipboard.as_deref(),
        Some(source)
    );
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, source);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn cancelling_the_menu_restores_focus_and_does_not_affect_other_tabs() {
    let mut h = draft("不要改动");
    h.shortcut(Shortcut::command('n'));
    h.type_text("开头\n\n正文");
    h.settle();
    h.secondary_click(Role::Label, "开头");
    h.settle();
    assert!(h.get(Role::MenuItem, "Cut").node.is_disabled());
    h.key(Key::Escape);
    h.settle();
    h.type_text("后续");
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n正文后续");
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    assert!(h.find(Role::MenuItem, "Paste").is_none());
    assert_eq!(h.app.tabs.current().document.source, "不要改动");
}

#[test]
fn composing_in_find_never_inserts_the_query_into_the_document() {
    let mut h = draft("甲乙\n\n**后文**");
    let revision = h.app.tabs.current().revision;
    h.shortcut(Shortcut::command('f'));
    h.settle();
    let field = h.get(Role::TextInput, "查找内容").rect();
    h.compose("hou");
    h.settle();
    let caret = h.output().ime_area.unwrap();
    assert!(field.contains(caret.x, caret.y + caret.h / 2.));
    h.compose("");
    h.compose("hou");
    h.type_text("后");
    h.settle();
    h.get(Role::Label, "1/1");
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("后"));
    assert_eq!(h.app.tabs.current().revision, revision);
    assert_eq!(h.app.tabs.current().document.source, "甲乙\n\n**后文**");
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
    assert_eq!(h.app.tabs.current().document.source, "上段\n\n- *再见*");
}
