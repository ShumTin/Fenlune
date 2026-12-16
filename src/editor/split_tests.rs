use std::fs;

use cpui::{Key, Rect, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::select_view;

use super::View;

fn split(h: &mut Harness<Fenlune>) {
    h.click(Role::Button, "阅读视图");
    h.settle();
    h.click(Role::Button, "分栏模式");
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Split);
}

fn assert_centered_body(body: Rect, left: f32, right: f32) {
    let available = right - left;
    let expected = (available - 2. * 24.).min(700.);
    assert_eq!(body.w, expected, "{body:?} [{left}, {right}]");
    assert_eq!(
        body.x - left,
        right - body.right(),
        "{body:?} [{left}, {right}]"
    );
}

fn check_view_widths(h: &mut Harness<Fenlune>, sidebar: f32, width: f32) {
    h.settle();
    let live = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert_centered_body(live, sidebar, width);
    h.click(Role::Button, "阅读视图");
    h.settle();
    let read = h.get(Role::Label, "宽屏正文").rect();
    assert_centered_body(read, sidebar, width);
    h.click(Role::Button, "分栏模式");
    h.settle();
    let left = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    let right = h.get(Role::Label, "宽屏正文").rect();
    let divider = (sidebar + width) / 2.;
    assert_centered_body(left, sidebar, divider - 0.5);
    assert_centered_body(right, divider + 0.5, width);
    select_view(h, "源码视图");
    let source = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    assert_centered_body(source, sidebar, width);
    select_view(h, "源码视图");
}

#[test]
fn all_views_center_the_body_in_each_pane_and_keep_padding_in_narrow_windows() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(1920, 720);
    h.type_text("宽屏正文");
    check_view_widths(&mut h, 210., 1920.);
    h.click(Role::Button, "切换侧栏");
    for width in [1920, 748, 440] {
        h.resize(width, 720);
        check_view_widths(&mut h, 0., width as f32);
    }
}

#[test]
fn new_and_opened_documents_start_in_live_mode_at_the_first_paragraph() {
    let mut h = Harness::new(Fenlune::with_draft());
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.type_text("第一篇");
    h.shortcut(Shortcut::command('n'));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.type_text("新稿");
    assert_eq!(h.app.tabs.current().document.source, "新稿");

    let dir = tempdir().unwrap();
    let path = dir.path().join("文末代码.md");
    let text = "\n# 标题\n\n正文\n\n```rust\nlet x = 0;\n```";
    fs::write(&path, text).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.get(Role::MultilineTextInput, "当前段落");
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("开头");
    assert_eq!(h.app.tabs.current().document.source, format!("开头{text}"));
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, text);
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn split_preview_tracks_edits_on_the_right_and_preserves_history_across_the_cycle() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("# 潮声\n\n月光");
    split(&mut h);
    for (width, height) in [(960, 680), (440, 300)] {
        h.resize(width, height);
        h.settle();
        let left = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        let right = h.get(Role::Label, "潮声").rect();
        assert!(
            left.w > 140. && left.right() < right.x,
            "{left:?} {right:?}"
        );
        let margin = (right.x - left.right()) / 2.;
        let preview_width = width as f32 - right.x - margin;
        assert!((left.w - preview_width).abs() < 2., "{left:?} {right:?}");
        assert!(right.right() <= width as f32, "{right:?}");
    }
    h.type_text("🌙");
    h.get(Role::Label, "月光🌙");
    assert_eq!(h.app.tabs.current().document.source, "# 潮声\n\n月光🌙");
    h.click(Role::Button, "即时模式");
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "# 潮声\n\n月光");
    split(&mut h);
    h.key(Key::Redo);
    h.get(Role::Label, "月光🌙");
    h.click(Role::Label, "潮声");
    h.type_text("预览区不能写入");
    assert_eq!(h.app.tabs.current().document.source, "# 潮声\n\n月光🌙");
}

#[test]
fn split_after_reflow_keeps_the_caret_visible_and_accepts_input() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let text = format!("标题\n\n{}尾", "这一行需要在两栏内多次换行。".repeat(80));
    h.type_text(&text);
    split(&mut h);
    for (width, height) in [(440, 300), (1050, 680), (480, 300)] {
        h.resize(width, height);
        h.settle();
        let caret = h.output().ime_area.expect("切换到分栏后源码应能直接输入");
        let left = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        assert!(left.contains(caret.x, caret.y), "{caret:?} {left:?}");
    }
    h.type_text("🌙");
    assert_eq!(h.app.tabs.current().document.source, format!("{text}🌙"));
}

#[test]
fn split_keeps_ime_preedit_out_of_markdown_and_commits_before_switch_or_save() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("分栏.md");
    fs::write(&path, "# 标题\r\n\r\n正文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    split(&mut h);
    h.shortcut(Shortcut::command(Key::End));
    h.compose("yueguang");
    h.shortcut(Shortcut::command('e'));
    assert_eq!(h.app.tabs.current().editor.view, View::Split);
    assert!(!h.app.tabs.current().document.dirty());
    h.get(Role::Label, "正文");
    h.ctx.input.preedit.clear();
    h.ctx.input.text.push_str("月光");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(fs::read_to_string(path).unwrap(), "# 标题\r\n\r\n正文月光");
    h.get(Role::Label, "正文月光");
    h.ctx.input.text.push('🌙');
    h.shortcut(Shortcut::command('e'));
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.app.tabs.current().document.source, "# 标题\n\n正文月光🌙");
    h.key(Key::Undo);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn split_navigation_and_background_tabs_keep_source_and_preview_positions() {
    let mut h = Harness::new(Fenlune::with_draft());
    let text = (0..120)
        .map(|index| format!("第 {index} 段🌙\n\n"))
        .collect::<String>();
    h.type_text(&text);
    split(&mut h);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.get(Role::Label, "第 0 段🌙");
    let offset = text.find("第 95 段").unwrap();
    h.app.tabs.current_mut().editor.jump(offset);
    h.settle();
    h.get(Role::Label, "第 95 段🌙");
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.settle();
    let caret = h.output().ime_area.unwrap();
    let field = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    assert!(field.contains(caret.x, caret.y), "{caret:?} {field:?}");
    let preview = h.get(Role::Label, "第 95 段🌙").center();
    let before = h.app.tabs.current().editor.page_scroll.unwrap();
    h.scroll_at(preview, 0., -240.);
    h.settle();
    let (row, offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert_ne!((row, offset), before);
    assert!((h.output().ime_area.unwrap().y - caret.y).abs() < 1.);
    h.shortcut(Shortcut::command('n'));
    h.type_text("另一个标签");
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, View::Split);
    let (new_row, new_offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert_eq!(new_row, row);
    assert!((new_offset - offset).abs() < 1.);
    assert!((h.output().ime_area.unwrap().y - caret.y).abs() < 1.);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    h.get(Role::Label, "第 119 段🌙");
    assert_eq!(h.app.tabs.current().document.source, text);
}

#[test]
fn live_document_keys_work_after_scrolling_the_focused_paragraph_out_of_view() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    let text = format!("首段\n\n{}末段", "正文\n\n".repeat(240));
    h.type_text(&text);
    assert_eq!(h.app.tabs.current().document.source, text);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    let point = (480., 320.);
    h.scroll_at(point, 0., 3800.);
    h.settle();
    let row = h.app.tabs.current().editor.page_scroll.unwrap().0;
    assert!(row > 30 && row + 30 < text.lines().count(), "{row}");
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    assert!(h.output().ime_area.is_some(), "滚离首段后应可跳到文末");
    h.type_text("🌙");
    assert!(h.app.tabs.current().document.source.ends_with("末段🌙"));
    h.scroll_at(point, 0., -3800.);
    h.settle();
    let row = h.app.tabs.current().editor.page_scroll.unwrap().0;
    assert!(row > 30 && row + 30 < text.lines().count(), "{row}");
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.type_text("开头");
    assert_eq!(
        h.app.tabs.current().document.source,
        format!("开头{text}🌙")
    );
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.scroll_at(point, 0., 3800.);
    h.settle();
    let frame = h.compose("yueguang");
    let caret = frame.ime_area.expect("预编辑应显示在文稿内");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(field.contains(caret.x, caret.y), "{caret:?} {field:?}");
    h.type_text("月光");
    assert_eq!(
        h.app.tabs.current().document.source,
        format!("开头月光{text}🌙")
    );
}

#[test]
fn scrolling_an_unfocused_live_paragraph_away_does_not_capture_document_keys() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    let text = "正文\n\n".repeat(240);
    h.type_text(&text);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.click(Role::Label, "未保存");
    assert!(!h.output().ime);
    h.scroll_at((480., 320.), 0., 3800.);
    h.settle();
    let row = h.app.tabs.current().editor.page_scroll.unwrap().0;
    assert!(row > 30 && row + 30 < text.lines().count(), "{row}");
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    assert!(!h.output().ime);
    h.type_text("禁止写入");
    assert_eq!(h.app.tabs.current().document.source, text);
}
