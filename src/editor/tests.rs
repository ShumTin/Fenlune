use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;

use super::View;
use super::format::Mark;

#[test]
fn source_toolbar_and_keyboard_share_history_and_backward_selection() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    h.type_text("潮汐 🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.click(Role::Button, "加粗");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "潮汐 🌙");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.click(Role::Button, "重做");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    h.click(Role::Button, "斜体");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 ***🌙***");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    h.type_text("星");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **星**");
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **星**");
}

#[test]
fn heading_menu_changes_the_active_live_paragraph_without_losing_focus() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    h.type_text("开头\n\n# 标题");
    h.click(Role::RadioButton, "即时");
    h.click(Role::Button, "标题");
    h.click(Role::MenuItem, "二级标题");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题");
    h.type_text("🌙");
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题🌙");
    h.click(Role::Button, "撤销");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n# 标题");
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题");
}

#[test]
fn narrow_menu_keeps_inline_insertion_and_view_controls_available() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(440, 300);
    h.type_text("脚本 ");
    h.click(Role::Button, "更多格式");
    h.click(Role::MenuItem, "行内代码");
    h.type_text("cmd");
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    h.click(Role::RadioButton, "阅读");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    h.click(Role::RadioButton, "源码");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.tabs.current().document.source, "脚本 ``");
}

#[test]
fn multiline_actions_exclude_a_line_ending_exactly_at_its_start() {
    let original = "🌙第一行\n第二行\n其余";
    let start = "🌙".len();
    let end = original.find("其余").unwrap();
    let mut source = original.to_owned();
    let action = Mark::Line("> ");
    let edit = action.apply(&source, start..end);
    source.replace_range(edit.target, &edit.text);
    assert_eq!(source, "> 🌙第一行\n> 第二行\n其余");
    assert_eq!(&source[edit.selection.clone()], "第一行\n> 第二行\n");
    let remove = action.apply(&source, edit.selection);
    source.replace_range(remove.target, &remove.text);
    assert_eq!(source, original);
    assert_eq!(remove.selection, start..end);
}

#[test]
fn saving_mid_sentence_keeps_the_saved_revision_reachable_by_undo() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("短句.md");
    fs::write(&path, "").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.type_text("潮汐");
    h.shortcut(Shortcut::command('s'));
    h.type_text("手记");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "潮汐");
    assert_eq!(fs::read_to_string(path).unwrap(), "潮汐");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn switching_long_documents_preserves_the_source_caret_and_the_reading_viewport() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    let paragraphs = (0..240)
        .map(|i| format!("第 {i} 段 月光🌙\n\n"))
        .collect::<String>();
    h.type_text(&paragraphs);
    for _ in 0..6 {
        h.key(Key::Up);
    }
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.scroll_at((480., 320.), 0., -38.);
    h.settle();
    let source_y = h.output().ime_area.unwrap().y;
    h.shortcut(Shortcut::command('n'));
    h.type_text(&paragraphs);
    h.click(Role::RadioButton, "阅读");
    h.scroll_at((480., 320.), 0., -1200.);
    h.settle();
    let (row, offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert!(row > 0 && row < 225, "{row}");
    for _ in 0..3 {
        h.shortcut(Shortcut::command(Key::Tab));
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        let y = h.output().ime_area.unwrap().y;
        assert!((source_y - y).abs() < 1., "{source_y} -> {y}");
        h.shortcut(Shortcut::command(Key::Tab));
        h.settle();
        let (new_row, new_offset) = h.app.tabs.current().editor.page_scroll.unwrap();
        assert_eq!(new_row, row);
        assert!((new_offset - offset).abs() < 1., "{offset} -> {new_offset}");
    }
}

#[test]
fn jumping_from_the_outline_reveals_and_selects_the_matching_utf8_position() {
    let mut h = Harness::new(Fenlune::default());
    let source = (0..120)
        .map(|i| format!("# 第 {i} 章\n\n正文🌙\n\n"))
        .collect::<String>();
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.key(Key::End);
    h.type_text("✨");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .starts_with("# 第 0 章✨\n")
    );
    h.click(Role::RadioButton, "阅读");
    let last = h
        .app
        .tabs
        .current()
        .document
        .source
        .find("# 第 119")
        .unwrap();
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    let title = h.get(Role::Label, "第 119 章").rect();
    assert!(title.y > 80. && title.y + title.h < 580., "{title:?}");
    h.click(Role::RadioButton, "即时");
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.type_text("A");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .starts_with("A# 第 0 章✨\n")
    );
    h.key(Key::Undo);
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    h.key(Key::End);
    h.type_text("。");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .ends_with("# 第 119 章。\n\n正文🌙\n\n")
    );
}
