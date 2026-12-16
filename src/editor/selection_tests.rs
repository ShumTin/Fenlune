use cpui::{Font, FontSystem, Key, Rect, Shortcut};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;
use crate::tests::draft;

use super::View;

const TEXT: &str = "甲乙丙丁\n\n一二三四五六七八九十\n\n后文";
const PART: &str = "乙丙丁\n\n一二三";

fn after(rect: Rect, prefix: &str) -> (f32, f32) {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    (rect.x + fonts.measure(Font::ui(16.), prefix), rect.y + 6.)
}

#[test]
fn find_reveals_only_the_matching_syntax_and_keeps_select_all_in_the_query() {
    let raw = "**粗体** 和 [链接](a(b))\n\n尾段";
    let mut h = draft(raw);
    let revision = h.app.tabs.current().revision;
    h.shortcut(Shortcut::command('f'));
    h.settle();
    for (query, shown) in [("a(b)", "粗体 和 [链接](a(b))"), ("**", "**粗体** 和 链接")] {
        h.type_text(query);
        h.settle();
        let field = h.get(Role::MultilineTextInput, "当前段落");
        assert_eq!(field.node.value(), Some(shown));
        h.key(Key::SelectAll);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(query));
    }
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("**"));
    let tab = h.app.tabs.current();
    assert_eq!(tab.document.source, raw);
    assert_eq!(tab.revision, revision);
    assert_eq!(tab.editor.view, View::Live);
}

#[test]
fn outline_distinguishes_identical_headings_by_source_position() {
    let raw = "## 同名\n\n前文🌙\n\n## 同名\n\n后文";
    let mut h = draft(raw);
    h.resize(960, 680);
    h.click(Role::Tab, "大纲");
    let second = h
        .all(Role::Link)
        .into_iter()
        .filter(|link| link.name() == Some("同名"))
        .nth(1)
        .unwrap()
        .rect();
    let revision = h.app.tabs.current().revision;
    h.click_at((second.x + 12., second.y + second.h / 2.));
    h.settle();
    assert_eq!(h.app.tabs.current().revision, revision);
    h.key(Key::End);
    h.type_text("乙");
    assert_eq!(
        h.app.tabs.current().document.source,
        "## 同名\n\n前文🌙\n\n## 同名乙\n\n后文"
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn select_all_includes_hidden_prefixes_but_word_selection_keeps_them() {
    for source in [
        "- 项",
        "+ 项",
        "* 项",
        "- *你好*",
        "- 项\n",
        "- 项\n- 二",
        "```rs\nlet n = 1;\n```",
        "\n\n",
    ] {
        let mut h = draft(source);
        h.key(Key::SelectAll);
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
        assert_eq!(h.key(Key::Cut).clipboard.as_deref(), Some(source));
        assert_eq!(h.app.tabs.current().document.source, "");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, source);
        h.type_text("新");
        assert_eq!(h.app.tabs.current().document.source, "新");
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
    }
    let mut h = draft("+ 项");
    h.shortcut(Shortcut::new(Key::Left).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("项"));
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, "+ 新");
}

#[test]
fn dragging_from_the_active_row_stops_at_the_hit_character() {
    let mut h = draft(TEXT);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    let from = h.get(Role::MultilineTextInput, "当前段落").rect();
    let to = h.get(Role::Label, "一二三四五六七八九十").rect();
    h.drag_at(after(from, "甲"), after(to, "一二三"));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(PART));
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        "甲新四五六七八九十\n\n后文"
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, TEXT);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(PART));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn drag_between_preview_rows_preserves_the_moving_end() {
    for reverse in [false, true] {
        let mut h = draft(TEXT);
        let first = after(h.get(Role::Label, "甲乙丙丁").rect(), "甲");
        let second = after(h.get(Role::Label, "一二三四五六七八九十").rect(), "一二三");
        let (from, to) = if reverse {
            (second, first)
        } else {
            (first, second)
        };
        let revision = h.app.tabs.current().revision;
        h.drag_at(from, to);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(PART));
        h.shortcut(Shortcut::new(Key::Right).shift());
        let extended = if reverse {
            "丙丁\n\n一二三"
        } else {
            "乙丙丁\n\n一二三四"
        };
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(extended));
        assert_eq!(h.app.tabs.current().revision, revision);
    }
}

#[test]
fn shift_click_extends_to_the_clicked_character_in_either_direction() {
    let mut h = draft(TEXT);
    let first = after(h.get(Role::Label, "甲乙丙丁").rect(), "甲");
    let second = after(h.get(Role::Label, "一二三四五六七八九十").rect(), "一二三");
    for (from, to) in [(first, second), (second, first)] {
        h.click_at(from);
        h.hold_shift(true);
        h.click_at(to);
        h.hold_shift(false);
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(PART));
    }
}

#[test]
fn dragging_past_the_viewport_continues_scrolling_with_the_same_anchor() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(440, 300);
    let source = format!("甲乙\n\n{}", "下一段内容\n\n".repeat(60));
    h.type_text(&source);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    let first = h.get(Role::MultilineTextInput, "当前段落").rect();
    let edge = (first.x + 50., 294.);
    h.press_at(after(first, "甲"));
    h.move_to(edge);
    for _ in 0..20 {
        h.frame();
    }
    h.release_at(edge);
    let copied = h.key(Key::Copy).clipboard.unwrap();
    assert!(copied.matches("下一段内容").count() > 5, "{copied:?}");
    assert!(source["甲".len()..].starts_with(&copied));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn composing_after_select_all_in_a_long_document_reveals_the_insertion_point() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(440, 300);
    let source = format!("首段\n\n{}", "下一段内容\n\n".repeat(60));
    h.type_text(&source);
    h.key(Key::SelectAll);
    h.settle();
    h.compose("xin");
    h.settle();
    let caret = h.output().ime_area.unwrap();
    let first = h.get(Role::Label, "首段").rect();
    assert!((caret.x - first.x).abs() < 2. && (caret.y - first.y).abs() < 3.);
    assert!(caret.y > 0. && caret.bottom() <= 300.);
    let preedit = h.get(Role::Label, "xin").rect();
    assert!(preedit.contains(caret.x + 2., caret.y + caret.h / 2.));
    h.compose("");
    assert!(h.find(Role::Label, "xin").is_none());
    assert_eq!(h.app.tabs.current().document.source, source);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source.as_str()));
}
