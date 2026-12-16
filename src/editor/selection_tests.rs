use cpui::{Font, FontSystem, Key, Rect, Shortcut};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;

use super::View;

const TEXT: &str = "甲乙丙丁\n\n一二三四五六七八九十\n\n后文";
const PART: &str = "乙丙丁\n\n一二三";

fn draft(source: &str) -> Harness<Fenlune> {
    let mut h = Harness::new(Fenlune::default());
    h.type_text(source);
    h.settle();
    h
}

fn after(rect: Rect, prefix: &str) -> (f32, f32) {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    (rect.x + fonts.measure(Font::ui(16.), prefix), rect.y + 6.)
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
