use std::time::Duration;

use cpui::{Font, FontSystem, Key, Rect, Shortcut};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style::{self, LineSpacing};
use crate::tests::draft;

use super::View;

const TEXT: &str = "甲乙丙丁\n\n一二三四五六七八九十\n\n后文";
const PART: &str = "乙丙丁\n\n一二三";

fn after(rect: Rect, prefix: &str) -> (f32, f32) {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    (rect.x + fonts.measure(Font::ui(16.), prefix), rect.y + 6.)
}

#[test]
fn dragging_multiple_lines_joins_the_background_only_inside_the_selection() {
    for view in [View::Live, View::Source, View::Split] {
        let mut app = Fenlune::with_draft();
        app.tabs.current_mut().editor.view = view;
        let setup = Setup::new()
            .size(960, 540)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, app);
        let raw = "甲乙丙丁戊己庚辛\n一二三四五六七八\n青山依旧绿水长流";
        h.type_text(raw);
        h.settle();
        let field = if view == View::Live {
            "当前段落"
        } else {
            "Markdown 源码"
        };
        let rect = h.get(Role::MultilineTextInput, field).rect();
        let fonts = FontSystem::new(&style::fonts()).unwrap();
        let font = if view == View::Live {
            Font::ui(16.)
        } else {
            Font::mono(16.)
        };
        let start = (rect.x + fonts.measure(font, "甲乙"), rect.y + 6.);
        let end = (rect.x + fonts.measure(font, "青山依旧绿水"), rect.y + 54.);
        let before = h.snapshot().pixels.clone();
        let check = |h: &Harness<Fenlune>| {
            let frame = h.snapshot();
            let paper = |x: usize, y: usize| {
                frame.pixels[y * frame.width as usize + x] & 0xffffff == 0xffffff
            };
            let left = rect.x as usize;
            let top = rect.y as usize;
            for y in top + 6..top + 54 {
                assert!(
                    (left + 34..left + 92).all(|x| !paper(x, y)),
                    "{view:?} 第 {y} 行出现白缝"
                );
                assert!(paper(left + 158, y), "{view:?} 底色超出了行尾");
            }
            // 选区两端还有未选文字，必须与拖动前逐像素相同。
            for (x, y) in [(left + 4, top), (left + 104, top + 48)] {
                for row in y..y + 16 {
                    let i = row * frame.width as usize + x;
                    assert_eq!(
                        &frame.pixels[i..i + 16],
                        &before[i..i + 16],
                        "{view:?} 第 {row} 行越过了选区"
                    );
                }
            }
        };
        h.press_at(end);
        h.move_to(start);
        h.frame();
        check(&h);
        h.release_at(start);
        h.settle();
        check(&h);
        assert_eq!(
            h.key(Key::Copy).clipboard.as_deref(),
            Some("丙丁戊己庚辛\n一二三四五六七八\n青山依旧绿水")
        );
        h.key(Key::Left);
        h.settle();
        let frame = h.snapshot();
        let i = (rect.y as usize + 23) * frame.width as usize + rect.x as usize + 64;
        assert_eq!(
            frame.pixels[i] & 0xffffff,
            0xffffff,
            "{view:?} 取消后仍有底色"
        );
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn ordinary_drag_keeps_rich_text_and_blank_rows_connected_with_loose_spacing() {
    let mut app = Fenlune::with_draft();
    app.tabs.editing.layout.spacing = LineSpacing::Loose;
    let setup = Setup::new()
        .size(940, 560)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, app);
    let raw = "甲乙丙丁\n==一二==三四\n\n青山依旧\n\n后文";
    h.type_text(raw);
    h.settle();
    let first = h.get(Role::Label, "甲乙丙丁\n一二三四").rect();
    let last = h.get(Role::Label, "青山依旧").rect();
    h.drag_at(after(first, ""), after(last, "青山"));
    h.settle();
    let frame = h.snapshot();
    let x = first.x as usize + 2;
    for y in first.y as usize + 6..last.y as usize + 6 {
        assert_ne!(
            frame.pixels[y * frame.width as usize + x] & 0xffffff,
            0xffffff,
            "跨段选区在 {y} 处断开"
        );
    }
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("甲乙丙丁\n==一二==三四\n\n青山")
    );
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn resizing_a_scrolled_paragraph_keeps_the_visible_selection_connected() {
    let mut app = Fenlune::with_draft();
    app.tabs.editing.layout.spacing = LineSpacing::Loose;
    let setup = Setup::new()
        .size(885, 580)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, app);
    if h.find(Role::Tab, "文件").is_some() {
        h.click(Role::Button, "切换侧栏");
        h.settle();
    }
    let raw = (0..170)
        .map(|i| format!("第{i:03}段，风吹过湖面，树影落在石桥上。"))
        .collect::<Vec<_>>()
        .join("\n");
    h.type_text(&raw);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.app.tabs.current_mut().editor.reveal(0..raw.len());
    h.settle();
    h.scroll_at((196., 280.), 0., -379.);
    h.settle();
    h.resize(654, 580);
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let frame = h.snapshot();
    let x = field.x as usize + 10;
    for y in 225..465 {
        assert_ne!(
            frame.pixels[y * frame.width as usize + x] & 0xffffff,
            0xffffff,
            "调整窗口后，长段落选区在 {y} 处断开"
        );
    }
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw.as_str()));
}

#[test]
fn double_click_selects_the_original_word_when_markup_opens() {
    for (source, shown, word) in [
        ("**alpha** beta", "alpha beta", "alpha"),
        ("- *中* 文", "中 文", "中"),
        ("***👨‍👩‍👧‍👦*** 家", "👨‍👩‍👧‍👦 家", "👨‍👩‍👧‍👦"),
        ("[文](a.md) 后", "文 后", "文"),
        ("`e\u{301}cole` 尾", "e\u{301}cole 尾", "e\u{301}cole"),
    ] {
        for tail in ["", "\n\n末段"] {
            let raw = format!("{source}{tail}");
            let mut h = draft(&raw);
            let revision = h.app.tabs.current().revision;
            let area = if tail.is_empty() {
                h.get(Role::MultilineTextInput, "当前段落").rect()
            } else {
                h.get(Role::Label, shown).rect()
            };
            let point = (area.x + 1., area.y + 6.);
            h.click_at(point);
            h.click_at(point);
            h.settle();
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(word), "{raw:?}");
            assert_eq!(h.app.tabs.current().revision, revision);
            h.type_text("新");
            assert_eq!(
                h.app.tabs.current().document.source,
                raw.replacen(word, "新", 1)
            );
            h.key(Key::Undo);
            assert_eq!(h.app.tabs.current().document.source, raw);
            assert_eq!(h.app.tabs.current().editor.view, View::Live);
        }
    }
}

#[test]
fn repeated_clicks_do_not_cross_blank_lines_or_reuse_a_stale_word() {
    let mut h = draft("前文\n\n*中* 文\n\n末段");
    let area = h.get(Role::Label, "中 文").rect();
    let (x, y) = after(area, "中");
    let at = (x - 1., y);
    h.click_at(at);
    h.click_at(at);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("中"));
    h.advance(Duration::from_secs(1));
    h.click_at(at);
    assert!(h.key(Key::Copy).clipboard.is_none());
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let blank = (field.x + 1., field.y - 10.);
    for _ in 0..3 {
        h.click_at(blank);
    }
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        "前文\n新\n*中* 文\n\n末段"
    );
}

#[test]
fn double_click_in_a_preview_uses_the_word_before_block_markers_open() {
    for block in [
        "## alpha beta",
        "> alpha beta",
        "2) alpha beta",
        "```rs\nalpha beta\n```",
    ] {
        let raw = format!("{block}\n\n末段");
        let mut h = draft(&raw);
        let area = h.get(Role::Label, "alpha beta").rect();
        let point = (area.x + 1., area.y + 6.);
        h.click_at(point);
        h.click_at(point);
        h.settle();
        assert_eq!(
            h.key(Key::Copy).clipboard.as_deref(),
            Some("alpha"),
            "{block}"
        );
        h.type_text("新");
        assert_eq!(
            h.app.tabs.current().document.source,
            raw.replace("alpha", "新")
        );
    }
}

#[test]
fn triple_click_selects_just_the_paragraph_body_and_keeps_the_bullet() {
    for (prefix, body, label) in [
        ("", "前 alpha 后\n下一行", "前 alpha 后\n下一行"),
        ("+ ", "前 alpha **后**", "前 alpha 后"),
    ] {
        let raw = format!("首段\n\n{prefix}{body}\n\n末段");
        let mut h = draft(&raw);
        let point = after(h.get(Role::Label, label).rect(), "前 al");
        h.click_at(point);
        h.click_at(point);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("alpha"));
        h.click_at(point);
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(body));
        h.type_text("新");
        assert_eq!(
            h.app.tabs.current().document.source,
            raw.replace(body, "新")
        );
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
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
    let mut h = Harness::new(Fenlune::with_draft());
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
    let mut h = Harness::new(Fenlune::with_draft());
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

#[test]
fn bullet_click_places_the_caret_before_the_whole_prefix() {
    for prefix in ["- ", "+   ", "*\t"] {
        let raw = format!("{prefix}正文\n\n后文");
        let mut h = draft(&raw);
        let dot = h.get(Role::Label, "•").rect();
        h.click_at((dot.x + dot.w / 4., dot.y + dot.h / 2.));
        h.settle();
        let caret = h.output().ime_area.unwrap();
        assert!((caret.x - dot.x).abs() < 2., "{prefix:?} {caret:?} {dot:?}");
        h.shortcut(Shortcut::new(Key::Right).shift());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(prefix));
        assert_eq!(h.key(Key::Cut).clipboard.as_deref(), Some(prefix));
        assert_eq!(h.app.tabs.current().document.source, "正文\n\n后文");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(prefix));
    }
}

#[test]
fn ordered_list_selection_preserves_raw_numbers_and_separators() {
    let raw = "9)  前项\n1)  后项";
    let mut h = draft(raw);
    let number = h.get(Role::Label, "10.").rect();
    h.click_at((number.x + number.w / 4., number.y + number.h / 2.));
    h.shortcut(Shortcut::new(Key::Right).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("1)  "));
    h.key(Key::Right);
    h.key(Key::Home);
    h.key(Key::Backspace);
    assert_eq!(h.app.tabs.current().document.source, "9)  前项\n后项");
    h.key(Key::Undo);
    h.key(Key::SelectAll);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw));
}

#[test]
fn bullet_shift_left_from_body_selects_the_original_separator() {
    let mut h = draft("前文\n\n*   正文");
    h.key(Key::Home);
    h.shortcut(Shortcut::new(Key::Left).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("*   "));
    h.shortcut(Shortcut::new(Key::Right).shift());
    h.shortcut(Shortcut::new(Key::Right).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("正"));
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, "前文\n\n*   新文");
}

#[test]
fn bullet_drag_from_a_nested_marker_excludes_parent_indentation() {
    let raw = "1. 父项\n   + 子项目\n\n后文";
    let mut h = draft(raw);
    let dot = h.get(Role::Label, "•").rect();
    let body = h.get(Role::Label, "子项目").rect();
    h.drag_at((dot.x + 1., dot.y + dot.h / 2.), after(body, "子项"));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("+ 子项"));
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        "1. 父项\n   新目\n\n后文"
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn bullet_can_be_selected_backwards_from_the_active_text() {
    let mut h = draft("+   第一项");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let dot = h.get(Role::Label, "•").rect();
    h.drag_at(after(field, "第一"), (dot.x + 1., dot.y + 7.));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("+   第一"));
    h.shortcut(Shortcut::new(Key::Right).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("第一"));
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, "+   新项");
}

#[test]
fn bullet_delete_and_composition_use_the_same_boundary() {
    let mut h = draft("-   事项");
    h.key(Key::Home);
    h.key(Key::Left);
    h.settle();
    let dot = h.get(Role::Label, "•").rect();
    h.compose("yi");
    h.settle();
    assert!((h.output().ime_area.unwrap().x - dot.x).abs() < 2.);
    assert_eq!(h.app.tabs.current().document.source, "-   事项");
    h.compose("");
    h.key(Key::Delete);
    assert_eq!(h.app.tabs.current().document.source, "事项");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "-   事项");
}
